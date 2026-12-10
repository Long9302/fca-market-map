//! FCA Register API client.
//!
//! Sends `x-auth-email` / `x-auth-key` on every request, keeps to a steady
//! request rate plus a hard cap per time window, and retries 429 (honouring
//! `Retry-After`) and 5xx responses. The key is held only in memory, sent as a
//! sensitive header, and never logged or stored.

use std::collections::VecDeque;
use std::fmt;
use std::num::NonZeroU32;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

pub mod reply;

use backon::{ExponentialBuilder, Retryable};
use governor::{DefaultDirectRateLimiter, Quota, RateLimiter};
use reqwest::Url;
use reqwest::header::{HeaderMap, HeaderValue};

pub const FCA_BASE_URL: &str = "https://register.fca.org.uk/services/V0.1/";
pub const ENV_EMAIL: &str = "FCA_AUTH_EMAIL";
pub const ENV_KEY: &str = "FCA_AUTH_KEY";
/// Base URL override, e.g. the mock: http://127.0.0.1:4010/services/V0.1/
pub const ENV_BASE_URL: &str = "FCA_BASE_URL";
/// Requests a second against a local mock (127.0.0.1 or localhost only).
pub const ENV_MOCK_RATE: &str = "FCA_MOCK_RATE";
/// The most requests a second any non-local host ever gets.
pub const REAL_MAX_PER_SECOND: u32 = 4;
/// The most requests in any 10 s window for a non-local host.
pub const REAL_WINDOW_MAX: usize = 50;
/// Default rate against a local mock.
pub const DEFAULT_MOCK_RATE: u32 = 200;

/// FCA API credentials. `Debug` never shows the key.
#[derive(Clone)]
pub struct Auth {
    pub email: String,
    key: String,
}

impl fmt::Debug for Auth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Auth")
            .field("email", &self.email)
            .field("key", &"<redacted>")
            .finish()
    }
}

impl Auth {
    pub fn new(email: impl Into<String>, key: impl Into<String>) -> Self {
        Self {
            email: email.into(),
            key: key.into(),
        }
    }

    /// Credentials for `base`: for a local mock (which checks none), a
    /// placeholder, so the real key is never sent anywhere but the FCA;
    /// otherwise FCA_AUTH_EMAIL and FCA_AUTH_KEY from `lookup`.
    pub fn for_base(base: &Url, lookup: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        if is_local(base) {
            Ok(Self::new("mock@localhost", "mock"))
        } else {
            Self::from_lookup(lookup)
        }
    }

    /// FCA_AUTH_EMAIL and FCA_AUTH_KEY via `lookup` (main passes the
    /// environment, after loading .env).
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |name: &str| {
            lookup(name)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let missing: Vec<&str> = [ENV_EMAIL, ENV_KEY]
            .into_iter()
            .filter(|name| get(name).is_none())
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "Missing FCA API credentials: {} not set. Add them to .env \
                 (see .env.example) or the environment. `fca-map collect --plan` \
                 works without them.",
                missing.join(" and ")
            ));
        }
        Ok(Self::new(get(ENV_EMAIL).unwrap(), get(ENV_KEY).unwrap()))
    }
}

/// Request rate: a steady `per_second`, and at most `window_max` requests in
/// any `window`.
#[derive(Debug, Clone, Copy)]
pub struct RateLimits {
    pub per_second: u32,
    pub window_max: usize,
    pub window: Duration,
}

impl Default for RateLimits {
    fn default() -> Self {
        Self {
            per_second: 4,
            window_max: 50,
            window: Duration::from_secs(10),
        }
    }
}

/// True for a base URL on 127.0.0.1 or localhost (the mock), the only hosts
/// allowed more than [`REAL_MAX_PER_SECOND`].
pub fn is_local(base: &Url) -> bool {
    // The URL parser lower-cases hosts and normalises IPv4 addresses
    // ("127.000.0.1" becomes "127.0.0.1").
    matches!(base.host_str(), Some("localhost" | "127.0.0.1"))
}

/// The rate for `base`: 4 a second (50 per 10 s) for any host but
/// 127.0.0.1/localhost, whatever FCA_MOCK_RATE says; for those,
/// FCA_MOCK_RATE (`mock_rate`, default 200) a second.
pub fn rate_limits_for(base: &Url, mock_rate: Option<&str>) -> Result<RateLimits, String> {
    if !is_local(base) {
        return Ok(RateLimits::default());
    }
    let per_second = match mock_rate.map(str::trim).filter(|s| !s.is_empty()) {
        None => DEFAULT_MOCK_RATE,
        Some(s) => s
            .parse::<u32>()
            .ok()
            .filter(|r| (1..=10_000).contains(r))
            .ok_or_else(|| format!("{ENV_MOCK_RATE}={s:?}: expected 1 to 10000"))?,
    };
    Ok(RateLimits {
        per_second,
        window_max: per_second as usize * 10,
        window: Duration::from_secs(10),
    })
}

/// Refuse limits above the real register's for a non-local host.
pub fn check_limits(base: &Url, limits: &RateLimits) -> Result<(), String> {
    let window_rate = limits.window_max as f64 / limits.window.as_secs_f64().max(0.001);
    if !is_local(base)
        && (limits.per_second > REAL_MAX_PER_SECOND || window_rate > REAL_WINDOW_MAX as f64 / 10.0)
    {
        return Err(format!(
            "{}: at most {REAL_MAX_PER_SECOND} requests a second for any host but \
             127.0.0.1/localhost",
            base.host_str().unwrap_or("?")
        ));
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct FcaConfig {
    pub base_url: String,
    pub limits: RateLimits,
    /// First backoff delay for 5xx (and 429 without Retry-After); it doubles.
    pub retry_min_delay: Duration,
    /// Longest Retry-After we'll honour.
    pub max_retry_after: Duration,
}

impl FcaConfig {
    /// Base URL from `cli` or FCA_BASE_URL (default: the real register), and
    /// the rate that goes with it (see [`rate_limits_for`]).
    pub fn from_lookup(
        cli: Option<String>,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let given = cli
            .or_else(|| lookup(ENV_BASE_URL))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| FCA_BASE_URL.to_string());
        let base = base_url(&given)?;
        let limits = rate_limits_for(&base, lookup(ENV_MOCK_RATE).as_deref())?;
        Ok(Self {
            base_url: base.to_string(),
            limits,
            ..Default::default()
        })
    }
}

impl Default for FcaConfig {
    fn default() -> Self {
        Self {
            base_url: FCA_BASE_URL.to_string(),
            limits: RateLimits::default(),
            retry_min_delay: Duration::from_millis(500),
            max_retry_after: Duration::from_secs(300),
        }
    }
}

/// Longest backoff between retries (jitter can add up to the same again).
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);
/// Retries on 5xx (and on timeouts / connection failures) before giving up.
pub const MAX_SERVER_ERROR_RETRIES: usize = 5;
/// Retries on 429 before giving up (each waits Retry-After or backoff).
pub const MAX_RATE_LIMIT_RETRIES: usize = 10;

#[derive(Debug)]
pub enum FcaError {
    Http(reqwest::Error),
    /// 429 after all retries; not a final answer, so not stored.
    RateLimited {
        retry_after: Option<Duration>,
    },
    /// 5xx after all retries; not a final answer, so not stored.
    Server(u16),
}

impl fmt::Display for FcaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // reqwest errors carry the URL but never request headers.
            FcaError::Http(e) => write!(f, "request failed: {e}"),
            FcaError::RateLimited { .. } => {
                write!(f, "still rate limited (HTTP 429) after retries")
            }
            FcaError::Server(code) => write!(f, "server error (HTTP {code}) after retries"),
        }
    }
}

impl std::error::Error for FcaError {}

/// A final reply: any status other than 429 and 5xx, body as returned.
#[derive(Debug, Clone, PartialEq)]
pub struct FcaReply {
    pub url: String,
    pub status: u16,
    pub body: String,
}

/// Sliding-window cap: at most `max` acquisitions in any `window`.
struct WindowLimiter {
    max: usize,
    window: Duration,
    recent: Mutex<VecDeque<Instant>>,
}

impl WindowLimiter {
    async fn acquire(&self) {
        loop {
            let wait = {
                let mut recent = self.recent.lock().unwrap();
                let now = Instant::now();
                while recent
                    .front()
                    .is_some_and(|t| now.duration_since(*t) >= self.window)
                {
                    recent.pop_front();
                }
                if recent.len() < self.max {
                    recent.push_back(now);
                    return;
                }
                self.window - now.duration_since(*recent.front().unwrap())
            };
            tokio::time::sleep(wait).await;
        }
    }
}

pub struct FcaClient {
    http: reqwest::Client,
    base: Url,
    headers: HeaderMap,
    steady: DefaultDirectRateLimiter,
    window: WindowLimiter,
    retry_min_delay: Duration,
    max_retry_after: Duration,
    requests: AtomicUsize,
}

impl FcaClient {
    pub fn new(config: &FcaConfig, auth: &Auth) -> Result<Self, Box<dyn std::error::Error>> {
        let mut headers = HeaderMap::new();
        headers.insert("x-auth-email", HeaderValue::from_str(&auth.email)?);
        let mut key = HeaderValue::from_str(&auth.key)?;
        key.set_sensitive(true);
        headers.insert("x-auth-key", key);
        headers.insert("accept", HeaderValue::from_static("application/json"));

        let base = base_url(&config.base_url)?;
        check_limits(&base, &config.limits)?;
        let per_second =
            NonZeroU32::new(config.limits.per_second).ok_or("per_second must be > 0")?;
        // Burst of 1: requests are spaced evenly rather than sent in bursts.
        let quota = Quota::with_period(Duration::from_secs(1) / per_second.get())
            .ok_or("bad rate")?
            .allow_burst(NonZeroU32::MIN);
        Ok(Self {
            http: reqwest::Client::builder()
                .user_agent("fca-map")
                .timeout(Duration::from_secs(60))
                .build()?,
            base,
            headers,
            steady: RateLimiter::direct(quota),
            window: WindowLimiter {
                max: config.limits.window_max,
                window: config.limits.window,
                recent: Mutex::new(VecDeque::new()),
            },
            retry_min_delay: config.retry_min_delay,
            max_retry_after: config.max_retry_after,
            requests: AtomicUsize::new(0),
        })
    }

    /// HTTP requests sent so far, retries included.
    pub fn requests_made(&self) -> usize {
        self.requests.load(Ordering::Relaxed)
    }

    pub fn url(&self, path: &str) -> Result<Url, String> {
        join(&self.base, path)
    }

    /// GET `path` (relative to the base URL, e.g. "Firm/123/Address").
    /// Returns the final reply, or an error if 429/5xx/network failures
    /// outlast the retries.
    pub async fn get(&self, path: &str) -> Result<FcaReply, FcaError> {
        let url = join(&self.base, path).expect("path joins onto base URL");
        let server_errors = AtomicUsize::new(0);
        let rate_limits = AtomicUsize::new(0);
        let network_errors = AtomicUsize::new(0);
        let this = self;
        let url_ref = &url;
        (move || async move {
            this.steady.until_ready().await;
            this.window.acquire().await;
            this.requests.fetch_add(1, Ordering::Relaxed);
            let resp = this
                .http
                .get(url_ref.clone())
                .headers(this.headers.clone())
                .send()
                .await
                .map_err(FcaError::Http)?;
            let status = resp.status().as_u16();
            if status == 429 {
                let retry_after = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| parse_retry_after(v, SystemTime::now()));
                return Err(FcaError::RateLimited { retry_after });
            }
            if status >= 500 {
                return Err(FcaError::Server(status));
            }
            let body = resp.text().await.map_err(FcaError::Http)?;
            Ok(FcaReply {
                url: url_ref.to_string(),
                status,
                body,
            })
        })
        .retry(
            ExponentialBuilder::default()
                .with_min_delay(self.retry_min_delay)
                .with_max_delay(MAX_BACKOFF)
                .with_max_times(2 * MAX_SERVER_ERROR_RETRIES + MAX_RATE_LIMIT_RETRIES)
                .with_jitter(),
        )
        .when(|e| match e {
            FcaError::Server(_) => {
                server_errors.fetch_add(1, Ordering::Relaxed) < MAX_SERVER_ERROR_RETRIES
            }
            FcaError::RateLimited { .. } => {
                rate_limits.fetch_add(1, Ordering::Relaxed) < MAX_RATE_LIMIT_RETRIES
            }
            FcaError::Http(e) => {
                (e.is_timeout() || e.is_connect())
                    && network_errors.fetch_add(1, Ordering::Relaxed) < MAX_SERVER_ERROR_RETRIES
            }
        })
        .adjust(|e, backoff| match (e, backoff) {
            (_, None) => None,
            (
                FcaError::RateLimited {
                    retry_after: Some(wait),
                },
                _,
            ) => Some((*wait).min(self.max_retry_after)),
            (_, Some(d)) => Some(d),
        })
        .notify(|e, wait| {
            tracing::warn!(
                "{} for {}; retrying in {:.1}s",
                e,
                url.path(),
                wait.as_secs_f64()
            );
        })
        .await
    }
}

/// How long a `Retry-After` header asks us to wait: delay-seconds ("120") or
/// an HTTP date ("Wed, 21 Oct 2015 07:28:00 GMT", measured from `now`; a
/// date in the past means retry now). `None` if unreadable, so the normal
/// backoff applies.
pub fn parse_retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    let value = value.trim();
    if let Ok(secs) = value.parse::<u64>() {
        return Some(Duration::from_secs(secs));
    }
    let at = http_date_to_unix(value)?;
    let now = now.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    Some(Duration::from_secs(at.saturating_sub(now)))
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Seconds since 1970 for an HTTP date in any of the three formats RFC 9110
/// says recipients must accept:
///   IMF-fixdate  "Sun, 06 Nov 1994 08:49:37 GMT"
///   RFC 850      "Sunday, 06-Nov-94 08:49:37 GMT"
///   asctime      "Sun Nov  6 08:49:37 1994"
pub fn http_date_to_unix(s: &str) -> Option<u64> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    let (day, month, year, time) = match parts.as_slice() {
        [_, d, m, y, t, "GMT"] => (*d, *m, y.parse::<i64>().ok()?, *t),
        [_, dmy, t, "GMT"] => {
            let mut it = dmy.split('-');
            let (d, m, yy) = (it.next()?, it.next()?, it.next()?);
            if it.next().is_some() || yy.len() != 2 {
                return None;
            }
            // Two-digit years: 70-99 are 1970s-1990s, the rest 2000s.
            let yy: i64 = yy.parse().ok()?;
            (d, m, if yy >= 70 { 1900 + yy } else { 2000 + yy }, *t)
        }
        [_, m, d, t, y] => (*d, *m, y.parse::<i64>().ok()?, *t),
        _ => return None,
    };
    let day: i64 = day.parse().ok()?;
    let month = MONTHS.iter().position(|m| *m == month)? as i64 + 1;
    let hms: Vec<i64> = time
        .split(':')
        .map(|x| x.parse().ok())
        .collect::<Option<_>>()?;
    let [h, mi, sec] = hms.as_slice() else {
        return None;
    };
    if !(1..=31).contains(&day) || *h > 23 || *mi > 59 || *sec > 60 || year < 1970 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    u64::try_from(days * 86_400 + h * 3600 + mi * 60 + sec).ok()
}

/// Days since 1970-01-01 for a proleptic Gregorian date (H. Hinnant's
/// algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Format seconds since 1970 as an IMF-fixdate (for tests).
#[cfg(test)]
pub fn unix_to_http_date(t: u64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    let t = t as i64;
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // Inverse of days_from_civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{}, {d:02} {} {y} {:02}:{:02}:{:02} GMT",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[(m - 1) as usize],
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

/// Parse a base URL, making sure it ends in '/' so paths join under it.
pub fn base_url(s: &str) -> Result<Url, String> {
    let s = if s.ends_with('/') {
        s.to_string()
    } else {
        format!("{s}/")
    };
    Url::parse(&s).map_err(|e| format!("bad FCA base URL {s:?}: {e}"))
}

/// The full URL for `path` under `base`: the key used in raw_response.
pub fn join(base: &Url, path: &str) -> Result<Url, String> {
    base.join(path)
        .map_err(|e| format!("bad FCA path {path:?}: {e}"))
}
