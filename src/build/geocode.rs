//! Postcode geocoding via postcodes.io, cached in data/raw.sqlite.
//!
//! Every lookup result (found, terminated or not found) is cached, so a
//! rebuild never asks postcodes.io about the same postcode twice. With
//! `--offline` only the cache is used.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use backon::{ExponentialBuilder, Retryable};
use governor::{DefaultDirectRateLimiter, Quota, RateLimiter};
use reqwest::Url;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use super::Result;

pub const POSTCODES_IO: &str = "https://api.postcodes.io";
pub const BULK_LIMIT: usize = 100;
const REQUESTS_PER_SECOND: u32 = 4;
pub const SEED_MISMATCH_KM: f64 = 1.0;
/// Search radius for the nearest-postcode lookup. postcodes.io's default is
/// 100 m; 2000 m is its maximum.
const NEAREST_RADIUS_M: &str = "2000";

pub const STATUS_FOUND: &str = "found";
pub const STATUS_TERMINATED: &str = "terminated";
pub const STATUS_NOT_FOUND: &str = "not_found";

pub const LOCATION_POSTCODE: &str = "postcodes_io";
pub const LOCATION_TERMINATED: &str = "postcodes_io_terminated";

pub const ISSUE_SEED_LOCATION: &str = "seed_location_over_1km";
/// A postcode field listing several postcodes more than
/// [`POSTCODES_FAR_APART_KM`] apart.
pub const ISSUE_POSTCODES_FAR_APART: &str = "postcodes_far_apart";
pub const POSTCODES_FAR_APART_KM: f64 = 50.0;

const CACHE_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS postcode_cache (
    postcode      TEXT PRIMARY KEY,
    status        TEXT NOT NULL CHECK (status IN ('found', 'terminated', 'not_found')),
    latitude      REAL,
    longitude     REAL,
    region        TEXT,
    country       TEXT,
    response_json TEXT,
    fetched_at    TEXT NOT NULL
);

-- Nearest live postcode to a terminated postcode's location (for its region).
CREATE TABLE IF NOT EXISTS nearest_postcode_cache (
    latitude      REAL NOT NULL,
    longitude     REAL NOT NULL,
    status        TEXT NOT NULL CHECK (status IN ('found', 'not_found')),
    postcode      TEXT,
    region        TEXT,
    country       TEXT,
    distance_m    REAL,
    response_json TEXT,
    fetched_at    TEXT NOT NULL,
    PRIMARY KEY (latitude, longitude)
);
"#;

/// Uppercase, drop all whitespace, then one space before the last 3
/// characters. `None` for blank input.
pub fn normalise_postcode(raw: &str) -> Option<String> {
    let compact: String = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    if compact.is_empty() {
        return None;
    }
    if compact.len() < 5 || !compact.is_ascii() {
        return Some(compact);
    }
    let (outward, inward) = compact.split_at(compact.len() - 3);
    Some(format!("{outward} {inward}"))
}

#[derive(Debug, PartialEq)]
pub struct PickedPostcode {
    pub postcode: Option<String>,
    /// The field held two or more postcodes; the first valid one was used.
    pub several: bool,
}

/// Normalise a seed postcode field. Fields like "AB1 2CD;EF3 4GH" (split on
/// `;`, `/` or `,`) use the first part that looks like a postcode. If no part
/// does, the whole field is normalised as before.
pub fn pick_postcode(raw: &str) -> PickedPostcode {
    let parts: Vec<String> = raw
        .split([';', '/', ','])
        .filter_map(normalise_postcode)
        .collect();
    if parts.len() >= 2
        && let Some(first) = parts.iter().find(|p| is_plausible_postcode(p))
    {
        return PickedPostcode {
            postcode: Some(first.clone()),
            several: true,
        };
    }
    PickedPostcode {
        // Only separators and spaces: nothing there.
        postcode: if parts.is_empty() {
            None
        } else {
            normalise_postcode(raw)
        },
        several: false,
    }
}

/// Every plausible postcode listed in a seed postcode field (split as in
/// [`pick_postcode`]), normalised, duplicates dropped, in field order.
pub fn listed_postcodes(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for pc in raw.split([';', '/', ',']).filter_map(normalise_postcode) {
        if is_plausible_postcode(&pc) && !out.contains(&pc) {
            out.push(pc);
        }
    }
    out
}

/// The largest distance between any two points, with the pair (indexes).
/// `None` for fewer than two points.
pub fn max_pairwise_km(points: &[(f64, f64)]) -> Option<(f64, usize, usize)> {
    let mut best: Option<(f64, usize, usize)> = None;
    for i in 0..points.len() {
        for j in i + 1..points.len() {
            let km = haversine_km(points[i].0, points[i].1, points[j].0, points[j].1);
            if best.is_none_or(|(b, _, _)| km > b) {
                best = Some((km, i, j));
            }
        }
    }
    best
}

/// Shape check for a normalised UK postcode (e.g. "A9 9AA" to "AA9A 9AA").
/// Anything else is not sent to postcodes.io.
pub fn is_plausible_postcode(pc: &str) -> bool {
    let c: Vec<char> = pc.chars().filter(|c| *c != ' ').collect();
    let n = c.len();
    (5..=7).contains(&n)
        && c.iter().all(char::is_ascii_alphanumeric)
        && c[0].is_ascii_alphabetic()
        && c[n - 3].is_ascii_digit()
        && c[n - 2..].iter().all(char::is_ascii_alphabetic)
}

/// Great-circle distance in km.
pub fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const EARTH_RADIUS_KM: f64 = 6371.0088;
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = (lat2 - lat1).to_radians();
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_KM * a.sqrt().asin()
}

pub fn open_cache(path: &Path) -> Result<Connection> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir)?;
    }
    let conn = Connection::open(path)?;
    conn.execute_batch(CACHE_SCHEMA)?;
    Ok(conn)
}

#[derive(Debug)]
pub enum FetchError {
    Http(reqwest::Error),
    Status(u16),
}

impl FetchError {
    fn retryable(&self) -> bool {
        match self {
            FetchError::Status(code) => *code == 429 || *code >= 500,
            FetchError::Http(e) => e.is_timeout() || e.is_connect(),
        }
    }
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::Http(e) => write!(f, "postcodes.io request failed: {e}"),
            FetchError::Status(code) => write!(f, "postcodes.io returned HTTP {code}"),
        }
    }
}

impl std::error::Error for FetchError {}

/// Rate-limited postcodes.io client that retries 429 and 5xx responses.
pub struct Geocoder {
    client: reqwest::Client,
    base: Url,
    limiter: DefaultDirectRateLimiter,
    /// HTTP requests sent, retries included.
    pub requests: AtomicUsize,
}

impl Geocoder {
    pub fn new(base_url: &str) -> Result<Self> {
        let rate = NonZeroU32::new(REQUESTS_PER_SECOND).expect("non-zero rate");
        Ok(Self {
            client: reqwest::Client::builder()
                .user_agent("fca-map")
                .timeout(Duration::from_secs(30))
                .build()?,
            base: Url::parse(base_url)?,
            limiter: RateLimiter::direct(Quota::per_second(rate)),
            requests: AtomicUsize::new(0),
        })
    }

    fn url(&self, segments: &[&str]) -> Url {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .expect("base URL can have a path")
            .pop_if_empty()
            .extend(segments);
        url
    }

    /// Send with rate limiting and retries. 404 comes back as `(404, Null)`.
    async fn send(
        &self,
        make: impl Fn() -> reqwest::RequestBuilder,
    ) -> std::result::Result<(u16, Value), FetchError> {
        let make = &make;
        let this = self;
        (move || async move {
            this.limiter.until_ready().await;
            this.requests.fetch_add(1, Ordering::Relaxed);
            let resp = make().send().await.map_err(FetchError::Http)?;
            let code = resp.status().as_u16();
            if code == 429 || code >= 500 {
                return Err(FetchError::Status(code));
            }
            if code == 404 {
                return Ok((404, Value::Null));
            }
            let body = resp.json::<Value>().await.map_err(FetchError::Http)?;
            Ok((code, body))
        })
        .retry(
            ExponentialBuilder::default()
                .with_min_delay(Duration::from_millis(200))
                .with_max_delay(Duration::from_secs(10))
                .with_max_times(5)
                .with_jitter(),
        )
        .when(FetchError::retryable)
        .await
    }

    /// Bulk lookup of up to 100 postcodes: (query, result or None).
    pub async fn bulk(&self, postcodes: &[String]) -> Result<Vec<(String, Option<Value>)>> {
        assert!(postcodes.len() <= BULK_LIMIT);
        let url = self.url(&["postcodes"]);
        let body = json!({ "postcodes": postcodes });
        let (code, resp) = self
            .send(|| self.client.post(url.clone()).json(&body))
            .await?;
        if code != 200 {
            return Err(FetchError::Status(code).into());
        }
        let items = resp
            .get("result")
            .and_then(Value::as_array)
            .ok_or("postcodes.io bulk response has no result array")?;
        Ok(items
            .iter()
            .filter_map(|item| {
                let query = item.get("query")?.as_str()?.to_string();
                let result = item.get("result").filter(|r| r.is_object()).cloned();
                Some((query, result))
            })
            .collect())
    }

    /// Nearest live postcode to a point (reverse geocode), or None if there
    /// is none within postcodes.io's search radius.
    pub async fn nearest(&self, lat: f64, lon: f64) -> Result<Option<Value>> {
        let mut url = self.url(&["postcodes"]);
        url.query_pairs_mut()
            .append_pair("lon", &lon.to_string())
            .append_pair("lat", &lat.to_string())
            .append_pair("limit", "1")
            .append_pair("radius", NEAREST_RADIUS_M);
        let (code, resp) = self.send(|| self.client.get(url.clone())).await?;
        match code {
            200 => Ok(resp
                .get("result")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .filter(|r| r.is_object())
                .cloned()),
            404 => Ok(None),
            other => Err(FetchError::Status(other).into()),
        }
    }

    /// Terminated-postcode lookup: the result object, or None if unknown.
    pub async fn terminated(&self, postcode: &str) -> Result<Option<Value>> {
        let url = self.url(&["terminated_postcodes", postcode]);
        let (code, resp) = self.send(|| self.client.get(url.clone())).await?;
        match code {
            200 => Ok(resp.get("result").filter(|r| r.is_object()).cloned()),
            404 => Ok(None),
            other => Err(FetchError::Status(other).into()),
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct CacheStats {
    pub postcodes: usize,
    pub from_cache: usize,
    pub looked_up: usize,
    pub bulk_requests: usize,
    pub terminated_requests: usize,
    /// Offline only: postcodes with no cache entry.
    pub not_in_cache: usize,
}

fn insert_cache(
    cache: &Connection,
    postcode: &str,
    status: &str,
    result: Option<&Value>,
) -> Result<()> {
    let f = |k: &str| result.and_then(|r| r.get(k)).and_then(Value::as_f64);
    let s = |k: &str| result.and_then(|r| r.get(k)).and_then(Value::as_str);
    cache.execute(
        "INSERT OR REPLACE INTO postcode_cache
             (postcode, status, latitude, longitude, region, country, response_json, fetched_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
        params![
            postcode,
            status,
            f("latitude"),
            f("longitude"),
            s("region"),
            s("country"),
            result.map(Value::to_string),
        ],
    )?;
    Ok(())
}

/// Make sure every postcode in `postcodes` has a cache entry, looking up the
/// missing ones (unless `geocoder` is None, i.e. offline).
pub async fn fill_cache(
    cache: &Connection,
    postcodes: &BTreeSet<String>,
    geocoder: Option<&Geocoder>,
) -> Result<CacheStats> {
    let mut stats = CacheStats {
        postcodes: postcodes.len(),
        ..Default::default()
    };
    let missing: Vec<String> = {
        let mut exists = cache.prepare("SELECT 1 FROM postcode_cache WHERE postcode = ?1")?;
        let mut missing = Vec::new();
        for pc in postcodes {
            if exists.exists([pc])? {
                stats.from_cache += 1;
            } else {
                missing.push(pc.clone());
            }
        }
        missing
    };
    let Some(geocoder) = geocoder else {
        stats.not_in_cache = missing.len();
        return Ok(stats);
    };
    stats.looked_up = missing.len();

    let mut unmatched = Vec::new();
    let batches = missing.len().div_ceil(BULK_LIMIT);
    for (i, chunk) in missing.chunks(BULK_LIMIT).enumerate() {
        if i % 10 == 0 {
            tracing::info!("postcodes.io bulk lookup {}/{batches}", i + 1);
        }
        let results = geocoder.bulk(chunk).await?;
        stats.bulk_requests += 1;
        let mut found = BTreeSet::new();
        for (query, result) in &results {
            if let Some(r) = result {
                insert_cache(cache, query, STATUS_FOUND, Some(r))?;
                found.insert(query.as_str());
            }
        }
        unmatched.extend(
            chunk
                .iter()
                .filter(|pc| !found.contains(pc.as_str()))
                .cloned(),
        );
    }

    if !unmatched.is_empty() {
        tracing::info!(
            "checking {} postcodes against terminated_postcodes",
            unmatched.len()
        );
    }
    for pc in &unmatched {
        let result = geocoder.terminated(pc).await?;
        stats.terminated_requests += 1;
        let has_coords = result.as_ref().is_some_and(|r| {
            r.get("latitude").is_some_and(Value::is_f64)
                && r.get("longitude").is_some_and(Value::is_f64)
        });
        let status = if has_coords {
            STATUS_TERMINATED
        } else {
            STATUS_NOT_FOUND
        };
        insert_cache(cache, pc, status, result.as_ref())?;
    }
    Ok(stats)
}

/// Cached nearest-live-postcode lookups for terminated postcodes' coordinates.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct NearestStats {
    /// Distinct terminated-postcode locations needing a region.
    pub locations: usize,
    pub from_cache: usize,
    pub requests: usize,
    /// Offline only: locations with no cache entry.
    pub not_in_cache: usize,
}

/// For every terminated postcode in `postcodes`, make sure the nearest live
/// postcode to its location is cached (unless offline).
pub async fn fill_nearest_cache(
    cache: &Connection,
    postcodes: &BTreeSet<String>,
    geocoder: Option<&Geocoder>,
) -> Result<NearestStats> {
    let mut locations: BTreeSet<(OrdF64, OrdF64)> = BTreeSet::new();
    {
        let mut terminated = cache.prepare(
            "SELECT latitude, longitude FROM postcode_cache
             WHERE postcode = ?1 AND status = 'terminated'
               AND latitude IS NOT NULL AND longitude IS NOT NULL",
        )?;
        for pc in postcodes {
            if let Some((lat, lon)) = terminated
                .query_row([pc], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, f64>(1)?)))
                .optional()?
            {
                locations.insert((OrdF64(lat), OrdF64(lon)));
            }
        }
    }
    let mut stats = NearestStats {
        locations: locations.len(),
        ..Default::default()
    };
    let mut exists = cache
        .prepare("SELECT 1 FROM nearest_postcode_cache WHERE latitude = ?1 AND longitude = ?2")?;
    for (OrdF64(lat), OrdF64(lon)) in locations {
        if exists.exists(params![lat, lon])? {
            stats.from_cache += 1;
            continue;
        }
        let Some(geocoder) = geocoder else {
            stats.not_in_cache += 1;
            continue;
        };
        let result = geocoder.nearest(lat, lon).await?;
        stats.requests += 1;
        let s = |k: &str| {
            result
                .as_ref()
                .and_then(|r| r.get(k))
                .and_then(Value::as_str)
        };
        cache.execute(
            "INSERT OR REPLACE INTO nearest_postcode_cache
                 (latitude, longitude, status, postcode, region, country, distance_m,
                  response_json, fetched_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
            params![
                lat,
                lon,
                if result.is_some() {
                    STATUS_FOUND
                } else {
                    STATUS_NOT_FOUND
                },
                s("postcode"),
                s("region"),
                s("country"),
                result
                    .as_ref()
                    .and_then(|r| r.get("distance"))
                    .and_then(Value::as_f64),
                result.as_ref().map(Value::to_string),
            ],
        )?;
    }
    Ok(stats)
}

/// f64 with a total order, for de-duplicating coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
struct OrdF64(f64);
impl Eq for OrdF64 {}
impl PartialOrd for OrdF64 {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for OrdF64 {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

pub const DISTANCE_BANDS: [(&str, &str); 5] = [
    ("seed_dist_0_1km", "0-1 km"),
    ("seed_dist_1_5km", "1-5 km"),
    ("seed_dist_5_20km", "5-20 km"),
    ("seed_dist_20_100km", "20-100 km"),
    ("seed_dist_over_100km", "over 100 km"),
];

/// Index into [`DISTANCE_BANDS`]. 1 km exactly counts as 0-1 km, matching
/// "more than 1 km" for the mismatch count.
pub fn distance_band(km: f64) -> usize {
    match km {
        k if k <= 1.0 => 0,
        k if k <= 5.0 => 1,
        k if k <= 20.0 => 2,
        k if k <= 100.0 => 3,
        _ => 4,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FarFirm {
    pub frn: String,
    pub name: Option<String>,
    pub postcode: Option<String>,
    pub km: f64,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct GeoSummary {
    pub offline: bool,
    pub cache: CacheStats,
    pub nearest: NearestStats,
    pub placed: i64,
    pub placed_terminated: i64,
    /// Terminated-postcode firms that got a region from the nearest live postcode.
    pub terminated_with_region: i64,
    pub no_postcode: i64,
    pub invalid_postcode: i64,
    pub not_found: i64,
    pub not_in_cache: i64,
    pub seed_compared: i64,
    pub seed_over_1km: i64,
    pub seed_bands: [i64; 5],
    pub seed_largest: Vec<FarFirm>,
    /// Multiple-postcode fields with 2+ placeable postcodes, compared.
    pub multi_checked: i64,
    /// Multiple-postcode fields with fewer than 2 placeable postcodes.
    pub multi_unchecked: i64,
    /// Of those compared, how many are more than 50 km apart.
    pub postcodes_far_apart: i64,
    /// Multiple-postcode firms placed at a later listed postcode because the
    /// first well-formed one isn't known to postcodes.io.
    pub multi_repicked: i64,
}

impl fmt::Display for GeoSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (c, n) = (&self.cache, &self.nearest);
        if self.offline {
            writeln!(
                f,
                "Geocoding (offline, cache only): {} postcodes, {} cached, {} not in cache; \
                 {} nearest-postcode lookups cached, {} not in cache",
                c.postcodes, c.from_cache, c.not_in_cache, n.from_cache, n.not_in_cache
            )?;
        } else {
            writeln!(
                f,
                "Geocoding: {} postcodes, {} from cache, {} looked up; \
                 postcodes.io requests: {} bulk + {} terminated + {} nearest = {}",
                c.postcodes,
                c.from_cache,
                c.looked_up,
                c.bulk_requests,
                c.terminated_requests,
                n.requests,
                c.bulk_requests + c.terminated_requests + n.requests
            )?;
        }
        writeln!(
            f,
            "Firms placed: {} ({} via terminated postcode, {} of those with a region \
             from the nearest live postcode)",
            self.placed, self.placed_terminated, self.terminated_with_region
        )?;
        let unplaced =
            self.no_postcode + self.invalid_postcode + self.not_found + self.not_in_cache;
        write!(
            f,
            "Firms not placed: {unplaced} (no postcode {}, invalid postcode {}, not found {}",
            self.no_postcode, self.invalid_postcode, self.not_found
        )?;
        if self.offline {
            write!(f, ", not in cache {}", self.not_in_cache)?;
        }
        writeln!(f, ")")?;
        writeln!(
            f,
            "Seed coordinates vs postcodes.io: {} compared, {} more than {SEED_MISMATCH_KM} km apart",
            self.seed_compared, self.seed_over_1km
        )?;
        for ((_, label), count) in DISTANCE_BANDS.iter().zip(self.seed_bands) {
            writeln!(f, "  {count:>7}  {label}")?;
        }
        writeln!(
            f,
            "Multiple-postcode fields: {} compared, {} more than {POSTCODES_FAR_APART_KM} km apart \
             (postcodes_far_apart), {} with fewer than 2 placeable postcodes; \
             {} placed at a later listed postcode (first not found)",
            self.multi_checked, self.postcodes_far_apart, self.multi_unchecked, self.multi_repicked
        )?;
        write!(f, "  Largest differences:")?;
        for far in &self.seed_largest {
            write!(
                f,
                "\n    {}  {}  {}  {:.1} km",
                far.frn,
                far.name.as_deref().unwrap_or("(no name)"),
                far.postcode.as_deref().unwrap_or("(no postcode)"),
                far.km
            )?;
        }
        Ok(())
    }
}

/// Geocode every firm in `conn` (market DB) using the cache at `raw_path`,
/// then compare with the seed's coordinates and record build stats.
pub async fn geocode(
    conn: &Connection,
    raw_path: &Path,
    geocoder: Option<&Geocoder>,
) -> Result<GeoSummary> {
    let postcodes = firm_postcodes(conn)?;

    // Every postcode listed in multiple-postcode fields, to compare them.
    let multi: Vec<(String, Vec<String>)> = conn
        .prepare("SELECT frn, detail FROM data_issue WHERE issue = ?1 ORDER BY frn")?
        .query_map([super::ISSUE_MULTIPLE_POSTCODES], |r| {
            Ok((r.get(0)?, listed_postcodes(&r.get::<_, String>(1)?)))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut lookup = postcodes.clone();
    lookup.extend(multi.iter().flat_map(|(_, pcs)| pcs.iter().cloned()));

    let cache = open_cache(raw_path)?;
    let cache_stats = fill_cache(&cache, &lookup, geocoder).await?;
    let multi_repicked = repick_multi_postcodes(conn, &cache, &multi)?;
    let postcodes = if multi_repicked > 0 {
        firm_postcodes(conn)?
    } else {
        postcodes
    };
    // Nearest-postcode regions are only needed for the postcodes firms use.
    let nearest_stats = fill_nearest_cache(&cache, &postcodes, geocoder).await?;
    drop(cache);

    let raw = raw_path.to_str().ok_or("raw.sqlite path is not UTF-8")?;
    conn.execute("ATTACH DATABASE ?1 AS raw", [raw])?;
    let summary = GeoSummary {
        offline: geocoder.is_none(),
        cache: cache_stats,
        nearest: nearest_stats,
        multi_repicked,
        ..Default::default()
    };
    let result = apply(conn, summary, &multi);
    conn.execute("DETACH DATABASE raw", [])?;
    result
}

/// Distinct plausible postcodes the firms use.
fn firm_postcodes(conn: &Connection) -> Result<BTreeSet<String>> {
    Ok(conn
        .prepare("SELECT DISTINCT postcode FROM firm WHERE postcode IS NOT NULL")?
        .query_map([], |r| r.get::<_, String>(0))?
        .filter(|pc| pc.as_ref().map_or(true, |pc| is_plausible_postcode(pc)))
        .collect::<rusqlite::Result<_>>()?)
}

/// A firm whose field lists several postcodes is placed at the first one
/// postcodes.io knows (found or terminated, with coordinates). The loader
/// picked the first well-formed one; if that isn't placeable but a later
/// one is, switch the firm (and its contact row) to it. Returns how many
/// firms were switched. Only the cache is used.
fn repick_multi_postcodes(
    conn: &Connection,
    cache: &Connection,
    multi: &[(String, Vec<String>)],
) -> Result<i64> {
    let mut placeable = cache.prepare(
        "SELECT 1 FROM postcode_cache WHERE postcode = ?1 AND status IN ('found', 'terminated')
           AND latitude IS NOT NULL AND longitude IS NOT NULL",
    )?;
    let mut current = conn.prepare("SELECT postcode FROM firm WHERE frn = ?1")?;
    let mut switched = 0;
    for (frn, pcs) in multi {
        let now: Option<String> = current.query_row([frn], |r| r.get(0))?;
        if let Some(pc) = &now
            && placeable.exists([pc])?
        {
            continue;
        }
        let mut better = None;
        for pc in pcs {
            if placeable.exists([pc])? {
                better = Some(pc);
                break;
            }
        }
        let Some(better) = better else { continue };
        conn.execute(
            "UPDATE firm SET postcode = ?2 WHERE frn = ?1",
            params![frn, better],
        )?;
        conn.execute(
            "UPDATE firm_contact SET postcode = ?2 WHERE frn = ?1 AND postcode IS ?3",
            params![frn, better, now],
        )?;
        switched += 1;
    }
    Ok(switched)
}

/// Region rule, as SQL over a table alias with `region` and `country`:
/// postcodes.io's region, or its country for Scotland, Wales and Northern
/// Ireland, where region is empty.
fn region_sql(alias: &str) -> String {
    format!(
        "CASE
             WHEN NULLIF(TRIM({alias}.region), '') IS NOT NULL THEN {alias}.region
             WHEN {alias}.country IN ('Scotland', 'Wales', 'Northern Ireland') THEN {alias}.country
         END"
    )
}

fn apply(
    conn: &Connection,
    mut summary: GeoSummary,
    multi: &[(String, Vec<String>)],
) -> Result<GeoSummary> {
    // Terminated postcodes have no region of their own: use the nearest live
    // postcode's region instead.
    // District (admin_district and its code) comes from the cached response
    // the same way: the postcode's own, or the nearest live postcode's.
    let district = |path: &str| {
        format!(
            "CASE c.status
                 WHEN 'terminated' THEN (
                     SELECT NULLIF(TRIM(json_extract(n.response_json, '{path}')), '')
                     FROM raw.nearest_postcode_cache n
                     WHERE n.latitude = c.latitude AND n.longitude = c.longitude)
                 ELSE NULLIF(TRIM(json_extract(c.response_json, '{path}')), '')
             END"
        )
    };
    let sql = format!(
        "UPDATE firm SET (latitude, longitude, region, district, district_code,
                          has_location, location_source) = (
             SELECT c.latitude, c.longitude,
                    CASE c.status
                        WHEN 'terminated' THEN (
                            SELECT {nearest_region} FROM raw.nearest_postcode_cache n
                            WHERE n.latitude = c.latitude AND n.longitude = c.longitude)
                        ELSE {own_region}
                    END,
                    {district_name},
                    {district_code},
                    1,
                    CASE c.status WHEN 'terminated' THEN ?1 ELSE ?2 END
             FROM raw.postcode_cache c WHERE c.postcode = firm.postcode)
         WHERE EXISTS (SELECT 1 FROM raw.postcode_cache c
                       WHERE c.postcode = firm.postcode
                         AND c.status IN ('found', 'terminated')
                         AND c.latitude IS NOT NULL AND c.longitude IS NOT NULL)",
        nearest_region = region_sql("n"),
        own_region = region_sql("c"),
        district_name = district("$.admin_district"),
        district_code = district("$.codes.admin_district"),
    );
    conn.execute(&sql, params![LOCATION_TERMINATED, LOCATION_POSTCODE])?;

    let mut rows = conn.prepare(
        "SELECT f.postcode, c.status, f.has_location, f.location_source, f.region IS NOT NULL,
                EXISTS (SELECT 1 FROM data_issue d
                        WHERE d.frn = f.frn AND d.issue = 'invalid_postcode')
         FROM firm f LEFT JOIN raw.postcode_cache c ON c.postcode = f.postcode
         WHERE f.source = 'gtm_seed'",
    )?;
    let mut rows = rows.query([])?;
    while let Some(r) = rows.next()? {
        let postcode: Option<String> = r.get(0)?;
        let status: Option<String> = r.get(1)?;
        let placed: bool = r.get(2)?;
        let source: Option<String> = r.get(3)?;
        let has_region: bool = r.get(4)?;
        let invalid: bool = r.get(5)?;
        match (postcode, status) {
            _ if placed => {
                summary.placed += 1;
                if source.as_deref() == Some(LOCATION_TERMINATED) {
                    summary.placed_terminated += 1;
                    summary.terminated_with_region += i64::from(has_region);
                }
            }
            _ if invalid => summary.invalid_postcode += 1,
            (None, _) => summary.no_postcode += 1,
            (Some(pc), _) if !is_plausible_postcode(&pc) => summary.invalid_postcode += 1,
            (Some(_), None) => summary.not_in_cache += 1,
            (Some(_), Some(_)) => summary.not_found += 1,
        }
    }
    drop(rows);

    // Seed coordinates vs postcodes.io location.
    let mut far: Vec<FarFirm> = Vec::new();
    {
        let mut pairs = conn.prepare(
            "SELECT f.frn, f.name, f.postcode, f.latitude, f.longitude,
                    s.seed_latitude, s.seed_longitude
             FROM firm f JOIN seed_extra s ON s.frn = f.frn
             WHERE f.has_location = 1
               AND s.seed_latitude IS NOT NULL AND s.seed_longitude IS NOT NULL",
        )?;
        let mut pairs = pairs.query([])?;
        let mut ins_issue =
            conn.prepare("INSERT INTO data_issue (frn, issue, detail) VALUES (?1, ?2, ?3)")?;
        while let Some(r) = pairs.next()? {
            let frn: String = r.get(0)?;
            let km = haversine_km(r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?);
            summary.seed_compared += 1;
            summary.seed_bands[distance_band(km)] += 1;
            if km > SEED_MISMATCH_KM {
                summary.seed_over_1km += 1;
                ins_issue.execute(params![frn, ISSUE_SEED_LOCATION, format!("{km:.1} km")])?;
            }
            far.push(FarFirm {
                frn,
                name: r.get(1)?,
                postcode: r.get(2)?,
                km,
            });
        }
    }
    // Multiple-postcode fields: how far apart are the listed postcodes?
    {
        let mut coords = conn.prepare(
            "SELECT latitude, longitude FROM raw.postcode_cache
             WHERE postcode = ?1 AND status IN ('found', 'terminated')
               AND latitude IS NOT NULL AND longitude IS NOT NULL",
        )?;
        let mut ins_issue =
            conn.prepare("INSERT INTO data_issue (frn, issue, detail) VALUES (?1, ?2, ?3)")?;
        for (frn, pcs) in multi {
            let mut placed: Vec<(&str, (f64, f64))> = Vec::new();
            for pc in pcs {
                if let Some(ll) = coords
                    .query_row([pc], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?
                {
                    placed.push((pc, ll));
                }
            }
            let points: Vec<(f64, f64)> = placed.iter().map(|(_, ll)| *ll).collect();
            let Some((km, i, j)) = max_pairwise_km(&points) else {
                summary.multi_unchecked += 1;
                continue;
            };
            summary.multi_checked += 1;
            if km > POSTCODES_FAR_APART_KM {
                summary.postcodes_far_apart += 1;
                ins_issue.execute(params![
                    frn,
                    ISSUE_POSTCODES_FAR_APART,
                    format!("{km:.1} km ({} to {})", placed[i].0, placed[j].0)
                ])?;
            }
        }
    }

    far.sort_by(|a, b| b.km.total_cmp(&a.km).then_with(|| a.frn.cmp(&b.frn)));
    far.truncate(3);
    summary.seed_largest = far;

    let mut ins_stat =
        conn.prepare("INSERT OR REPLACE INTO build_stat (key, value) VALUES (?1, ?2)")?;
    let mut stats = vec![
        ("firms_placed", summary.placed),
        ("firms_placed_terminated", summary.placed_terminated),
        (
            "firms_terminated_with_region",
            summary.terminated_with_region,
        ),
        ("firms_unplaced_no_postcode", summary.no_postcode),
        ("firms_unplaced_invalid_postcode", summary.invalid_postcode),
        ("firms_unplaced_not_found", summary.not_found),
        ("firms_unplaced_not_in_cache", summary.not_in_cache),
        ("seed_coords_compared", summary.seed_compared),
        ("seed_coords_over_1km", summary.seed_over_1km),
        ("multi_postcode_compared", summary.multi_checked),
        ("multi_postcode_uncompared", summary.multi_unchecked),
        ("postcodes_far_apart", summary.postcodes_far_apart),
        ("multi_postcode_repicked", summary.multi_repicked),
    ];
    for ((key, _), count) in DISTANCE_BANDS.iter().zip(summary.seed_bands) {
        stats.push((key, count));
    }
    for (key, value) in stats {
        ins_stat.execute(params![key, value])?;
    }
    Ok(summary)
}
