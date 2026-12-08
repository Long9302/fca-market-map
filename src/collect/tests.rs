//! Collect tests against wiremock only. No real FCA requests.

use std::collections::HashSet;
use std::io::Write;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::store::RawStore;
use super::*;
use crate::fca::{Auth, FcaClient, FcaConfig, RateLimits};

const KEY: &str = "test-key-SECRET-5d1c9e";
const EMAIL: &str = "intern@example.com";

fn config(server: &MockServer) -> FcaConfig {
    FcaConfig {
        base_url: format!("{}/services/V0.1/", server.uri()),
        retry_min_delay: Duration::from_millis(10),
        ..Default::default()
    }
}

/// Fast limits for tests that aren't about the rate.
fn fast_config(server: &MockServer) -> FcaConfig {
    FcaConfig {
        limits: RateLimits {
            per_second: 1000,
            window_max: 10_000,
            window: Duration::from_secs(10),
        },
        ..config(server)
    }
}

fn client(cfg: &FcaConfig) -> FcaClient {
    FcaClient::new(cfg, &Auth::new(EMAIL, KEY)).unwrap()
}

fn temp_store() -> (tempdir::Dir, RawStore) {
    let dir = tempdir::Dir::new();
    let store = RawStore::open(&dir.path.join("raw.sqlite")).unwrap();
    (dir, store)
}

/// Minimal temp dir (no extra dependency).
mod tempdir {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub struct Dir {
        pub path: PathBuf,
    }

    impl Dir {
        pub fn new() -> Self {
            static N: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "fca-collect-test-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

fn saved_rows(store: &RawStore) -> Vec<(String, u16)> {
    let mut stmt = store
        .conn()
        .prepare("SELECT url, status_code FROM raw_response ORDER BY url")
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn data_page(items: usize) -> ResponseTemplate {
    let data: Vec<_> = (0..items).map(|i| serde_json::json!({ "n": i })).collect();
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "Status": "FSR-API-04-01-00",
        "ResultInfo": {},
        "Data": data,
    }))
}

fn empty_page() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "Status": "FSR-API-04-01-11",
        "ResultInfo": null,
        "Data": null,
    }))
}

/// Replies with each template in turn, then repeats the last.
struct Sequence {
    replies: Vec<ResponseTemplate>,
    next: Mutex<usize>,
}

impl Sequence {
    fn new(replies: Vec<ResponseTemplate>) -> Self {
        Self {
            replies,
            next: Mutex::new(0),
        }
    }
}

impl Respond for Sequence {
    fn respond(&self, _: &Request) -> ResponseTemplate {
        let mut n = self.next.lock().unwrap();
        let i = (*n).min(self.replies.len() - 1);
        *n += 1;
        self.replies[i].clone()
    }
}

/// Mocks for one firm: fixed endpoints 200, Individuals 1 page + empty,
/// AR 1 page + empty.
async fn mock_firm(server: &MockServer, frn: &str) {
    for p in ["", "/Address", "/Permissions"] {
        Mock::given(method("GET"))
            .and(path(format!("/services/V0.1/Firm/{frn}{p}")))
            .respond_with(data_page(1))
            .mount(server)
            .await;
    }
    for p in ["Individuals", "AR"] {
        Mock::given(method("GET"))
            .and(path(format!("/services/V0.1/Firm/{frn}/{p}")))
            .and(query_param("pgnp", "1"))
            .respond_with(data_page(2))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!("/services/V0.1/Firm/{frn}/{p}")))
            .and(query_param("pgnp", "2"))
            .respond_with(empty_page())
            .mount(server)
            .await;
    }
}

#[tokio::test]
async fn twenty_requests_take_at_least_4_5_seconds() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(data_page(1))
        .expect(20)
        .mount(&server)
        .await;
    let client = client(&config(&server)); // default 4/s
    let start = Instant::now();
    for i in 0..20 {
        let reply = client.get(&format!("Firm/{i}")).await.unwrap();
        assert_eq!(reply.status, 200);
    }
    let took = start.elapsed();
    assert!(
        took >= Duration::from_millis(4500),
        "20 requests took {took:?}"
    );
    assert_eq!(client.requests_made(), 20);
}

#[tokio::test]
async fn window_cap_holds_back_bursts() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(data_page(1))
        .mount(&server)
        .await;
    let cfg = FcaConfig {
        limits: RateLimits {
            per_second: 1000,
            window_max: 3,
            window: Duration::from_millis(600),
        },
        ..config(&server)
    };
    let client = client(&cfg);
    let start = Instant::now();
    for i in 0..4 {
        client.get(&format!("Firm/{i}")).await.unwrap();
    }
    // The 4th request must wait for the first to leave the 600 ms window.
    assert!(start.elapsed() >= Duration::from_millis(590));
}

#[tokio::test]
async fn retries_429_then_saves_once() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/100001"))
        .respond_with(Sequence::new(vec![
            ResponseTemplate::new(429).insert_header("Retry-After", "1"),
            data_page(1),
        ]))
        .expect(2)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let start = Instant::now();
    let mut c = Crawler {
        client: &client,
        store: &store,
        stop: &stop,
        stats: CrawlStats::default(),
    };
    let got = c.fetch("Firm/100001").await.unwrap();
    assert!(matches!(got, Fetched::Reply { status: 200, .. }));
    assert!(
        start.elapsed() >= Duration::from_millis(950),
        "Retry-After ignored"
    );
    assert_eq!(client.requests_made(), 2);
    let rows = saved_rows(&store);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1, 200);
}

#[tokio::test]
async fn retries_500_500_then_saves_200() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/100002/Address"))
        .respond_with(Sequence::new(vec![
            ResponseTemplate::new(500),
            ResponseTemplate::new(503),
            data_page(1),
        ]))
        .expect(3)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let mut c = Crawler {
        client: &client,
        store: &store,
        stop: &stop,
        stats: CrawlStats::default(),
    };
    c.fetch("Firm/100002/Address").await.unwrap();
    assert_eq!(c.stats.errors, 0);
    assert_eq!(saved_rows(&store).len(), 1);
    assert_eq!(saved_rows(&store)[0].1, 200);
}

#[tokio::test]
async fn persistent_500_is_not_saved() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(500))
        .expect(1 + crate::fca::MAX_SERVER_ERROR_RETRIES as u64)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let mut c = Crawler {
        client: &client,
        store: &store,
        stop: &stop,
        stats: CrawlStats::default(),
    };
    assert!(matches!(c.fetch("Firm/1").await.unwrap(), Fetched::Failed));
    assert_eq!(c.stats.errors, 1);
    assert!(
        saved_rows(&store).is_empty(),
        "5xx must not be saved as final"
    );
}

#[tokio::test]
async fn saves_404_without_retry_and_skips_it_next_time() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/999999"))
        .respond_with(ResponseTemplate::new(404).set_body_string("not found"))
        .expect(1)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    for _ in 0..2 {
        let mut c = Crawler {
            client: &client,
            store: &store,
            stop: &stop,
            stats: CrawlStats::default(),
        };
        let got = c.fetch("Firm/999999").await.unwrap();
        assert!(matches!(got, Fetched::Reply { status: 404, .. }));
    }
    assert_eq!(client.requests_made(), 1);
    assert_eq!(saved_rows(&store)[0].1, 404);
}

#[tokio::test]
async fn other_4xx_saved_not_retried_and_refetched_next_run() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401))
        .expect(2)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    for _ in 0..2 {
        let mut c = Crawler {
            client: &client,
            store: &store,
            stop: &stop,
            stats: CrawlStats::default(),
        };
        c.fetch("Firm/1").await.unwrap();
    }
    // One request per run: not retried within a run, not final across runs.
    assert_eq!(client.requests_made(), 2);
}

#[tokio::test]
async fn paging_stops_at_empty_page() {
    let server = MockServer::start().await;
    for page in 1..=3 {
        Mock::given(method("GET"))
            .and(path("/services/V0.1/Firm/100003/Individuals"))
            .and(query_param("pgnp", page.to_string()))
            .respond_with(data_page(25))
            .expect(1)
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/100003/Individuals"))
        .and(query_param("pgnp", "4"))
        .respond_with(empty_page())
        .expect(1)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let mut c = Crawler {
        client: &client,
        store: &store,
        stop: &stop,
        stats: CrawlStats::default(),
    };
    assert!(c.fetch_paged("Firm/100003/Individuals").await.unwrap());
    assert_eq!(client.requests_made(), 4);
    let rows = saved_rows(&store);
    assert_eq!(rows.len(), 4, "3 data pages plus the empty page");
    assert!(rows[3].0.ends_with("Individuals?pgnp=4"));
}

#[tokio::test]
async fn paging_stops_at_error_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("pgnp", "1"))
        .respond_with(data_page(5))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(query_param("pgnp", "2"))
        .respond_with(ResponseTemplate::new(400))
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let mut c = Crawler {
        client: &client,
        store: &store,
        stop: &stop,
        stats: CrawlStats::default(),
    };
    c.fetch_paged("Firm/1/AR").await.unwrap();
    assert_eq!(client.requests_made(), 2);
}

#[test]
fn page_is_last_cases() {
    assert!(page_is_last(404, "{}"));
    assert!(page_is_last(200, "not json"));
    assert!(page_is_last(200, r#"{"Data": null}"#));
    assert!(page_is_last(200, r#"{"Data": []}"#));
    assert!(page_is_last(200, r#"{"Status": "x"}"#));
    assert!(!page_is_last(200, r#"{"Data": [{"a": 1}]}"#));
}

#[tokio::test]
async fn second_run_makes_no_requests() {
    let server = MockServer::start().await;
    mock_firm(&server, "100010").await;
    mock_firm(&server, "100011").await;
    let (_dir, store) = temp_store();
    let frns = vec!["100010".to_string(), "100011".to_string()];
    let networks: HashSet<String> = ["100011".to_string()].into();
    let stop = AtomicBool::new(false);

    let first = client(&fast_config(&server));
    let s1 = crawl(&first, &store, &frns, &networks, &stop)
        .await
        .unwrap();
    // 100010: 3 fixed + 2 Individuals pages; 100011: same + 2 AR pages.
    assert_eq!(s1.requests, 12);
    assert_eq!(s1.saved, 12);
    assert!(!s1.interrupted);

    let base = crate::fca::base_url(&fast_config(&server).base_url).unwrap();
    assert_eq!(
        plan(&base, &store, &frns, &networks, 4).unwrap().requests,
        0
    );

    let second = client(&fast_config(&server));
    let s2 = crawl(&second, &store, &frns, &networks, &stop)
        .await
        .unwrap();
    assert_eq!(s2.requests, 0);
    assert_eq!(s2.skipped, 12);

    let runs: Vec<(i64, i64)> = store
        .conn()
        .prepare("SELECT requests_made, errors FROM collection_run ORDER BY run_id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(runs, vec![(12, 0), (0, 0)]);
}

#[tokio::test]
async fn ctrl_c_stops_and_rerun_continues() {
    let server = MockServer::start().await;
    mock_firm(&server, "100020").await;
    let (_dir, store) = temp_store();
    let frns = vec!["100020".to_string()];
    let none = HashSet::new();

    // Stop flag already set: nothing is fetched, run marked interrupted.
    let stopped = AtomicBool::new(true);
    let c1 = client(&fast_config(&server));
    let s1 = crawl(&c1, &store, &frns, &none, &stopped).await.unwrap();
    assert!(s1.interrupted);
    assert_eq!(s1.requests, 0);

    // Save part of the firm, as if Ctrl+C came mid-way.
    let c2 = client(&fast_config(&server));
    let reply = c2.get("Firm/100020").await.unwrap();
    store.save(&reply.url, reply.status, &reply.body).unwrap();

    let go = AtomicBool::new(false);
    let c3 = client(&fast_config(&server));
    let s3 = crawl(&c3, &store, &frns, &none, &go).await.unwrap();
    assert_eq!(s3.skipped, 1);
    assert_eq!(s3.requests, 4, "Address, Permissions, Individuals p1 + p2");
}

#[tokio::test]
async fn plan_counts_unsaved_urls_without_requests() {
    let server = MockServer::start().await;
    // Any request would fail this test.
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let base = crate::fca::base_url(&config(&server).base_url).unwrap();
    let frns = vec!["1".to_string(), "2".to_string()];
    let networks: HashSet<String> = ["2".to_string()].into();
    let p = plan(&base, &store, &frns, &networks, 4).unwrap();
    // 1: 3 + Individuals; 2: 3 + Individuals + AR.
    assert_eq!(p.requests, 9);
    assert_eq!(p.seconds(), 2.25);

    // Saved: Firm/1 and two non-empty Individuals pages of firm 1.
    let page = r#"{"Data":[{"a":1}]}"#;
    store
        .save(base.join("Firm/1").unwrap().as_str(), 200, page)
        .unwrap();
    store
        .save(
            base.join("Firm/1/Individuals?pgnp=1").unwrap().as_str(),
            200,
            page,
        )
        .unwrap();
    store
        .save(
            base.join("Firm/1/Individuals?pgnp=2").unwrap().as_str(),
            200,
            page,
        )
        .unwrap();
    // A 429 is never final; a 401 row isn't either.
    store
        .save(base.join("Firm/1/Address").unwrap().as_str(), 401, "")
        .unwrap();
    let p = plan(&base, &store, &frns, &networks, 4).unwrap();
    assert_eq!(
        p.requests, 8,
        "Firm/1 skipped; Individuals p3 still to fetch"
    );
}

#[tokio::test]
async fn auth_key_sent_but_never_stored_or_logged() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(header("x-auth-key", KEY))
        .and(header("x-auth-email", EMAIL))
        .and(path("/services/V0.1/Firm/100030"))
        .respond_with(Sequence::new(vec![
            ResponseTemplate::new(500),
            ResponseTemplate::new(429).insert_header("Retry-After", "0"),
            data_page(1),
        ]))
        .expect(3)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(header("x-auth-key", KEY))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let logs = test_logs();

    let dir = tempdir::Dir::new();
    let db = dir.path.join("raw.sqlite");
    let store = RawStore::open(&db).unwrap();
    let auth = Auth::new(EMAIL, KEY);
    tracing::debug!("auth = {auth:?}");
    let client = FcaClient::new(&fast_config(&server), &auth).unwrap();
    let stop = AtomicBool::new(false);
    let stats = crawl(&client, &store, &["100030".into()], &HashSet::new(), &stop)
        .await
        .unwrap();
    assert_eq!(
        stats.requests, 6,
        "3 for Firm + Address, Permissions, Individuals p1"
    );
    drop(store);

    let mut bytes = std::fs::read(&db).unwrap();
    for ext in ["-wal", "-journal"] {
        if let Ok(b) = std::fs::read(format!("{}{ext}", db.display())) {
            bytes.extend(b);
        }
    }
    assert!(
        !bytes.windows(KEY.len()).any(|w| w == KEY.as_bytes()),
        "key found in raw.sqlite"
    );
    let logged = logs.text();
    assert!(
        logged.contains("for /services/V0.1/Firm/100030; retrying"),
        "expected retry warnings: {logged}"
    );
    assert!(!logged.contains(KEY), "key found in logs");
    assert!(!logged.contains("SECRET"), "key found in logs");
}

#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

/// One global TRACE subscriber for the whole test binary, writing every
/// test's logs to a shared buffer. (A per-test `set_default` is unreliable:
/// tracing caches call-site interest process-wide, so parallel tests with no
/// subscriber can switch the call sites off.)
fn test_logs() -> LogBuffer {
    static LOGS: std::sync::OnceLock<LogBuffer> = std::sync::OnceLock::new();
    LOGS.get_or_init(|| {
        let logs = LogBuffer::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(logs.clone())
            .with_ansi(false)
            .finish();
        tracing::subscriber::set_global_default(subscriber)
            .expect("no other global subscriber in tests");
        tracing::callsite::rebuild_interest_cache();
        logs
    })
    .clone()
}

impl LogBuffer {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

impl Write for LogBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuffer {
    type Writer = LogBuffer;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[test]
fn missing_credentials_give_clear_error() {
    let err = Auth::from_lookup(|_| None).unwrap_err();
    assert!(err.contains("FCA_AUTH_EMAIL and FCA_AUTH_KEY"), "{err}");
    let err =
        Auth::from_lookup(|n| (n == "FCA_AUTH_EMAIL").then(|| "a@b.c".to_string())).unwrap_err();
    assert!(
        err.contains("FCA_AUTH_KEY") && !err.contains("FCA_AUTH_EMAIL"),
        "{err}"
    );
    let ok = Auth::from_lookup(|n| Some(if n == "FCA_AUTH_KEY" { KEY } else { EMAIL }.to_string()))
        .unwrap();
    assert!(!format!("{ok:?}").contains(KEY));
}

#[test]
fn reads_frn_file() {
    let dir = tempdir::Dir::new();
    let p = dir.path.join("frns.txt");
    std::fs::write(
        &p,
        "123456\n\n# comment\n 654321 \n123456\nabc\n111 # note\n",
    )
    .unwrap();
    assert_eq!(read_frns(&p).unwrap(), vec!["123456", "654321", "111"]);
}

#[tokio::test]
async fn ctrl_c_interrupts_a_retry_wait() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "60"))
        .expect(1)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        flag.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    let start = Instant::now();
    let stats = crawl(&client, &store, &["100040".into()], &HashSet::new(), &stop)
        .await
        .unwrap();
    assert!(stats.interrupted);
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
    assert!(saved_rows(&store).is_empty());
    let finished: Option<String> = store
        .conn()
        .query_row("SELECT finished_at FROM collection_run", [], |r| r.get(0))
        .unwrap();
    assert!(finished.is_some(), "run recorded as finished");
}

#[tokio::test]
async fn connection_failures_give_up_after_5_retries() {
    // Port 9 (discard) has nothing listening: every connect is refused.
    let cfg = FcaConfig {
        base_url: "http://127.0.0.1:9/services/V0.1/".into(),
        retry_min_delay: Duration::from_millis(1),
        limits: RateLimits {
            per_second: 1000,
            window_max: 10_000,
            window: Duration::from_secs(10),
        },
        ..Default::default()
    };
    let client = FcaClient::new(&cfg, &Auth::new(EMAIL, KEY)).unwrap();
    let err = client.get("Firm/1").await.unwrap_err();
    assert!(matches!(err, crate::fca::FcaError::Http(_)), "{err}");
    assert_eq!(
        client.requests_made(),
        1 + crate::fca::MAX_SERVER_ERROR_RETRIES
    );
}

#[test]
fn retry_after_seconds_and_http_dates() {
    use crate::fca::{http_date_to_unix, parse_retry_after, unix_to_http_date};
    use std::time::SystemTime;

    // RFC 9110's example instant in all three formats.
    for s in [
        "Sun, 06 Nov 1994 08:49:37 GMT",
        "Sunday, 06-Nov-94 08:49:37 GMT",
        "Sun Nov  6 08:49:37 1994",
    ] {
        assert_eq!(http_date_to_unix(s), Some(784_111_777), "{s}");
    }
    assert_eq!(
        unix_to_http_date(784_111_777),
        "Sun, 06 Nov 1994 08:49:37 GMT"
    );
    assert_eq!(
        unix_to_http_date(1_709_164_800),
        "Thu, 29 Feb 2024 00:00:00 GMT"
    );
    assert_eq!(
        http_date_to_unix("Thu, 29 Feb 2024 00:00:00 GMT"),
        Some(1_709_164_800)
    );

    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(784_111_700);
    assert_eq!(
        parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", now),
        Some(Duration::from_secs(77))
    );
    // A date in the past: retry now.
    assert_eq!(
        parse_retry_after("Sat, 05 Nov 1994 08:49:37 GMT", now),
        Some(Duration::ZERO)
    );
    assert_eq!(
        parse_retry_after(" 120 ", now),
        Some(Duration::from_secs(120))
    );
    for bad in [
        "",
        "soon",
        "Sun, 06 Nov 1994 08:49:37 PST",
        "Sun, 32 Nov 1994 08:49:37 GMT",
    ] {
        assert_eq!(parse_retry_after(bad, now), None, "{bad:?}");
    }
}

#[tokio::test]
async fn retries_429_with_http_date_retry_after() {
    use std::time::SystemTime;
    let server = MockServer::start().await;
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let date = crate::fca::unix_to_http_date(now + 2);
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/100050"))
        .respond_with(Sequence::new(vec![
            ResponseTemplate::new(429).insert_header("Retry-After", date.as_str()),
            data_page(1),
        ]))
        .expect(2)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let mut c = Crawler {
        client: &client,
        store: &store,
        stop: &stop,
        stats: CrawlStats::default(),
    };
    let start = Instant::now();
    let got = c.fetch("Firm/100050").await.unwrap();
    let waited = start.elapsed();
    assert!(matches!(got, Fetched::Reply { status: 200, .. }));
    // The date is 2 s ahead at whole-second precision: wait 1-2 s, not the
    // 10 ms backoff this config would otherwise use.
    assert!(
        waited >= Duration::from_millis(950),
        "waited {waited:?} for {date}"
    );
    assert!(
        waited < Duration::from_secs(4),
        "waited {waited:?} for {date}"
    );
    assert_eq!(client.requests_made(), 2);
    assert_eq!(saved_rows(&store).len(), 1);
}
