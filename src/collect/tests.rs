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

fn crawler<'a>(client: &'a FcaClient, store: &'a RawStore, stop: &'a AtomicBool) -> Crawler<'a> {
    Crawler {
        client,
        store,
        stop,
        stats: CrawlStats::default(),
        seen_people: HashSet::new(),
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
    page_json(items, None)
}

/// A page of `items` records whose ResultInfo.Next is `next` (an absolute
/// URL on the real register, as the API gives it).
fn page_json(items: usize, next: Option<&str>) -> ResponseTemplate {
    let data: Vec<_> = (0..items).map(|i| serde_json::json!({ "n": i })).collect();
    let mut info =
        serde_json::json!({ "page": "1", "per_page": "20", "total_count": items.to_string() });
    if let Some(n) = next {
        info["Next"] = n.into();
    }
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "Status": "FSR-API-04-01-00",
        "ResultInfo": info,
        "Message": "Ok",
        "Data": data,
    }))
}

/// A list page with Next pointing at `pgnp=page + 1` of `list`.
fn page_with_next(items: usize, list: &str, page: u32) -> ResponseTemplate {
    page_json(
        items,
        Some(&format!(
            "https://register.fca.org.uk/services/V0.1/{list}?pgnp={}",
            page + 1
        )),
    )
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/fca/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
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

/// Mocks for one firm: fixed endpoints 200, Individuals and AR two pages
/// each (page 1's Next points at page 2, which has none).
async fn mock_firm(server: &MockServer, frn: &str) {
    for p in ["", "/Address", "/Permissions", "/Names"] {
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
            .respond_with(page_with_next(2, &format!("Firm/{frn}/{p}"), 1))
            .mount(server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!("/services/V0.1/Firm/{frn}/{p}")))
            .and(query_param("pgnp", "2"))
            .respond_with(data_page(1))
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
    let mut c = crawler(&client, &store, &stop);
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
    let mut c = crawler(&client, &store, &stop);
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
    let mut c = crawler(&client, &store, &stop);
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
        let mut c = crawler(&client, &store, &stop);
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
        let mut c = crawler(&client, &store, &stop);
        c.fetch("Firm/1").await.unwrap();
    }
    // One request per run: not retried within a run, not final across runs.
    assert_eq!(client.requests_made(), 2);
}

#[tokio::test]
async fn paging_follows_next_and_stops_without_an_extra_request() {
    let server = MockServer::start().await;
    for page in 1..=2 {
        Mock::given(method("GET"))
            .and(path("/services/V0.1/Firm/100003/Individuals"))
            .and(query_param("pgnp", page.to_string()))
            .respond_with(page_with_next(20, "Firm/100003/Individuals", page))
            .expect(1)
            .mount(&server)
            .await;
    }
    // The last page: no Next.
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/100003/Individuals"))
        .and(query_param("pgnp", "3"))
        .respond_with(data_page(5))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(query_param("pgnp", "4"))
        .respond_with(data_page(0))
        .expect(0)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let mut c = crawler(&client, &store, &stop);
    let Paged::Pages(pages) = c.fetch_paged("Firm/100003/Individuals").await.unwrap() else {
        panic!("stopped")
    };
    assert_eq!(pages.len(), 3);
    assert_eq!(client.requests_made(), 3, "no request past the last page");
    let rows = saved_rows(&store);
    assert_eq!(rows.len(), 3);
    // Next named the real register; the requests went to the base in use.
    assert!(rows.iter().all(|(u, _)| u.starts_with(&server.uri())));
}

#[tokio::test]
async fn an_ar_page_with_both_lists_null_is_the_last_page() {
    let server = MockServer::start().await;
    // firm-ar-08.json, with a Next added: still the end of the list.
    let body = fixture("firm-ar-08.json").replace(
        r#""page": "1","#,
        r#""page": "1", "Next": "https://register.fca.org.uk/services/V0.1/Firm/100004/AR?pgnp=2","#,
    );
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/100004/AR"))
        .and(query_param("pgnp", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_string(body))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(query_param("pgnp", "2"))
        .respond_with(data_page(1))
        .expect(0)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let mut c = crawler(&client, &store, &stop);
    assert!(c.network("100004").await.unwrap().is_some());
    assert_eq!(client.requests_made(), 1);
    assert_eq!(c.stats.networks, 1);
}

#[tokio::test]
async fn paging_stops_at_error_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("pgnp", "1"))
        .respond_with(page_with_next(5, "Firm/1/AR", 1))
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
    let mut c = crawler(&client, &store, &stop);
    c.fetch_paged("Firm/1/AR").await.unwrap();
    assert_eq!(client.requests_made(), 2);
}

#[tokio::test]
async fn a_next_that_goes_back_ends_the_list() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("pgnp", "1"))
        .respond_with(page_with_next(5, "Firm/1/AR", 1))
        .mount(&server)
        .await;
    // Page 2 points back at page 1.
    Mock::given(method("GET"))
        .and(query_param("pgnp", "2"))
        .respond_with(page_with_next(5, "Firm/1/AR", 0))
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let mut c = crawler(&client, &store, &stop);
    c.fetch_paged("Firm/1/AR").await.unwrap();
    assert_eq!(client.requests_made(), 2);
}

/// Firm 1 lists people A and B; firm 2 lists B and C. Network 9 has a
/// one-page AR list. Everything else is a one-record page.
async fn mock_crawl_order(server: &MockServer) {
    let people = |irns: &[&str]| {
        let data: Vec<_> = irns
            .iter()
            .map(
                |i| serde_json::json!({ "IRN": i, "Name": "X", "Status": "Approved by regulator" }),
            )
            .collect();
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "Status": "FSR-API-02-01-00", "ResultInfo": { "page": "1" }, "Message": "Ok", "Data": data }))
    };
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/1/Individuals"))
        .respond_with(people(&["EXMA", "EXMB"]))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/2/Individuals"))
        .respond_with(people(&["EXMB", "EXMC"]))
        .mount(server)
        .await;
    let ar = fixture("firm-ar-07.json").replace(
        r#""Next": "https://register.fca.org.uk/services/V0.1/Firm/454811/AR?pgnp=2","#,
        "",
    );
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/9/AR"))
        .respond_with(ResponseTemplate::new(200).set_body_string(ar))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .respond_with(data_page(1))
        .mount(server)
        .await;
}

fn request_paths(requests: &[Request]) -> Vec<String> {
    requests
        .iter()
        .map(|r| {
            let p = r
                .url
                .path()
                .trim_start_matches("/services/V0.1/")
                .to_string();
            match r.url.query() {
                Some(q) => format!("{p}?{q}"),
                None => p,
            }
        })
        .collect()
}

#[tokio::test]
async fn crawl_order_networks_then_firms_then_people() {
    let server = MockServer::start().await;
    mock_crawl_order(&server).await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let frns = vec!["1".to_string(), "2".to_string()];
    let networks: HashSet<String> = ["9".to_string()].into();
    let stats = crawl(
        &client,
        &store,
        &frns,
        &networks,
        CrawlOptions::default(),
        &stop,
    )
    .await
    .unwrap();
    let got = request_paths(&server.received_requests().await.unwrap());
    assert_eq!(
        got,
        vec![
            "Firm/9/AR?pgnp=1",
            "Firm/1",
            "Firm/1/Address",
            "Firm/1/Permissions",
            "Firm/1/Names",
            "Firm/1/Individuals?pgnp=1",
            "Individuals/EXMA",
            "Individuals/EXMB",
            "Firm/2",
            "Firm/2/Address",
            "Firm/2/Permissions",
            "Firm/2/Names",
            "Firm/2/Individuals?pgnp=1",
            // EXMB was fetched for firm 1.
            "Individuals/EXMC",
        ]
    );
    assert_eq!(stats.networks, 1);
    assert_eq!(stats.firms, 2);
    assert_eq!(stats.people, 3);
    assert_eq!(stats.requests, 14);
}

#[tokio::test]
async fn extras_and_limit() {
    let server = MockServer::start().await;
    mock_crawl_order(&server).await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let frns = vec!["1".to_string(), "2".to_string()];
    let opts = CrawlOptions {
        extras: true,
        limit: Some(1),
        ..Default::default()
    };
    let networks: HashSet<String> = ["9".to_string()].into();
    crawl(&client, &store, &frns, &networks, opts, &stop)
        .await
        .unwrap();
    let got = request_paths(&server.received_requests().await.unwrap());
    assert_eq!(
        got,
        vec![
            "Firm/9/AR?pgnp=1",
            "Firm/1",
            "Firm/1/Address",
            "Firm/1/Permissions",
            "Firm/1/Names",
            "Firm/1/Regulators/",
            "Firm/1/Requirements",
            "Firm/1/Passports/",
            "Firm/1/Waivers",
            "Firm/1/Exclusions",
            "Firm/1/DisciplinaryHistory",
            "Firm/1/Individuals?pgnp=1",
            "Individuals/EXMA",
            "Individuals/EXMB",
        ]
    );
}

#[tokio::test]
async fn an_unknown_frn_gets_no_further_requests() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/services/V0.1/Firm/000000"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "Status": "FSR-API-02-01-11", "ResultInfo": null, "Message": "No data found", "Data": null })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(data_page(1))
        .expect(0)
        .mount(&server)
        .await;
    let (_dir, store) = temp_store();
    let client = client(&fast_config(&server));
    let stop = AtomicBool::new(false);
    let frns = vec!["000000".to_string()];
    let none = HashSet::new();
    let stats = crawl(
        &client,
        &store,
        &frns,
        &none,
        CrawlOptions::default(),
        &stop,
    )
    .await
    .unwrap();
    assert_eq!(stats.requests, 1);
    assert_eq!(stats.unknown_firms, 1);
    // The plan agrees: nothing more to ask.
    let base = crate::fca::base_url(&fast_config(&server).base_url).unwrap();
    let p = plan(&base, &store, &frns, &none, CrawlOptions::default(), 4).unwrap();
    assert_eq!(p.requests, 0);
}

fn url(s: &str) -> Url {
    crate::fca::base_url(s).unwrap()
}

/// FCA_BASE_URL and FCA_MOCK_RATE as the environment would give them.
fn env_of(base: &'static str, rate: &'static str) -> impl Fn(&str) -> Option<String> {
    move |name: &str| match name {
        "FCA_BASE_URL" => Some(base.to_string()),
        "FCA_MOCK_RATE" => Some(rate.to_string()),
        _ => None,
    }
}

#[test]
fn rate_rule_127_0_0_1_and_localhost_get_the_mock_rate() {
    use crate::fca::{FcaConfig, is_local, rate_limits_for};
    for base in [
        "http://127.0.0.1:4010/services/V0.1/",
        "http://localhost:4010/services/V0.1/",
        "http://LOCALHOST:4010/",
    ] {
        let u = url(base);
        assert!(is_local(&u), "{base}");
        // FCA_MOCK_RATE, default 200; the 10 s window scales with it.
        assert_eq!(rate_limits_for(&u, None).unwrap().per_second, 200, "{base}");
        let l = rate_limits_for(&u, Some("50")).unwrap();
        assert_eq!((l.per_second, l.window_max), (50, 500), "{base}");
        assert!(rate_limits_for(&u, Some("0")).is_err(), "{base}");
        assert!(rate_limits_for(&u, Some("fast")).is_err(), "{base}");
    }
    let c =
        FcaConfig::from_lookup(None, env_of("http://127.0.0.1:4010/services/V0.1", "300")).unwrap();
    assert_eq!(c.base_url, "http://127.0.0.1:4010/services/V0.1/");
    assert_eq!(c.limits.per_second, 300);
}

#[test]
fn rate_rule_the_register_never_above_4_a_second() {
    use crate::fca::{FcaConfig, rate_limits_for};
    let real = url("https://register.fca.org.uk/services/V0.1/");
    for rate in [None, Some("200"), Some("5"), Some("1"), Some("nonsense")] {
        let l = rate_limits_for(&real, rate).unwrap();
        assert_eq!(
            (l.per_second, l.window_max),
            (4, 50),
            "FCA_MOCK_RATE={rate:?}"
        );
    }
    let c = FcaConfig::from_lookup(
        None,
        env_of("https://register.fca.org.uk/services/V0.1/", "300"),
    )
    .unwrap();
    assert_eq!(c.limits.per_second, 4);
    // No FCA_BASE_URL: the real register, 4/s.
    let c = FcaConfig::from_lookup(None, |n| (n == "FCA_MOCK_RATE").then(|| "300".into())).unwrap();
    assert_eq!(c.base_url, crate::fca::FCA_BASE_URL);
    assert_eq!(c.limits.per_second, 4);
    // --base-url wins over a mock FCA_BASE_URL.
    let c = FcaConfig::from_lookup(
        Some("https://register.fca.org.uk/services/V0.1/".into()),
        env_of("http://127.0.0.1:4010/services/V0.1/", "300"),
    )
    .unwrap();
    assert_eq!(c.limits.per_second, 4);
}

#[test]
fn rate_rule_any_other_host_never_above_4_a_second() {
    use crate::fca::{FcaConfig, is_local, rate_limits_for};
    for other in [
        "http://localhost.example.com/services/V0.1/",
        "http://127.0.0.1.nip.io/services/V0.1/",
        "http://127.0.0.2:4010/services/V0.1/",
        "http://[::1]:4010/services/V0.1/",
        "http://10.0.0.5/services/V0.1/",
        "https://staging.example.org/services/V0.1/",
    ] {
        let u = url(other);
        assert!(!is_local(&u), "{other}");
        assert_eq!(
            rate_limits_for(&u, Some("200")).unwrap().per_second,
            4,
            "{other}"
        );
        assert_eq!(rate_limits_for(&u, None).unwrap().per_second, 4, "{other}");
    }
    let c = FcaConfig::from_lookup(None, env_of("http://10.0.0.5/services/V0.1/", "300")).unwrap();
    assert_eq!(c.limits.per_second, 4);
}

#[test]
fn rate_rule_client_refuses_more_than_4_a_second_for_other_hosts() {
    use crate::fca::{FcaConfig, RateLimits, check_limits};
    let fast = RateLimits {
        per_second: 200,
        window_max: 2000,
        window: Duration::from_secs(10),
    };
    let burst = RateLimits {
        per_second: 4,
        window_max: 500,
        window: Duration::from_secs(10),
    };
    let real = url("https://register.fca.org.uk/services/V0.1/");
    let other = url("http://10.0.0.5/services/V0.1/");
    let mock = url("http://127.0.0.1:4010/services/V0.1/");
    for u in [&real, &other] {
        assert!(check_limits(u, &fast).is_err());
        assert!(check_limits(u, &burst).is_err());
        assert!(check_limits(u, &RateLimits::default()).is_ok());
    }
    assert!(check_limits(&mock, &fast).is_ok());
    // Even a hand-built config can't make the client go faster.
    let cfg = FcaConfig {
        limits: fast,
        ..Default::default()
    };
    let err = FcaClient::new(&cfg, &Auth::new(EMAIL, KEY)).err().unwrap();
    assert!(
        err.to_string().contains("at most 4 requests a second"),
        "{err}"
    );
}

#[test]
fn the_mock_never_gets_the_real_key() {
    let real_env = |n: &str| Some(if n == "FCA_AUTH_KEY" { KEY } else { EMAIL }.to_string());
    let mock = crate::fca::base_url("http://127.0.0.1:4010/services/V0.1/").unwrap();
    let auth = Auth::for_base(&mock, real_env).unwrap();
    assert_ne!(auth.email, EMAIL);
    assert!(!format!("{auth:?}").contains(KEY));
    let real = crate::fca::base_url(crate::fca::FCA_BASE_URL).unwrap();
    assert_eq!(Auth::for_base(&real, real_env).unwrap().email, EMAIL);
    assert!(Auth::for_base(&real, |_| None).is_err());
}

#[test]
fn a_store_from_another_source_is_refused() {
    let (_dir, store) = temp_store();
    store
        .save(
            "https://register.fca.org.uk/services/V0.1/Firm/1",
            200,
            "{}",
        )
        .unwrap();
    assert_eq!(
        store
            .foreign_url("https://register.fca.org.uk/services/V0.1/")
            .unwrap(),
        None
    );
    assert!(
        store
            .foreign_url("http://127.0.0.1:4010/services/V0.1/")
            .unwrap()
            .is_some()
    );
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
    let s1 = crawl(
        &first,
        &store,
        &frns,
        &networks,
        CrawlOptions::default(),
        &stop,
    )
    .await
    .unwrap();
    // 100010: 4 fixed + 2 Individuals pages; 100011: same + 2 AR pages.
    assert_eq!(s1.requests, 14);
    assert_eq!(s1.saved, 14);
    assert!(!s1.interrupted);

    let base = crate::fca::base_url(&fast_config(&server).base_url).unwrap();
    assert_eq!(
        plan(&base, &store, &frns, &networks, CrawlOptions::default(), 4)
            .unwrap()
            .requests,
        0
    );

    let second = client(&fast_config(&server));
    let s2 = crawl(
        &second,
        &store,
        &frns,
        &networks,
        CrawlOptions::default(),
        &stop,
    )
    .await
    .unwrap();
    assert_eq!(s2.requests, 0);
    assert_eq!(s2.skipped, 14);

    let runs: Vec<(i64, i64)> = store
        .conn()
        .prepare("SELECT requests_made, errors FROM collection_run ORDER BY run_id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(runs, vec![(14, 0), (0, 0)]);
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
    let s1 = crawl(&c1, &store, &frns, &none, CrawlOptions::default(), &stopped)
        .await
        .unwrap();
    assert!(s1.interrupted);
    assert_eq!(s1.requests, 0);

    // Save part of the firm, as if Ctrl+C came mid-way.
    let c2 = client(&fast_config(&server));
    let reply = c2.get("Firm/100020").await.unwrap();
    store.save(&reply.url, reply.status, &reply.body).unwrap();

    let go = AtomicBool::new(false);
    let c3 = client(&fast_config(&server));
    let s3 = crawl(&c3, &store, &frns, &none, CrawlOptions::default(), &go)
        .await
        .unwrap();
    assert_eq!(s3.skipped, 1);
    assert_eq!(
        s3.requests, 5,
        "Address, Permissions, Names, Individuals p1 + p2"
    );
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
    let p = plan(&base, &store, &frns, &networks, CrawlOptions::default(), 4).unwrap();
    // AR list of 2; each firm 4 fixed + Individuals p1.
    assert_eq!(p.requests, 11);
    assert_eq!(p.unsampled_firms, 2);
    let text = p.to_string();
    assert!(text.contains("at 4/s on the real register"), "{text}");
    let extras = plan(
        &base,
        &store,
        &frns,
        &networks,
        CrawlOptions {
            extras: true,
            limit: Some(1),
            ..Default::default()
        },
        4,
    )
    .unwrap();
    assert_eq!(extras.requests, 1 + 4 + 6 + 1, "AR, firm 1 with extras");

    // Saved: Firm/1, Individuals pages 1 and 2 of firm 1 (linked by Next;
    // page 2 points at page 3), with people EXM1 and EXM2.
    let page = |next: u32, irn: &str| {
        serde_json::json!({ "Data": [{ "IRN": irn }], "ResultInfo": {
            "Next": format!("https://register.fca.org.uk/services/V0.1/Firm/1/Individuals?pgnp={next}") } })
        .to_string()
    };
    let save = |path: &str, status: u16, body: &str| {
        store
            .save(base.join(path).unwrap().as_str(), status, body)
            .unwrap()
    };
    save("Firm/1", 200, r#"{"Data":[{"a":1}]}"#);
    save("Firm/1/Individuals?pgnp=1", 200, &page(2, "EXM1"));
    save("Firm/1/Individuals?pgnp=2", 200, &page(3, "EXM2"));
    // A 401 row isn't final.
    save("Firm/1/Address", 401, "");
    let p = plan(&base, &store, &frns, &networks, CrawlOptions::default(), 4).unwrap();
    assert_eq!(
        p.requests, 10,
        "AR; firm 1: Address, Permissions, Names, Individuals p3; firm 2: 5"
    );

    // Page 3 is the last: firm 1 is now a sample, and its people count.
    save(
        "Firm/1/Individuals?pgnp=3",
        200,
        r#"{"Data":[{"IRN":"EXM3"}]}"#,
    );
    save("Individuals/EXM1", 200, "{}");
    let p = plan(&base, &store, &frns, &networks, CrawlOptions::default(), 4).unwrap();
    assert_eq!(
        p.requests, 11,
        "AR; firm 1: Address, Permissions, Names, EXM2, EXM3; firm 2: 5"
    );
    assert_eq!(p.sampled_firms, 1);
    assert_eq!(p.unsampled_firms, 1);
    // Firm 1 had 2 more pages and 3 people.
    assert_eq!(p.per_firm_extra, 5.0);
    assert_eq!(p.estimated_requests(), 16);
    // By endpoint, in crawl order: (endpoint, still to make, whole crawl).
    assert_eq!(
        p.by_endpoint,
        vec![
            (EP_AR, 1, 1),
            ("Firm/{FRN}", 1, 2),
            ("Firm/{FRN}/Address", 2, 2),
            ("Firm/{FRN}/Permissions", 2, 2),
            ("Firm/{FRN}/Names", 2, 2),
            (EP_LIST, 1, 4),
            (EP_PERSON, 2, 3),
        ]
    );
    let text = p.to_string();
    assert!(text.contains("Individuals/{IRN}"), "{text}");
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
    let stats = crawl(
        &client,
        &store,
        &["100030".into()],
        &HashSet::new(),
        CrawlOptions::default(),
        &stop,
    )
    .await
    .unwrap();
    assert_eq!(
        stats.requests, 7,
        "3 for Firm + Address, Permissions, Names, Individuals p1"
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
    let stats = crawl(
        &client,
        &store,
        &["100040".into()],
        &HashSet::new(),
        CrawlOptions::default(),
        &stop,
    )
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
    let mut c = crawler(&client, &store, &stop);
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
