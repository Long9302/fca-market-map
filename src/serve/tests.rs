//! Serve tests: a small database built from the invented fixture, served on
//! a random 127.0.0.1 port and queried over HTTP.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::Value;

use super::*;
use crate::build::{load, seed::SeedFirm};

const SAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/seed_sample.json"
);

/// Stand-in for geocoding (the fixture has no postcode cache): place five
/// firms, two of them in the same district.
const PLACED: [(&str, f64, f64, &str, &str, &str); 5] = [
    ("900001", 51.5, -0.12, "London", "Westminster", "E09000033"),
    (
        "900002",
        52.48,
        -1.9,
        "West Midlands",
        "Birmingham",
        "E08000025",
    ),
    (
        "900003",
        53.48,
        -2.24,
        "North West",
        "Manchester",
        "E08000003",
    ),
    ("900006", 51.52, -0.1, "London", "Westminster", "E09000033"),
    (
        "900008",
        53.4,
        -2.98,
        "North West",
        "Liverpool",
        "E08000012",
    ),
];

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "fca-serve-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Build the fixture database at `path`, leaving out `skip` FRNs.
fn build_db(path: &Path, skip: &[&str]) {
    let firms: Vec<SeedFirm> = serde_json::from_str(&fs::read_to_string(SAMPLE).unwrap()).unwrap();
    let firms = firms
        .into_iter()
        .filter(|f| !skip.contains(&f.regulatory_number.as_deref().unwrap_or_default()))
        .collect();
    let mut conn = Connection::open(path).unwrap();
    load(&mut conn, firms).unwrap();
    for (frn, lat, lon, region, district, code) in PLACED {
        conn.execute(
            "UPDATE firm SET latitude = ?2, longitude = ?3, region = ?4, district = ?5,
                             district_code = ?6, has_location = 1, location_source = 'test'
             WHERE frn = ?1",
            rusqlite::params![frn, lat, lon, region, district, code],
        )
        .unwrap();
    }
    crate::search::build_index(&conn).unwrap();
}

struct Server {
    base: String,
    http: reqwest::Client,
    _dir: TempDir,
    db: PathBuf,
}

impl Server {
    async fn start() -> Self {
        Self::start_with(None).await
    }

    async fn start_with(static_dir: Option<&Path>) -> Self {
        let dir = TempDir::new("db");
        let db = dir.0.join("market.sqlite");
        build_db(&db, &[]);
        Self::serve(dir, db, static_dir, false).await
    }

    /// Serve a demo database built from tests/fixtures/demo.
    async fn start_demo() -> Self {
        let dir = TempDir::new("demo");
        let db = dir.0.join("demo.sqlite");
        crate::build::demo::run(
            Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/demo")),
            &db,
        )
        .unwrap();
        Self::serve(dir, db, None, false).await
    }

    async fn serve(
        dir: TempDir,
        db: PathBuf,
        static_dir: Option<&Path>,
        movement_enabled: bool,
    ) -> Self {
        let listener = tokio::net::TcpListener::bind(std::net::SocketAddr::from((HOST, 0)))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let app = router(db.clone(), static_dir, movement_enabled);
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            base: format!("http://{addr}"),
            http: reqwest::Client::new(),
            _dir: dir,
            db,
        }
    }

    async fn get(&self, path: &str) -> reqwest::Response {
        self.http
            .get(format!("{}{path}", self.base))
            .send()
            .await
            .unwrap()
    }

    async fn json(&self, path: &str) -> Value {
        let resp = self.get(path).await;
        assert_eq!(resp.status(), 200, "{path}");
        resp.json().await.unwrap()
    }

    async fn csv(&self, path: &str) -> Vec<Vec<String>> {
        let resp = self.get(path).await;
        assert_eq!(resp.status(), 200, "{path}");
        assert_eq!(resp.headers()["content-type"], "text/csv; charset=utf-8");
        let text = resp.text().await.unwrap();
        csv::Reader::from_reader(text.as_bytes())
            .records()
            .map(|r| r.unwrap().iter().map(String::from).collect())
            .collect()
    }
}

fn frns(v: &Value, list: &str, key: &str) -> Vec<String> {
    v[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x[key].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn binds_localhost_only() {
    assert_eq!(
        std::net::Ipv4Addr::from(HOST),
        std::net::Ipv4Addr::LOCALHOST
    );
}

#[tokio::test]
async fn health() {
    let s = Server::start().await;
    assert_eq!(s.get("/api/health").await.text().await.unwrap(), "ok");
}

#[tokio::test]
async fn search_returns_hits_with_labels() {
    let s = Server::start().await;
    let v = s.json("/api/search?q=bramble").await;
    assert_eq!(v["total"], 1);
    let hit = &v["results"][0];
    assert_eq!(hit["frn"], "900003");
    assert_eq!(hit["name"], "Bramble Advice Ltd");
    assert_eq!(hit["town"], "Stubton");
    assert_eq!(hit["postcode"], "ZZ3 3CC");
    assert_eq!(hit["type"], "Appointed Representative");
    assert_eq!(hit["status"], "Appointed Representative");
    assert_eq!(hit["active_state"], "active");
    assert_eq!(hit["match"], "word");

    // FRN search; stubs show the unknown label and state.
    let v = s.json("/api/search?q=999999").await;
    let hit = &v["results"][0];
    assert_eq!(hit["match"], "frn");
    assert_eq!(hit["status"], "Unknown (not in seed)");
    assert_eq!(hit["is_active"], Value::Null);
    assert_eq!(hit["active_state"], "unknown");
}

#[tokio::test]
async fn search_applies_filters() {
    let s = Server::start().await;
    // "ltd" matches many; the network filter keeps Testnet's members only.
    let v = s.json("/api/search?q=ltd&network=900002").await;
    assert_eq!(frns(&v, "results", "frn"), vec!["900003"]);
    // Closed, cancelling and status-less firms aren't loaded: not even an
    // old link's active_only=false (now ignored) finds them.
    for q in [
        "dormant",
        "cancelling",
        "statusless",
        "900005",
        "900013",
        "900014",
    ] {
        assert_eq!(
            s.json(&format!("/api/search?q={q}")).await["total"],
            0,
            "{q}"
        );
        let old = s.json(&format!("/api/search?q={q}")).await;
        assert_eq!(old["total"], 0, "{q}");
        assert_eq!(s.get(&format!("/api/firms/{q}")).await.status(), 404, "{q}");
    }
}

#[tokio::test]
async fn search_pages_default_to_50_and_browse_without_query() {
    let s = Server::start().await;
    let v = s.json("/api/search").await;
    assert_eq!(v["total"], 14);
    assert_eq!(v["page"], 1);
    assert_eq!(v["page_size"], 50);
    assert_eq!(v["page_count"], 1);
    assert_eq!(v["results"].as_array().unwrap().len(), 14);
    assert_eq!(v["results"][0]["match"], Value::Null);
    assert_eq!((api::PAGE_SIZE, api::MAX_PAGE_SIZE), (50, 200));
}

/// Walking every page gives each firm exactly once, in the same order as
/// one big page: no overlaps, no gaps, for browsing and for ranked search.
#[tokio::test]
async fn pages_join_up_without_duplicates_or_gaps() {
    let s = Server::start().await;
    let cases = [
        "",
        "q=ltd",
        "q=advice",
        "region=London&region=North+West",
        "q=zzzz-no-match",
        "sort=name",
        "sort=-town",
        "sort=network",
        "q=ltd&sort=-network",
        "q=advice&sort=town",
        "sort=relevance",
        "q=ltd&sort=relevance",
        "sort=advisers_desc",
        "q=advice&sort=advisers_asc",
    ];
    for case in cases {
        let sep = if case.is_empty() { "" } else { "&" };
        let all = s
            .json(&format!("/api/search?{case}{sep}page_size=200"))
            .await;
        let expected = frns(&all, "results", "frn");
        let total = all["total"].as_u64().unwrap() as usize;
        assert_eq!(expected.len(), total, "one page holds all: {case:?}");
        for size in 1..=5 {
            let mut walked: Vec<String> = Vec::new();
            let first = s
                .json(&format!("/api/search?{case}{sep}page_size={size}"))
                .await;
            let pages = first["page_count"].as_u64().unwrap() as usize;
            assert_eq!(
                pages,
                total.div_ceil(size),
                "page_count: {case:?} size {size}"
            );
            for page in 1..=pages {
                let v = s
                    .json(&format!(
                        "/api/search?{case}{sep}page={page}&page_size={size}"
                    ))
                    .await;
                assert_eq!(v["total"], total as u64);
                assert_eq!(v["page"], page as u64);
                let got = frns(&v, "results", "frn");
                let want = if page < pages {
                    size
                } else {
                    total - size * (pages - 1)
                };
                assert_eq!(got.len(), want, "page {page} size {size}: {case:?}");
                walked.extend(got);
            }
            let unique: HashSet<&String> = walked.iter().collect();
            assert_eq!(
                unique.len(),
                walked.len(),
                "duplicates: {case:?} size {size}"
            );
            assert_eq!(walked, expected, "gaps or order: {case:?} size {size}");
            // Past the end: empty, same total.
            let v = s
                .json(&format!(
                    "/api/search?{case}{sep}page={}&page_size={size}",
                    pages + 1
                ))
                .await;
            assert_eq!(frns(&v, "results", "frn").len(), 0);
            assert_eq!(v["total"], total as u64);
        }
    }
}

#[tokio::test]
async fn bad_paging_is_400() {
    let s = Server::start().await;
    for bad in [
        "page=0",
        "page=-1",
        "page=x",
        "page_size=0",
        "page_size=201",
        "page_size=1.5",
        "sort=postcode",
        "sort=--name",
        "sort=",
        "sort=advisers",
        "sort=-advisers_desc",
        "sort=-relevance",
    ] {
        let resp = s.get(&format!("/api/search?{bad}")).await;
        assert_eq!(resp.status(), 400, "{bad}");
    }
    assert_eq!(s.get("/api/search?page_size=200").await.status(), 200);
    // Paging and sorting belong to search only.
    assert_eq!(s.get("/api/filters?page=2").await.status(), 400);
    assert_eq!(s.get("/api/map?sort=name").await.status(), 400);
}

/// Each result carries the list's optional columns, matching the firm page.
#[tokio::test]
async fn search_results_carry_list_columns() {
    let s = Server::start().await;
    let v = s.json("/api/search?q=bramble").await;
    let hit = &v["results"][0];
    assert_eq!(hit["network_frn"], "900002");
    assert_eq!(hit["network_link_source"], "seed_frn");
    assert_eq!(hit["network_name"], "Testnet Partners Ltd");
    // A link inferred from the seed's network name says so.
    let v = s.json("/api/search?q=900006").await;
    assert_eq!(v["results"][0]["network_frn"], "900002");
    assert_eq!(v["results"][0]["network_link_source"], "seed_name_inferred");
    assert_eq!(hit["region"], "North West");
    assert_eq!(hit["district"], "Manchester");

    let all = s.json("/api/search?page_size=200").await;
    for r in all["results"].as_array().unwrap() {
        let frn = r["frn"].as_str().unwrap();
        let f = s.json(&format!("/api/firms/{frn}")).await;
        let net = &f["network"];
        let linked = net.is_object() && !net["frn"].is_null();
        assert_eq!(
            r["network_frn"],
            if linked {
                net["frn"].clone()
            } else {
                Value::Null
            },
            "{frn}"
        );
        assert_eq!(
            r["network_name"],
            if linked {
                net["name"].clone()
            } else {
                Value::Null
            },
            "{frn}"
        );
        assert_eq!(
            r["network_link_source"],
            if linked {
                net["link_source"].clone()
            } else {
                Value::Null
            },
            "{frn}"
        );
        assert_eq!(r["region"], f["region"], "{frn}");
        assert_eq!(r["district"], f["district"], "{frn}");
        assert_eq!(r["postcode"], f["postcode"], "{frn}");
        assert_eq!(r["type"], f["type"], "{frn}");
        let contact = &f["contacts"][0];
        assert_eq!(
            r["phone"],
            if contact.is_null() {
                Value::Null
            } else {
                contact["phone"].clone()
            },
            "{frn}"
        );
        // A search for the FRN returns the same row (the ranked path reads
        // rows the same way as the filter-only path).
        let hit = &s.json(&format!("/api/search?q={frn}")).await["results"][0];
        let mut same = hit.clone();
        same["match"] = Value::Null;
        assert_eq!(&same, r, "{frn}");
    }
}

/// Every hit carries exactly the fields the results list's columns use, the
/// Columns menu's included (web/src/components/columns.ts names each one's
/// field), and nothing the table no longer shows.
#[tokio::test]
async fn search_hits_carry_every_column_field() {
    let s = Server::start().await;
    for url in ["/api/search", "/api/search?q=testnet"] {
        let v = s.json(url).await;
        let hit = v["results"][0].as_object().unwrap();
        let mut keys: Vec<&str> = hit.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "active_state",
                "advice_focus",
                "advice_label",
                "advisers",
                "district",
                "frn",
                "is_active",
                "match",
                "name",
                "network_frn",
                "network_link_source",
                "network_name",
                "phone",
                "postcode",
                "region",
                "size",
                "status",
                "town",
                "type",
            ],
            "{url}"
        );
    }
}

/// `sort` orders by name, town or network (missing values last, then name
/// and FRN), with or without a search query.
#[tokio::test]
async fn search_sorts_by_name_town_and_network() {
    let s = Server::start().await;
    let key = |v: &Value| -> Option<String> {
        v.as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_lowercase)
    };
    for (param, field) in [
        ("name", "name"),
        ("town", "town"),
        ("network", "network_name"),
    ] {
        for base in ["", "q=ltd"] {
            for desc in [false, true] {
                let sort = if desc {
                    format!("-{param}")
                } else {
                    param.to_string()
                };
                let v = s
                    .json(&format!("/api/search?{base}&sort={sort}&page_size=200"))
                    .await;
                let values: Vec<Option<String>> = v["results"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| key(&r[field]))
                    .collect();
                assert!(!values.is_empty(), "{base} {sort}");
                let present: Vec<&String> = values.iter().flatten().collect();
                // Missing values come last.
                assert!(
                    values.iter().skip(present.len()).all(Option::is_none),
                    "missing last: {base} {sort}: {values:?}"
                );
                let mut sorted = present.clone();
                sorted.sort();
                if desc {
                    sorted.reverse();
                }
                assert_eq!(present, sorted, "{base} {sort}");
                // Same set of firms as unsorted.
                let unsorted = s.json(&format!("/api/search?{base}&page_size=200")).await;
                let mut a = frns(&v, "results", "frn");
                let mut b = frns(&unsorted, "results", "frn");
                a.sort();
                b.sort();
                assert_eq!(a, b, "{base} {sort}");
            }
        }
    }
}

#[tokio::test]
async fn bad_filters_are_400() {
    let s = Server::start().await;
    for q in ["netwrok=1", "network=abc", "has_location=2"] {
        let resp = s.get(&format!("/api/map?{q}")).await;
        assert_eq!(resp.status(), 400, "{q}");
        let body: Value = resp.json().await.unwrap();
        assert!(body["error"].is_string());
    }
}

#[tokio::test]
async fn firm_detail_snapshots() {
    let s = Server::start().await;
    // AR linked by seed FRN, with services and contacts.
    insta::assert_json_snapshot!(
        "firm_900003_ar_seed_link",
        s.json("/api/firms/900003").await
    );
    // Link inferred from the network name.
    insta::assert_json_snapshot!(
        "firm_900006_inferred_link",
        s.json("/api/firms/900006").await
    );
    // Self-reference: network unknown.
    insta::assert_json_snapshot!(
        "firm_900010_self_reference",
        s.json("/api/firms/900010").await
    );
    // Network with members and seed estimates.
    insta::assert_json_snapshot!("firm_900002_network", s.json("/api/firms/900002").await);
    // Stub network: status unknown, no seed estimates.
    insta::assert_json_snapshot!("firm_999999_stub", s.json("/api/firms/999999").await);
}

#[tokio::test]
async fn firm_labels() {
    let s = Server::start().await;
    let v = s.json("/api/firms/900006").await;
    assert_eq!(v["network"]["label"], "inferred from name, unconfirmed");
    assert_eq!(v["network"]["confirmed"], false);
    let v = s.json("/api/firms/900010").await;
    assert_eq!(v["network"]["label"], "Network unknown (data issue)");
    assert_eq!(v["network"]["frn"], Value::Null);
    let v = s.json("/api/firms/900002").await;
    assert_eq!(v["members"]["count"], 2);
    assert_eq!(v["client_facing_count"], Value::Null);
    assert_eq!(v["client_facing_source"], "none");
    // Seed data shown: LinkedIn and the seed's coordinates. Never the
    // seed's headcount or year founded (unreliable), though still stored.
    let seed = v["seed_estimates"].as_object().unwrap();
    let mut keys: Vec<_> = seed.keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["linkedin", "note", "seed_latitude", "seed_longitude"]
    );
    assert!(
        seed["note"]
            .as_str()
            .unwrap()
            .contains("not from the FCA Register")
    );
    let stored: String = query_one(
        &s.db,
        "SELECT employee_count_estimate FROM seed_extra WHERE frn = '900002'",
    );
    assert_eq!(stored, "11-50");
}

#[tokio::test]
async fn unknown_firm_is_404() {
    let s = Server::start().await;
    for frn in [
        "123",
        "abc",
        "900001x",
        "WGS00000",
        "9000%2001",
        "a-b",
        "x%27",
    ] {
        let resp = s.get(&format!("/api/firms/{frn}")).await;
        assert_eq!(resp.status(), 404, "{frn}");
    }
}

#[tokio::test]
async fn map_is_geojson_of_placed_firms() {
    let s = Server::start().await;
    let v = s.json("/api/map").await;
    assert_eq!(v["type"], "FeatureCollection");
    let features = v["features"].as_array().unwrap();
    assert_eq!(features.len(), PLACED.len());
    let f = features
        .iter()
        .find(|f| f["properties"]["frn"] == "900003")
        .unwrap();
    assert_eq!(f["type"], "Feature");
    assert_eq!(f["geometry"]["type"], "Point");
    assert_eq!(
        f["geometry"]["coordinates"],
        serde_json::json!([-2.24, 53.48])
    );
    let p = &f["properties"];
    assert_eq!(p["name"], "Bramble Advice Ltd");
    assert_eq!(p["town"], "Stubton");
    assert_eq!(p["type"], "Appointed Representative");
    assert_eq!(p["active_state"], "active");
    assert_eq!(p["network_frn"], "900002");
    assert_eq!(p["region"], "North West");
    assert_eq!(p["district_code"], "E08000003");
    // Only the listed keys; size is the FCA-based size (never the seed's
    // headcount), here awaiting the register.
    assert_eq!(p["size"], "Advisers: awaiting FCA Register");
    assert_eq!(p["size_value"], Value::Null);
    let mut keys: Vec<_> = p.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "active_state",
            "district_code",
            "frn",
            "is_active",
            "name",
            "network_frn",
            "obsidian",
            "region",
            "size",
            "size_value",
            "town",
            "type"
        ]
    );
}

#[tokio::test]
async fn overview_snapshot() {
    let s = Server::start().await;
    insta::assert_json_snapshot!("overview_default", s.json("/api/overview").await);
    insta::assert_json_snapshot!(
        "overview_region_london",
        s.json("/api/overview?region=London").await
    );
}

#[tokio::test]
async fn filter_options() {
    let s = Server::start().await;
    let v = s.json("/api/filters").await;
    let nets = v["network"].as_array().unwrap();
    assert!(nets.contains(&serde_json::json!({
        "frn": "900002", "name": "Testnet Partners Ltd", "members": 2
    })));
    assert_eq!(
        v["region"],
        serde_json::json!(["London", "North West", "West Midlands"])
    );
    // The regulatory status filter is gone (Type and Obsidian remain).
    assert!(v.get("status").is_none());
    assert!(v["counts"].get("status").is_none());
    assert!(v.get("active_only").is_none());
    assert_eq!(
        v["service"],
        serde_json::json!([
            "ADVISORY",
            "INVESTMENT",
            "Investments",
            "Mortgages",
            "Pensions",
            "RETIREMENT_PLANNING"
        ])
    );
    assert_eq!(
        v["type"],
        serde_json::json!(["Appointed Representative", "Directly authorised", "Network"])
    );
}

#[tokio::test]
async fn export_csv_rows() {
    let s = Server::start().await;
    let resp = s.get("/api/export.csv").await;
    assert!(
        resp.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .contains("attachment")
    );
    let text = resp.text().await.unwrap();
    let mut reader = csv::Reader::from_reader(text.as_bytes());
    let header: Vec<String> = reader.headers().unwrap().iter().map(String::from).collect();
    assert_eq!(header, api::EXPORT_COLUMNS);
    let rows: Vec<Vec<String>> = reader
        .records()
        .map(|r| r.unwrap().iter().map(String::from).collect())
        .collect();
    assert_eq!(rows.len(), 14, "every loaded firm (10 seed firms, 4 stubs)");
    let col = |name: &str| api::EXPORT_COLUMNS.iter().position(|c| *c == name).unwrap();
    let row = |frn: &str| rows.iter().find(|r| r[0] == frn).unwrap().clone();

    let r = row("900006");
    assert_eq!(r[col("network_frn")], "900002");
    assert_eq!(r[col("link_source")], "seed_name_inferred");
    assert_eq!(r[col("network_name")], "Testnet Partners Ltd");
    let r = row("900010");
    assert_eq!(r[col("network_name")], "Network unknown (data issue)");
    assert_eq!(r[col("network_frn")], "");
    let r = row("900001");
    assert_eq!(r[col("address")], "1 Example Street");
    assert_eq!(r[col("town")], "Testville");
    assert_eq!(r[col("phone")], "01234 567890");
    assert_eq!(r[col("region")], "London");
    assert!(
        !api::EXPORT_COLUMNS
            .iter()
            .any(|c| c.contains("employee") || c.contains("founded"))
    );
    assert_eq!(r[col("client_facing_count")], "");
    assert_eq!(r[col("client_facing_source")], "none");
    assert_eq!(row("999999")[col("active")], "unknown");
}

/// The same filters select the same firms in search, map, overview and
/// export.
#[tokio::test]
async fn same_filters_same_firms_everywhere() {
    let s = Server::start().await;
    let cases = [
        "",
        "network=900002",
        "network=900002,999001&network=999999",
        "region=London",
        "region=London&region=North%20West",
        "type=Appointed%20Representative",
        "type=Appointed%20Representative",
        // Old links' status= is ignored.
        "status=Authorised",
        "service=Pensions",
        "service=Pensions&service=Mortgages",
        "has_location=true",
        "has_location=false",
        "type=Network&has_location=false",
    ];
    for filters in cases {
        let search = s.json(&format!("/api/search?{filters}")).await;
        let mut search_frns = frns(&search, "results", "frn");
        let overview = s.json(&format!("/api/overview?{filters}")).await;
        let map = s.json(&format!("/api/map?{filters}")).await;
        let export = s.csv(&format!("/api/export.csv?{filters}")).await;

        let total = overview["total"].as_u64().unwrap() as usize;
        assert_eq!(search["total"], total, "search vs overview: {filters:?}");
        overview_charts_add_up(&overview, filters);
        assert_eq!(export.len(), total, "export vs overview: {filters:?}");
        let mut export_frns: Vec<String> = export.iter().map(|r| r[0].clone()).collect();
        search_frns.sort();
        export_frns.sort();
        assert_eq!(search_frns, export_frns, "same firms: {filters:?}");

        // The map shows the placed ones.
        let placed = overview["placement"]["placed"].as_u64().unwrap() as usize;
        let map_frns: Vec<String> = map["features"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["properties"]["frn"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(map_frns.len(), placed, "map vs overview: {filters:?}");
        let placed_export: Vec<String> = export
            .iter()
            .filter(|r| !r[12].is_empty())
            .map(|r| r[0].clone())
            .collect();
        assert_eq!(map_frns, placed_export, "map firms: {filters:?}");
    }

    // Spot checks on what the filters mean.
    let count = |v: Value| v["total"].as_u64().unwrap();
    assert_eq!(count(s.json("/api/overview").await), 14);
    assert_eq!(count(s.json("/api/overview?network=900002").await), 2);
    // Old links' status= is ignored.
    assert_eq!(
        count(
            s.json("/api/overview?status=Unknown%20(not%20in%20seed)")
                .await
        ),
        14
    );
    assert_eq!(count(s.json("/api/overview?has_location=true").await), 5);
}

#[tokio::test]
async fn search_with_query_matches_export_for_same_filters() {
    let s = Server::start().await;
    // With a query, results are the export rows that also match the text.
    let v = s.json("/api/search?q=ltd&region=North%20West").await;
    let mut got = frns(&v, "results", "frn");
    got.sort();
    assert_eq!(got, vec!["900003", "900008"]);
}

#[tokio::test]
async fn rebuilt_database_is_picked_up_without_restart() {
    let s = Server::start().await;
    assert_eq!(s.json("/api/overview").await["total"], 14);
    // Rebuild without two firms and swap it in, as `fca-map build` does.
    let tmp = s.db.with_extension("sqlite.tmp");
    build_db(&tmp, &["900001", "900011"]);
    fs::rename(&tmp, &s.db).unwrap();
    assert_eq!(s.json("/api/overview").await["total"], 12);
    assert_eq!(s.get("/api/firms/900001").await.status(), 404);
}

#[tokio::test]
async fn missing_database_is_503() {
    let s = Server::start().await;
    fs::remove_file(&s.db).unwrap();
    let resp = s.get("/api/overview").await;
    assert_eq!(resp.status(), 503);
    let body: Value = resp.json().await.unwrap();
    assert!(body["error"].as_str().unwrap().contains("make build"));
}

#[tokio::test]
async fn serves_web_dist_when_present() {
    let web = TempDir::new("web");
    fs::write(
        web.0.join("index.html"),
        "<!doctype html><title>map</title>",
    )
    .unwrap();
    fs::write(web.0.join("app.js"), "console.log(1)").unwrap();
    let s = Server::start_with(Some(&web.0)).await;
    assert!(
        s.get("/")
            .await
            .text()
            .await
            .unwrap()
            .contains("<title>map")
    );
    assert_eq!(
        s.get("/app.js").await.text().await.unwrap(),
        "console.log(1)"
    );
    // Client-side routes fall back to index.html; unknown API paths don't.
    assert!(
        s.get("/firm/900001")
            .await
            .text()
            .await
            .unwrap()
            .contains("<title>map")
    );
    let resp = s.get("/api/nope").await;
    assert_eq!(resp.status(), 404);
    assert!(resp.json::<Value>().await.unwrap()["error"].is_string());

    // Without web/dist: API only.
    let s = Server::start_with(Some(Path::new("/nonexistent/dist"))).await;
    assert_eq!(s.get("/").await.status(), 404);
    assert_eq!(s.get("/api/health").await.status(), 200);
}

#[test]
fn formula_safe_rules() {
    use api::formula_safe;
    for risky in ["=1+1", "+44 20 7946 0000", "-2", "@SUM(A1)", "\tx", "\rx"] {
        assert_eq!(formula_safe(risky.into()), format!("'{risky}"), "{risky:?}");
    }
    for fine in ["", "Acme Ltd", "01234 567890", "a=b", "'quoted", " =x"] {
        assert_eq!(formula_safe(fine.into()), fine, "{fine:?}");
    }
}

#[tokio::test]
async fn export_protects_text_cells_not_numbers() {
    let s = Server::start().await;
    let conn = Connection::open(&s.db).unwrap();
    conn.execute_batch(
        "UPDATE firm SET name = '=HYPERLINK(\"http://x.example\",\"click\")' WHERE frn = '900001';
         UPDATE firm_contact SET phone = '+44 20 7946 0000', website = '@evil'
           WHERE frn = '900001';",
    )
    .unwrap();
    drop(conn);

    let rows = s.csv("/api/export.csv").await;
    let col = |name: &str| api::EXPORT_COLUMNS.iter().position(|c| *c == name).unwrap();
    let r = rows.iter().find(|r| r[0] == "900001").unwrap();
    assert_eq!(
        r[col("name")],
        "'=HYPERLINK(\"http://x.example\",\"click\")"
    );
    assert_eq!(r[col("phone")], "'+44 20 7946 0000");
    assert_eq!(r[col("website")], "'@evil");
    // Numbers are untouched: a negative longitude and the latitude.
    assert_eq!(r[col("longitude")], "-0.12");
    assert_eq!(r[col("latitude")], "51.5");
    // Other rows: negative longitudes unchanged everywhere, and no text cell
    // left starting with a formula character.
    for row in &rows {
        let lon = &row[col("longitude")];
        assert!(lon.is_empty() || lon.parse::<f64>().is_ok(), "{lon:?}");
        for (i, cell) in row.iter().enumerate() {
            if !api::NUMERIC_EXPORT_COLUMNS.contains(&api::EXPORT_COLUMNS[i]) {
                assert!(
                    !cell.starts_with(['=', '+', '-', '@', '\t', '\r']),
                    "{cell:?}"
                );
            }
        }
    }

    // Only the CSV is protected: the JSON API returns the stored values.
    let firm = s.json("/api/firms/900001").await;
    assert_eq!(firm["name"], "=HYPERLINK(\"http://x.example\",\"click\")");
    assert_eq!(firm["contacts"][0]["phone"], "+44 20 7946 0000");
    assert_eq!(firm["longitude"], -0.12);
}

/// Every facet count equals the search total with that option selected
/// (its own facet's selection replaced, all other filters and `q` kept).
#[tokio::test]
async fn facet_counts_match_search_totals() {
    let s = Server::start().await;
    let cases = [
        "",
        "region=London",
        "region=North+West&type=Appointed+Representative",
        "service=Mortgages",
        "network=900002",
        "q=advice",
        "q=advice&region=London&region=North+West",
    ];
    let enc = |v: &str| v.replace(' ', "+");
    let mut checked = 0;
    for case in cases {
        let v = s.json(&format!("/api/filters?{case}")).await;
        let counts = &v["counts"];
        let total = s.json(&format!("/api/search?{case}")).await["total"].clone();
        assert_eq!(counts["total"], total, "total: {case:?}");
        for key in ["network", "region", "type", "service", "obsidian"] {
            // The case's other parameters, minus this facet's own.
            let rest: Vec<&str> = case
                .split('&')
                .filter(|p| !p.is_empty() && !p.starts_with(&format!("{key}=")))
                .collect();
            for (option, n) in counts[key].as_object().unwrap() {
                let mut params = rest.clone();
                let own = format!("{key}={}", enc(option));
                params.push(&own);
                let path = format!("/api/search?{}", params.join("&"));
                let got = &s.json(&path).await["total"];
                assert_eq!(got, n, "{key}={option} under {case:?}");
                checked += 1;
            }
        }
    }
    assert!(checked > 40, "only {checked} counts checked");

    // Counts reflect the other filters: with region=London, network 900002's
    // count is its London members only.
    let all = s.json("/api/filters").await;
    let london = s.json("/api/filters?region=London").await;
    assert_eq!(all["counts"]["network"]["900002"], 2);
    assert_eq!(london["counts"]["network"]["900002"], 1);
    // ...and a facet's own selection doesn't narrow its own counts.
    assert_eq!(london["counts"]["region"], all["counts"]["region"]);
    assert_eq!(s.get("/api/filters?bogus=1").await.status().as_u16(), 400);
}

#[tokio::test]
async fn areas_count_placed_firms_by_region_and_district() {
    let s = Server::start().await;
    let v = s.json("/api/areas").await;
    assert_eq!(
        v["regions"],
        serde_json::json!([
            { "name": "London", "count": 2 },
            { "name": "North West", "count": 2 },
            { "name": "West Midlands", "count": 1 },
        ])
    );
    assert_eq!(
        v["districts"][0],
        serde_json::json!({ "code": "E09000033", "name": "Westminster", "count": 2 })
    );
    assert_eq!(v["districts"].as_array().unwrap().len(), 4);

    // The shared filters apply.
    let london = s.json("/api/areas?region=London").await;
    assert_eq!(
        london["regions"],
        serde_json::json!([{ "name": "London", "count": 2 }])
    );
    assert_eq!(london["districts"].as_array().unwrap().len(), 1);

    // Region and district totals match the map's point count for any filter.
    for q in ["", "type=Appointed+Representative", "region=North+West"] {
        let map = s.json(&format!("/api/map?{q}")).await;
        let points = map["features"].as_array().unwrap().len() as i64;
        let areas = s.json(&format!("/api/areas?{q}")).await;
        let sum = |k: &str| -> i64 {
            areas[k]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a["count"].as_i64().unwrap())
                .sum()
        };
        assert_eq!((sum("regions"), sum("districts")), (points, points), "{q}");
    }

    let bad = s.get("/api/areas?bogus=1").await;
    assert_eq!(bad.status().as_u16(), 400);
}

/// The chart aggregates in /api/overview each account for every firm in
/// the selection, and the two size measures are kept apart.
fn overview_charts_add_up(o: &Value, filters: &str) {
    let n = |v: &Value| v.as_i64().unwrap();
    let sum = |rows: &Value, key: &str| {
        rows.as_array()
            .unwrap()
            .iter()
            .map(|r| n(&r[key]))
            .sum::<i64>()
    };
    let total = n(&o["total"]);
    // Market structure (by type) and region by type.
    assert_eq!(sum(&o["by_type"], "count"), total, "by_type: {filters}");
    assert_eq!(
        sum(&o["region_by_type"], "total"),
        total,
        "region_by_type: {filters}"
    );
    for r in o["region_by_type"].as_array().unwrap() {
        assert!(
            n(&r["da"]) + n(&r["ar"]) + n(&r["network"]) <= n(&r["total"]),
            "{filters}"
        );
    }
    // Network concentration: running share ends at most at 100%, in order.
    let c = &o["network_concentration"];
    let top = c["top"].as_array().unwrap();
    assert!(sum(&c["top"], "ars") <= n(&c["linked_ars"]), "{filters}");
    let shares: Vec<f64> = top
        .iter()
        .map(|t| t["cumulative_share"].as_f64().unwrap())
        .collect();
    assert!(
        shares.windows(2).all(|w| w[0] <= w[1]) && shares.iter().all(|&x| x <= 1.0),
        "{filters}"
    );
    // Nothing from the seed's headcount or year founded.
    for gone in ["founded", "size", "advisers_vs_staff"] {
        assert!(o.get(gone).is_none(), "{gone}: {filters}");
    }
    // No adviser counts in the real data: no size block yet.
    assert_eq!(
        o["firm_size"],
        serde_json::json!({ "available": false, "known": 0 }),
        "{filters}"
    );
}

// ---------- advisers and movements (demo database) ----------

fn query_one<T: rusqlite::types::FromSql>(db: &Path, sql: &str) -> T {
    Connection::open(db)
        .unwrap()
        .query_row(sql, [], |r| r.get(0))
        .unwrap()
}

#[tokio::test]
async fn meta_says_whether_the_database_is_the_demo() {
    let real = Server::start().await;
    let v = real.json("/api/meta").await;
    assert_eq!(v["is_demo"], false);
    assert_eq!(v["people"], 0);
    assert_eq!(v["latest_snapshot"], Value::Null);
    assert_eq!(real.json("/api/overview").await["is_demo"], false);

    let demo = Server::start_demo().await;
    let v = demo.json("/api/meta").await;
    assert_eq!(v["is_demo"], true);
    assert_eq!(v["snapshots"], 2);
    assert_eq!(v["latest_snapshot"], "2026-11-15");
    assert_eq!(
        v["movement_period"],
        serde_json::json!({ "start": "2026-10-15", "end": "2026-11-15" })
    );
    assert_eq!(demo.json("/api/overview").await["is_demo"], true);
    assert_eq!(demo.json("/api/firms/DEMO-F001").await["is_demo"], true);
}

#[tokio::test]
async fn movements_feed_newest_first_with_filters() {
    let s = Server::start_demo().await;
    let all = s.json("/api/movements?page_size=200").await;
    // 15 moves, 6 joiners and 6 leavers (one of each: the 116-day gap).
    assert_eq!(all["total"], 27);
    let results = all["results"].as_array().unwrap();
    assert_eq!(results.len(), 27);
    // Newest first.
    let dates: Vec<&str> = results
        .iter()
        .map(|m| m["effective_date"].as_str().unwrap())
        .collect();
    assert!(dates.windows(2).all(|w| w[0] >= w[1]), "{dates:?}");
    let by_type = |t: &str| results.iter().filter(|m| m["type"] == t).count();
    assert_eq!(
        (by_type("moved"), by_type("joined"), by_type("left")),
        (15, 6, 6)
    );
    for m in results {
        let (from, to) = (&m["from"], &m["to"]);
        match m["type"].as_str().unwrap() {
            "moved" => assert!(from.is_object() && to.is_object() && from["frn"] != to["frn"]),
            "joined" => assert!(from.is_null() && to.is_object()),
            "left" => assert!(from.is_object() && to.is_null()),
            t => panic!("type {t}"),
        }
        assert!(m["irn"].as_str().unwrap().starts_with("DEMO"));
        assert!(m["name"].is_string());
    }

    // Default filters: only movements touching an active, in-scope firm.
    let expected: i64 = query_one(
        &s.db,
        "SELECT COUNT(*) FROM movement m WHERE EXISTS (SELECT 1 FROM firm f
           WHERE f.frn IN (m.from_frn, m.to_frn) AND COALESCE(f.is_active, 1) = 1)",
    );
    assert_eq!(s.json("/api/movements").await["total"], expected);

    // type, repeated or comma-separated.
    assert_eq!(s.json("/api/movements?type=moved").await["total"], 15);
    let v = s.json("/api/movements?type=joined,left").await;
    assert_eq!(v["total"], 12);
    assert_eq!(v["types"], serde_json::json!(["joined", "left"]));

    // since: effective on or after the date.
    let v = s
        .json("/api/movements?since=2026-11-01&page_size=200")
        .await;
    let since_count = v["results"].as_array().unwrap().len();
    assert!(since_count > 0 && since_count < 27);
    assert!(
        v["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["effective_date"].as_str().unwrap() >= "2026-11-01")
    );

    // network: movements in or out of the network's member firms.
    let v = s
        .json("/api/movements?network=DEMO-N002&page_size=200")
        .await;
    let members: HashSet<String> = s.json("/api/firms/DEMO-N002").await["members"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["frn"].as_str().unwrap().to_string())
        .collect();
    assert!(v["total"].as_u64().unwrap() > 0);
    for m in v["results"].as_array().unwrap() {
        let touches = |side: &Value| side["frn"].as_str().is_some_and(|f| members.contains(f));
        assert!(touches(&m["from"]) || touches(&m["to"]), "{m}");
    }
    // region likewise.
    let v = s.json("/api/movements?region=Scotland&page_size=200").await;
    for m in v["results"].as_array().unwrap() {
        let frns: Vec<&str> = [&m["from"], &m["to"]]
            .iter()
            .filter_map(|x| x["frn"].as_str())
            .collect();
        let regions: Vec<String> = frns
            .iter()
            .map(|f| {
                query_one(
                    &s.db,
                    &format!("SELECT COALESCE(region, '') FROM firm WHERE frn = '{f}'"),
                )
            })
            .collect();
        assert!(regions.iter().any(|r| r == "Scotland"), "{m}");
    }

    // Paging joins up.
    let p1 = s.json("/api/movements?page_size=10").await;
    let p3 = s.json("/api/movements?page_size=10&page=3").await;
    assert_eq!(
        (
            p1["page_count"].as_u64(),
            p3["results"].as_array().unwrap().len()
        ),
        (Some(3), 7)
    );
    assert_eq!(p1["results"][0], results[0]);

    for bad in [
        "/api/movements?type=promoted",
        "/api/movements?since=last%20week",
        "/api/movements?since=2026-13-01",
        "/api/movements?bogus=1",
        "/api/movements?sort=name",
        "/api/movements?page=0",
    ] {
        assert_eq!(s.get(bad).await.status(), 400, "{bad}");
    }
    // The real (seed sample) database has no movements yet.
    let real = Server::start().await;
    let v = real.json("/api/movements").await;
    assert_eq!(
        (v["total"].as_u64(), v["period"].clone()),
        (Some(0), Value::Null)
    );
}

#[tokio::test]
async fn firm_page_advisers_and_movements() {
    let s = Server::start_demo().await;
    // The accountancy: one adviser (its seed headcount is never shown).
    let f = s.json("/api/firms/DEMO-F007").await;
    // Advice focus and its label; no other lines of business.
    assert_eq!(f["advice_focus"], "mixed");
    assert_eq!(f["advice_label"], "Advice + accountancy");
    assert!(f.get("other_services").is_none());
    assert_eq!(f["advisers"]["count"], 1);
    assert_eq!(f["advisers"]["source"], "counted_from_roles");
    assert_eq!(f["advisers"]["list"].as_array().unwrap().len(), 1);
    assert!(f["seed_estimates"].get("employee_count_estimate").is_none());

    // The list matches the count for every firm; directors who advise show
    // both roles, adviser role first.
    let frns: Vec<String> = Connection::open(&s.db)
        .unwrap()
        .prepare("SELECT frn FROM firm ORDER BY frn")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let mut two_roles = 0;
    for frn in &frns {
        let f = s.json(&format!("/api/firms/{frn}")).await;
        let list = f["advisers"]["list"].as_array().unwrap();
        assert_eq!(
            f["advisers"]["count"].as_u64().unwrap_or(0),
            list.len() as u64,
            "{frn}"
        );
        for a in list {
            let roles = a["roles"].as_array().unwrap();
            assert_eq!(roles[0], "CF30 Customer", "{frn}: {a}");
            two_roles += usize::from(roles.len() == 2);
        }
    }
    assert!(two_roles > 0);

    // A firm with movements: in and out lists agree with its period summary.
    let busiest: String = query_one(
        &s.db,
        "SELECT frn FROM firm_movement ORDER BY joined + left_firm DESC, frn LIMIT 1",
    );
    let f = s.json(&format!("/api/firms/{busiest}")).await;
    let mv = &f["movements"];
    assert_eq!(
        mv["latest_period"]["period"],
        serde_json::json!({ "start": "2026-10-15", "end": "2026-11-15" })
    );
    assert_eq!(
        mv["latest_period"]["joined"].as_u64().unwrap(),
        mv["in"].as_array().unwrap().len() as u64
    );
    assert_eq!(
        mv["latest_period"]["left"].as_u64().unwrap(),
        mv["out"].as_array().unwrap().len() as u64
    );
    for m in mv["in"].as_array().unwrap() {
        assert_eq!(m["to"]["frn"], busiest.as_str());
    }

    // A firm with no role data: no adviser count, never the headcount.
    let none: String = query_one(
        &s.db,
        "SELECT frn FROM firm WHERE client_facing_count IS NULL LIMIT 1",
    );
    let f = s.json(&format!("/api/firms/{none}")).await;
    assert_eq!(f["advisers"]["count"], Value::Null);
    assert_eq!(f["advisers"]["source"], "none");

    // Real database: nothing yet.
    let real = Server::start().await;
    let f = real.json("/api/firms/900001").await;
    assert_eq!(
        f["advisers"],
        serde_json::json!({ "count": null, "source": "none", "list": [] })
    );
    assert_eq!(f["advice_focus"], "pure");
    assert_eq!(f["advice_label"], "Pure advice");
    assert!(f.get("other_services").is_none());
    assert_eq!(f["movements"]["latest_period"], Value::Null);
}

#[tokio::test]
async fn overview_firm_size_and_prospects_by_advisers() {
    let s = Server::start_demo().await;
    let sum_of = |v: &Value, list: &str, key: &str| -> i64 {
        v[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x[key].as_i64().unwrap())
            .sum()
    };
    // An old front end's `measure` is ignored: advisers is the only measure.
    for q in [
        "",
        "region=London",
        "network=DEMO-N001",
        "measure=headcount",
    ] {
        let v = s.json(&format!("/api/overview?{q}")).await;
        let fs = &v["firm_size"];
        assert_eq!(fs["available"], true, "{q}");
        assert!(
            fs.get("measure").is_none() && fs.get("best_prospects").is_none(),
            "{q}"
        );
        // Bands + 0 + unknown = every firm in the selection.
        let total = v["total"].as_i64().unwrap();
        assert_eq!(
            sum_of(fs, "bands", "count")
                + fs["zero"].as_i64().unwrap()
                + fs["unknown"].as_i64().unwrap(),
            total,
            "{q}"
        );
        let bands: Vec<&str> = fs["bands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["band"].as_str().unwrap())
            .collect();
        assert_eq!(bands, ["1", "2–5", "6–10", "11–50", "50+"]);
        let region_sum = sum_of(fs, "by_region", "sum");
        assert_eq!(sum_of(fs, "by_region", "firms"), total, "{q}");
        assert!(fs.get("focus").is_none(), "{q}");
        let in_sel = s
            .json(&format!(
                "/api/search?{}&page_size=200",
                q.replace("measure=headcount", "")
            ))
            .await["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| format!("'{}'", r["frn"].as_str().unwrap()))
            .collect::<Vec<_>>()
            .join(",");
        let expected: i64 = query_one(
            &s.db,
            &format!(
                "SELECT COALESCE(SUM(client_facing_count), 0) FROM firm WHERE frn IN ({in_sel})"
            ),
        );
        assert_eq!(region_sum, expected, "{q}");
        assert!(fs["by_network"].as_array().unwrap().len() <= 10);
        let rules = v["best_prospects"]["rules"].as_array().unwrap();
        assert_eq!(rules.len(), 4, "{q}");
        assert_eq!(rules[3], "2 or more advisers (FCA Register)", "{q}");
    }

    // Best prospects with adviser data: AR or DA (not a network), pure, a
    // phone, 2+ advisers; most advisers first.
    let v = s.json("/api/overview").await;
    let count_type = |types: &str| -> i64 {
        query_one(
            &s.db,
            &format!(
                "SELECT COUNT(*) FROM firm f
                 WHERE type IN ({types}) AND is_network = 0 AND advice_focus = 'pure' AND client_facing_count >= 2
                   AND EXISTS (SELECT 1 FROM firm_contact c WHERE c.frn = f.frn AND c.phone <> '')"
            ),
        )
    };
    let (da, ar) = (
        count_type("'Directly authorised'"),
        count_type("'Appointed Representative'"),
    );
    let expected = da + ar;
    let bp = &v["best_prospects"];
    assert!(da > 0 && ar > 0, "fixture has both: {da} DA, {ar} AR");
    assert_eq!(bp["count"], expected);
    assert_eq!(bp["by_type"], serde_json::json!({ "da": da, "ar": ar }));
    // The switch: only DAs or only ARs, with the type and an AR's network.
    for (t, n, label) in [("da", da, "DA"), ("ar", ar, "AR")] {
        let p = s.json(&format!("/api/prospects?prospect_type={t}")).await;
        assert_eq!(p["count"], n, "{t}");
        assert_eq!(p["prospect_type"], t);
        assert!(
            p["top"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["type"] == label),
            "{t}"
        );
        assert_eq!(
            p["by_type"], bp["by_type"],
            "{t}: counts don't depend on the switch"
        );
    }
    let ars = s.json("/api/prospects?prospect_type=ar").await;
    assert!(
        ars["top"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["network"]["frn"].is_string())
    );
    assert!(
        bp["top"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["type"] == "DA")
            .all(|r| r["network"].is_null())
    );
    assert_eq!(
        s.get("/api/prospects?prospect_type=network").await.status(),
        400
    );
    assert_eq!(bp["by_advisers"], true);
    assert_eq!(bp["filter"], serde_json::json!({ "prospects": true }));
    let top = bp["top"].as_array().unwrap();
    assert_eq!(top.len() as i64, expected.min(20));
    assert!(
        top.windows(2)
            .all(|w| w[0]["advisers"].as_i64() >= w[1]["advisers"].as_i64())
    );
    assert!(top.iter().all(|f| {
        f["phone"]
            .as_str()
            .is_some_and(|p| p.starts_with("01632 960"))
    }));
    // The prospects filter selects exactly these firms everywhere; old
    // links (prospects=advisers / headcount) give the same firms.
    for q in [
        "prospects=true",
        "prospects=advisers",
        "prospects=headcount",
    ] {
        let listed = s.json(&format!("/api/search?{q}&page_size=200")).await;
        assert_eq!(listed["total"], expected, "{q}");
        assert_eq!(
            s.csv(&format!("/api/export.csv?{q}")).await.len() as i64,
            expected,
            "{q}"
        );
    }
    assert!(v["firm_size"].get("focus").is_none());

    // Real database: no adviser counts, so no size block, and best prospects
    // drop the adviser rule (nothing replaces it).
    let real = Server::start().await;
    let v = real.json("/api/overview").await;
    assert_eq!(
        v["firm_size"],
        serde_json::json!({ "available": false, "known": 0 })
    );
    let bp = &v["best_prospects"];
    assert_eq!(
        bp["rules"],
        serde_json::json!([
            "Appointed representative or directly authorised (not a network)",
            "Pure advice: no accountancy, legal or software services",
            "Has a phone number",
        ])
    );
    assert_eq!(bp["by_advisers"], false);
    let expected: i64 = query_one(
        &real.db,
        "SELECT COUNT(*) FROM firm f
         WHERE type IN ('Directly authorised', 'Appointed Representative') AND is_network = 0
           AND advice_focus = 'pure'
           AND EXISTS (SELECT 1 FROM firm_contact c WHERE c.frn = f.frn AND TRIM(c.phone) <> '')",
    );
    assert!(expected > 0);
    assert_eq!(bp["count"], expected);
    let names: Vec<&str> = bp["top"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "by name without adviser counts");
    assert_eq!(
        real.json("/api/search?prospects=headcount").await["total"],
        expected
    );
    assert_eq!(real.get("/api/overview?measure=staff").await.status(), 200);
}

// ---------- excluded firms, movement flag ----------

#[tokio::test]
async fn out_of_scope_seed_firms_are_not_loaded() {
    let s = Server::start().await;
    // 900012 lists only mortgages and insurance: no page, no search hit, not
    // in the export, the map or its network's members.
    assert_eq!(s.get("/api/firms/900012").await.status(), 404);
    let v = s.json("/api/search?q=excluded").await;
    assert_eq!(v["total"], 0);
    assert_eq!(s.json("/api/search?q=900012").await["total"], 0);
    let export = s.csv("/api/export.csv").await;
    assert!(export.iter().all(|r| r[0] != "900012"));
    let map = s.json("/api/map").await.to_string();
    assert!(!map.contains("900012"));
    let net = s.json("/api/firms/900002").await;
    assert_eq!(net["members"]["count"], 2);
    assert!(net["members"].get("out_of_scope").is_none());
    assert!(net.get("in_scope").is_none() && net.get("scope_missing").is_none());
    // The scope toggle is gone.
    assert_eq!(
        s.get("/api/search?include_out_of_scope=true")
            .await
            .status(),
        400
    );
    // Network stubs stay.
    for stub in ["999001", "999002", "999999"] {
        assert_eq!(
            s.json(&format!("/api/firms/{stub}")).await["source"],
            "gtm_seed_network"
        );
    }
}

/// A server on the sample database, with one person role added, and the
/// MOVEMENT_ENABLED flag as given.
async fn with_people(movement_enabled: bool) -> Server {
    let dir = TempDir::new("people");
    let db = dir.0.join("market.sqlite");
    build_db(&db, &[]);
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "INSERT INTO person (irn, name, status) VALUES ('ABC01234', 'A Person', 'Active');
         INSERT INTO person_role (irn, frn, role, is_client_facing, status)
             VALUES ('ABC01234', '900001', 'CF30 Customer', 1, 'Active');",
    )
    .unwrap();
    drop(conn);
    Server::serve(dir, db, None, movement_enabled).await
}

#[tokio::test]
async fn movements_enabled_flag_and_reason() {
    let state = |v: &Value| (v["enabled"].clone(), v["reason"].clone());
    let off = |reason: &str| (Value::Bool(false), Value::from(reason));
    for path in ["/api/movements", "/api/movements/summary"] {
        // Real database, no people data: off, whatever MOVEMENT_ENABLED says.
        let real = Server::start().await;
        assert_eq!(
            state(&real.json(path).await),
            off("no people data yet"),
            "{path}"
        );
        // People data, but not enabled for this database.
        let s = with_people(false).await;
        let v = s.json(path).await;
        assert_eq!(state(&v), off("not enabled for this database"), "{path}");
        assert_eq!(v["total"], 0);
        // People data and MOVEMENT_ENABLED=true.
        let s = with_people(true).await;
        assert_eq!(
            state(&s.json(path).await),
            (Value::Bool(true), Value::Null),
            "{path}"
        );
        // Demo: always on.
        let demo = Server::start_demo().await;
        assert_eq!(
            state(&demo.json(path).await),
            (Value::Bool(true), Value::Null),
            "{path}"
        );
    }
    let real = Server::start().await;
    let meta = real.json("/api/meta").await;
    assert_eq!(
        (
            meta["movements_enabled"].clone(),
            meta["movements_reason"].clone()
        ),
        off("no people data yet")
    );
}

#[tokio::test]
async fn movements_summary_counts_types_and_busiest_firms() {
    let s = Server::start_demo().await;
    let v = s.json("/api/movements/summary").await;
    assert_eq!(
        v["by_type"],
        serde_json::json!({ "moved": 15, "joined": 6, "left": 6 })
    );
    assert_eq!(v["total"], 27);
    assert_eq!(
        v["period"],
        serde_json::json!({ "start": "2026-10-15", "end": "2026-11-15" })
    );
    let firms = v["firms"].as_array().unwrap();
    assert!(!firms.is_empty() && firms.len() <= 10);
    // Busiest first; net = joined - left; in/out agree with the feed.
    let busy = |f: &Value| f["joined"].as_i64().unwrap() + f["left"].as_i64().unwrap();
    assert!(firms.windows(2).all(|w| busy(&w[0]) >= busy(&w[1])));
    let top = &firms[0];
    assert_eq!(
        top["net"].as_i64(),
        Some(top["joined"].as_i64().unwrap() - top["left"].as_i64().unwrap())
    );
    let feed = s.json("/api/movements?page_size=200").await;
    let frn = top["frn"].as_str().unwrap();
    let into = feed["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["to"]["frn"] == frn)
        .count();
    assert_eq!(top["joined"].as_u64(), Some(into as u64));
    // Filters and type apply as in the feed.
    let moved = s.json("/api/movements/summary?type=moved").await;
    assert_eq!(moved["total"], 15);
    let north = s.json("/api/movements/summary?network=DEMO-N001").await;
    assert_eq!(
        north["total"],
        s.json("/api/movements?network=DEMO-N001").await["total"]
    );
    assert_eq!(s.get("/api/movements/summary?page=2").await.status(), 400);
    assert_eq!(
        s.get("/api/movements/summary?network=99%20x")
            .await
            .status(),
        400
    );
}

#[tokio::test]
async fn demo_ids_work_in_firm_pages_search_and_network_filter() {
    let s = Server::start_demo().await;
    assert_eq!(s.json("/api/firms/DEMO-F007").await["frn"], "DEMO-F007");
    let v = s.json("/api/search?q=demo-f007").await;
    assert_eq!(v["results"][0]["frn"], "DEMO-F007");
    assert_eq!(v["results"][0]["match"], "frn");
    let v = s.json("/api/search?network=DEMO-N002&page_size=200").await;
    assert!(v["total"].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn size_band_and_prospect_filters() {
    let s = Server::start_demo().await;
    let total = |q: &str| {
        let q = q.to_string();
        let s = &s;
        async move {
            s.json(&format!("/api/search?{q}")).await["total"]
                .as_i64()
                .unwrap()
        }
    };
    for (q, sql) in [
        ("advisers=2-5", "client_facing_count BETWEEN 2 AND 5"),
        (
            "advisers=2%E2%80%935",
            "client_facing_count BETWEEN 2 AND 5",
        ),
        (
            "advisers=1&advisers=50%2B",
            "(client_facing_count = 1 OR client_facing_count > 50)",
        ),
        // The seed's headcount isn't a filter any more: old links ignore it.
        ("headcount=11-50", "1 = 1"),
        ("business=mixed", "advice_focus = 'mixed'"),
        (
            "business=pure&advisers=6-10",
            "advice_focus = 'pure' AND client_facing_count BETWEEN 6 AND 10",
        ),
        ("business=pure&business=mixed", "advice_focus IS NOT NULL"),
        // `focus` was the earlier name: old links ignore it.
        ("focus=mixed", "1 = 1"),
        ("focus=other", "1 = 1"),
    ] {
        let expected: i64 = query_one(
            &s.db,
            &format!("SELECT COUNT(*) FROM firm f WHERE COALESCE(is_active, 1) = 1 AND {sql}"),
        );
        assert_eq!(total(q).await, expected, "{q}");
        // Overview and export agree.
        assert_eq!(
            s.json(&format!("/api/overview?{q}")).await["total"],
            expected,
            "{q}"
        );
        assert_eq!(
            s.csv(&format!("/api/export.csv?{q}")).await.len() as i64,
            expected,
            "{q}"
        );
    }
    for bad in ["advisers=3-4", "prospects=staff", "business=other"] {
        assert_eq!(
            s.get(&format!("/api/search?{bad}")).await.status(),
            400,
            "{bad}"
        );
    }
}

#[tokio::test]
async fn active_only_from_old_links_is_ignored() {
    let s = Server::start().await;
    // Every remaining firm is active (or a stub), so the parameter changes
    // nothing, whatever its value.
    let base = s.json("/api/search").await["total"].clone();
    assert_eq!(base, 14);
    for q in ["active_only=false", "active_only=true", "active_only=maybe"] {
        for path in ["/api/search", "/api/overview", "/api/filters"] {
            let resp = s.get(&format!("{path}?{q}")).await;
            assert_eq!(resp.status(), 200, "{path}?{q}");
        }
        assert_eq!(
            s.json(&format!("/api/search?{q}")).await["total"],
            base,
            "{q}"
        );
        assert_eq!(
            s.csv(&format!("/api/export.csv?{q}")).await.len(),
            14,
            "{q}"
        );
    }
    // No closed state anywhere: seed firms are active, stubs unknown.
    let all = s.json("/api/search?page_size=200").await;
    let states: std::collections::BTreeSet<String> = all["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["active_state"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(states, ["active".to_string(), "unknown".to_string()].into());
    let o = s.json("/api/overview").await;
    assert!(o.get("by_active").is_none());
}

/// The adviser sorts on the demo database (which has adviser counts):
/// most advisers first (or fewest), firms without a count last either way,
/// ties by name; pages join up; the export follows the sort.
/// The size a row sorts by: member firms for a network, else advisers.
fn size_value(r: &Value) -> Option<i64> {
    match r["size"]["kind"].as_str() {
        Some("network") => r["size"]["members"].as_i64(),
        _ => r["advisers"].as_i64(),
    }
}

#[tokio::test]
async fn demo_sorts_networks_by_members_and_firms_by_advisers() {
    let s = Server::start_demo().await;
    let v = s.json("/api/search?sort=advisers_desc&page_size=200").await;
    let rows = v["results"].as_array().unwrap();
    let net = rows
        .iter()
        .find(|r| r["size"]["kind"] == "network")
        .expect("a network");
    let firm = rows
        .iter()
        .find(|r| r["size"]["kind"] == "firm")
        .expect("a firm");
    assert!(
        net["size"]["text"]
            .as_str()
            .unwrap()
            .ends_with("member firms")
    );
    assert_eq!(net["size"]["members"].as_i64(), size_value(net));
    assert_eq!(firm["size"]["advisers"], firm["advisers"]);
}

#[tokio::test]
async fn demo_sorts_by_advisers() {
    let s = Server::start_demo().await;
    let all = s.json("/api/search?page_size=200").await;
    let total = all["total"].as_u64().unwrap() as usize;
    let max = all["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(size_value)
        .max()
        .unwrap();
    let uncounted = all["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| size_value(r).is_none())
        .count();
    assert!(uncounted > 0, "the demo has a firm without a count");
    for (sort, desc) in [("advisers_desc", true), ("advisers_asc", false)] {
        for base in ["", "q=ltd&"] {
            let v = s
                .json(&format!("/api/search?{base}sort={sort}&page_size=200"))
                .await;
            let rows = v["results"].as_array().unwrap();
            let counts: Vec<Option<i64>> = rows.iter().map(size_value).collect();
            let known = counts.iter().take_while(|c| c.is_some()).count();
            assert!(
                counts[known..].iter().all(Option::is_none),
                "no count last: {base}{sort}: {counts:?}"
            );
            for (i, pair) in rows[..known].windows(2).enumerate() {
                let (a, b) = (counts[i].unwrap(), counts[i + 1].unwrap());
                assert!(
                    if desc { a >= b } else { a <= b },
                    "{base}{sort}: {counts:?}"
                );
                if a == b {
                    let name = |r: &Value| r["name"].as_str().unwrap().trim().to_lowercase();
                    assert!(
                        name(&pair[0]) <= name(&pair[1]),
                        "ties by name: {base}{sort}"
                    );
                }
            }
            if base.is_empty() {
                assert_eq!(rows.len(), total);
                if desc {
                    assert_eq!(counts[0], Some(max), "largest first");
                }
                assert_eq!(total - known, uncounted, "every uncounted firm is last");
            }
            // Pages of 7 join up to the same order.
            let one = frns(&v, "results", "frn");
            let mut walked = Vec::new();
            for page in 1..=one.len().div_ceil(7) {
                let p = s
                    .json(&format!(
                        "/api/search?{base}sort={sort}&page={page}&page_size=7"
                    ))
                    .await;
                walked.extend(frns(&p, "results", "frn"));
            }
            assert_eq!(walked, one, "pages join up: {base}{sort}");
            // The export (filters only) follows the sort.
            if base.is_empty() {
                let csv = s
                    .get(&format!("/api/export.csv?sort={sort}"))
                    .await
                    .text()
                    .await
                    .unwrap();
                let exported: Vec<String> = csv
                    .lines()
                    .skip(1)
                    .map(|l| l.split(',').next().unwrap().to_string())
                    .collect();
                assert_eq!(exported, one, "export follows {sort}");
            }
        }
    }
    // Relevance is the default order; the export rejects a bad sort.
    assert_eq!(
        frns(
            &s.json("/api/search?q=ltd&sort=relevance&page_size=200")
                .await,
            "results",
            "frn"
        ),
        frns(
            &s.json("/api/search?q=ltd&page_size=200").await,
            "results",
            "frn"
        ),
    );
    assert_eq!(s.get("/api/export.csv?sort=advisers").await.status(), 400);
}

/// The Business filter on the demo database: two options with live counts
/// that match /api/search, and labels on every hit and in the export.
#[tokio::test]
async fn business_filter_counts_labels_and_export() {
    let s = Server::start_demo().await;
    let v = s.json("/api/filters").await;
    assert_eq!(
        v["business"],
        serde_json::json!([
            { "value": "pure", "label": "Pure advice" },
            { "value": "mixed", "label": "Advice + other services" },
        ])
    );
    for case in ["", "region=London", "type=Directly+authorised", "q=ltd"] {
        let counts = s.json(&format!("/api/filters?{case}")).await["counts"]["business"].clone();
        let mut n = 0;
        for (option, count) in counts.as_object().unwrap() {
            let total = s
                .json(&format!("/api/search?{case}&business={option}"))
                .await["total"]
                .clone();
            assert_eq!(&total, count, "business={option} under {case:?}");
            n += 1;
        }
        assert_eq!(n, 2, "{case:?}");
    }
    let mixed: i64 = query_one(
        &s.db,
        "SELECT COUNT(*) FROM firm WHERE advice_focus = 'mixed'",
    );
    assert!(mixed > 0);
    // Each hit carries the focus and its label; the export's business column
    // is the label.
    let hits = s.json("/api/search?business=mixed&page_size=200").await;
    for h in hits["results"].as_array().unwrap() {
        assert_eq!(h["advice_focus"], "mixed");
        assert!(h["advice_label"].as_str().unwrap().starts_with("Advice + "));
    }
    let rows = s.csv("/api/export.csv?business=pure").await;
    assert_eq!(
        rows.len() as i64,
        query_one::<i64>(
            &s.db,
            "SELECT COUNT(*) FROM firm WHERE advice_focus = 'pure'"
        )
    );
    let col = api::EXPORT_COLUMNS
        .iter()
        .position(|c| *c == "business")
        .unwrap();
    assert!(rows.iter().all(|r| r[col] == "Pure advice"));
    let rows = s.csv("/api/export.csv?business=mixed").await;
    assert!(rows.iter().all(|r| r[col].starts_with("Advice + ")));
    assert!(rows.iter().any(|r| r[col] == "Advice + accountancy"));
}

/// Best prospects page by 20 in the overview's order: pages 1 and 2 don't
/// overlap, every page joins up to the whole list, and the last page ends
/// at the total. With adviser data (demo) and without (fixture).
#[tokio::test]
async fn prospects_pages_join_up() {
    // The fixture plus 45 more prospects (some sharing a name, so FRN has to
    // break ties), enough for three pages; and the demo, with adviser data.
    let extra = Server::start().await;
    {
        let conn = Connection::open(&extra.db).unwrap();
        for i in 0..45 {
            let frn = format!("{}", 800_000 + i);
            let name = format!("Prospect {:02}", i / 3);
            conn.execute(
                "INSERT INTO firm (frn, name, type, advice_focus, advice_label, source)
                 VALUES (?1, ?2, 'Directly authorised', 'pure', 'Pure advice', 'gtm_seed')",
                rusqlite::params![frn, name],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO firm_contact (frn, address_type, phone) VALUES (?1, 'Principal', '01632 960000')",
                [&frn],
            )
            .unwrap();
        }
    }
    let first = extra.json("/api/prospects").await;
    assert!(first["count"].as_u64().unwrap() > 40, "{}", first["count"]);
    for s in [extra, Server::start_demo().await] {
        let first = s.json("/api/prospects").await;
        assert_eq!(first, s.json("/api/prospects?page=1").await);
        assert_eq!(
            first["count"],
            s.json("/api/overview").await["best_prospects"]["count"]
        );
        let count = first["count"].as_u64().unwrap() as usize;
        let pages = first["page_count"].as_u64().unwrap() as usize;
        assert_eq!(pages, count.div_ceil(20));
        let mut walked: Vec<String> = Vec::new();
        for page in 1..=pages {
            let v = s.json(&format!("/api/prospects?page={page}")).await;
            assert_eq!(v["page"], page as u64);
            assert_eq!(v["offset"], ((page - 1) * 20) as u64);
            let got = frns(&v, "top", "frn");
            let want = if page < pages {
                20
            } else {
                count - 20 * (pages - 1)
            };
            assert_eq!(got.len(), want, "page {page}");
            if page == 2 {
                assert!(
                    got.iter().all(|f| !walked.contains(f)),
                    "pages 1 and 2 overlap"
                );
            }
            walked.extend(got);
        }
        // The last page ends at the total: every prospect once, none skipped.
        assert_eq!(walked.len(), count);
        let unique: HashSet<&String> = walked.iter().collect();
        assert_eq!(unique.len(), count);
        let mut all = frns(
            &s.json("/api/search?prospects=true&page_size=200").await,
            "results",
            "frn",
        );
        let mut sorted = walked.clone();
        all.sort();
        sorted.sort();
        if count <= 200 {
            assert_eq!(sorted, all);
        }
        // Past the end: empty, same count. A bad page is a 400.
        let past = s.json(&format!("/api/prospects?page={}", pages + 1)).await;
        assert_eq!(frns(&past, "top", "frn").len(), 0);
        assert_eq!(past["count"], count as u64);
        for bad in ["page=0", "page=x", "bogus=1"] {
            assert_eq!(
                s.get(&format!("/api/prospects?{bad}")).await.status(),
                400,
                "{bad}"
            );
        }
        // Filters apply.
        let london = s.json("/api/prospects?region=London").await;
        assert!(london["count"].as_u64().unwrap() <= count as u64);
    }
}

// ---------- nearby ----------

/// Firms placed due north of Manchester (900003, an AR of Testnet 900002)
/// at these distances in miles; `true` = also a Testnet member.
const AROUND_MANCHESTER: [(&str, f64, bool); 9] = [
    ("880001", 6.0, false),
    ("880002", 0.5, false),
    ("880003", 3.0, true),
    ("880004", 9.5, false),
    ("880005", 1.0, true),
    ("880006", 12.0, false),
    ("880007", 2.0, false),
    ("880008", 11.0, true),
    ("880009", 4.0, false),
];

fn place_around_manchester(db: &Path) {
    let conn = Connection::open(db).unwrap();
    for (frn, miles, member) in AROUND_MANCHESTER {
        // Due north: latitude only (1 mile ≈ 1/69.05 degrees).
        let lat =
            53.48 + (miles * crate::geo::KM_PER_MILE / crate::geo::EARTH_RADIUS_KM).to_degrees();
        conn.execute(
            "INSERT INTO firm (frn, name, type, source, latitude, longitude, has_location, region)
             VALUES (?1, ?2, 'Directly authorised', 'gtm_seed', ?3, -2.24, 1, 'North West')",
            rusqlite::params![frn, format!("Near {frn}"), lat],
        )
        .unwrap();
        if member {
            conn.execute(
                "INSERT INTO network_member (network_frn, member_frn, link_source) VALUES ('900002', ?1, 'seed_frn')",
                [frn],
            )
            .unwrap();
        }
    }
}

#[tokio::test]
async fn nearby_firms_nearest_first_within_ten_miles() {
    let s = Server::start().await;
    place_around_manchester(&s.db);
    let v = s.json("/api/firms/900003/nearby").await;
    assert_eq!(v["has_location"], true);
    assert_eq!(v["radius_miles"], 10.0);
    // Nearest five, nearest first; never the firm itself; 12 miles is out.
    assert_eq!(
        frns(&v, "nearby", "frn"),
        ["880002", "880005", "880007", "880003", "880009"]
    );
    let miles: Vec<f64> = v["nearby"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["distance_miles"].as_f64().unwrap())
        .collect();
    assert_eq!(miles, [0.5, 1.0, 2.0, 3.0, 4.0]);
    assert_eq!(v["nearby"][0]["name"], "Near 880002");
    // Testnet members nearby: within 10 miles only (11 is out).
    assert_eq!(v["network"]["frn"], "900002");
    assert_eq!(frns(&v["network"], "members", "frn"), ["880005", "880003"]);

    // From one of the new firms: 900003 itself shows up, and the firm
    // asking never does. A DA has no network block.
    let v = s.json("/api/firms/880004/nearby").await;
    let got = frns(&v, "nearby", "frn");
    assert!(!got.contains(&"880004".to_string()));
    // 11, 12, 6, 4 and 3 miles north are 1.5, 2.5, 3.5, 5.5 and 6.5 away.
    assert_eq!(got, ["880008", "880006", "880001", "880009", "880003"]);
    assert_eq!(v["network"], Value::Null);
}

#[tokio::test]
async fn nearby_without_a_location_is_empty() {
    let s = Server::start().await;
    // 900004 is in the fixture but not placed.
    let v = s.json("/api/firms/900004/nearby").await;
    assert_eq!(v["has_location"], false);
    assert_eq!(v["nearby"], serde_json::json!([]));
    assert_eq!(v["network"], Value::Null);
    assert_eq!(s.get("/api/firms/123456/nearby").await.status(), 404);
    // Two placed London firms see each other.
    let v = s.json("/api/firms/900001/nearby").await;
    assert_eq!(frns(&v, "nearby", "frn"), ["900006"]);
}

/// The test database with FCA Register data added by hand: AR-list links
/// with dates, people, a trading name and a disciplinary record.
async fn start_register() -> Server {
    let dir = TempDir::new("register");
    let db = dir.0.join("market.sqlite");
    build_db(&db, &[]);
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "DELETE FROM network_member WHERE network_frn = '900002';
         INSERT INTO network_member (network_frn, member_frn, status, effective_from, effective_to,
                                     member_name, link_source) VALUES
           ('900002', '900003', 'Current', '2015-04-03', NULL, 'Bramble Advice Ltd', 'fca_ar'),
           ('900002', '900006', 'Current', '2024-11-01', NULL, 'Elm Street Advisers', 'fca_ar'),
           ('900002', '900010', 'Previous', '2010-01-01', '2024-12-01', 'Ivy Financial Ltd', 'fca_ar'),
           ('900002', '900099', 'Previous', '2009-01-01', '2024-10-01', 'Gone Ltd', 'fca_ar');
         INSERT INTO firm_name (frn, name, name_type, effective_from, effective_to) VALUES
           ('900003', 'Bramble Advice Ltd', 'Registered', NULL, NULL),
           ('900003', 'Bramble Wealth Partners', 'Trading', '2016-01-01', NULL),
           ('900003', 'Old Bramble Name', 'Previous trading', '2001-01-01', '2005-01-01');
         INSERT INTO person (irn, name, status, workplace_firm, workplace_location) VALUES
           ('EXM00001', 'Ann Example', 'Approved by regulator', 'Bramble Advice Ltd', 'Leeds'),
           ('EXM00002', '=Bob Example', 'Approved by regulator', 'Elm Street Advisers', 'York');
         INSERT INTO person_role (irn, frn, role, is_client_facing, status, effective_from, effective_to) VALUES
           ('EXM00001', '900003', NULL, 1, 'Approved by regulator', NULL, NULL),
           ('EXM00001', '900006', NULL, 0, 'Approved by regulator', '2019-01-01', '2023-01-01'),
           ('EXM00002', '900003', NULL, 0, 'Regulatory approval no longer required', NULL, NULL),
           ('EXM00002', '900006', NULL, 1, 'Approved by regulator', NULL, NULL);
         UPDATE firm SET client_facing_count = 1,
                         client_facing_source = 'workplace_location (unconfirmed)'
          WHERE frn IN ('900003', '900006');
         INSERT INTO firm_disciplinary (frn, detail) VALUES ('900003', '{\"Action\": \"Fine\"}');",
    )
    .unwrap();
    crate::search::build_index(&conn).unwrap();
    drop(conn);
    Server::serve(dir, db, None, false).await
}

#[tokio::test]
async fn firm_page_people_network_history_and_disciplinary() {
    let s = start_register().await;
    let f = s.json("/api/firms/900003").await;
    assert_eq!(f["trading_names"][0]["name"], "Bramble Wealth Partners");
    assert_eq!(
        f["trading_names"].as_array().unwrap().len(),
        1,
        "previous names left out"
    );
    // An AR-list link is confirmed and says where it came from.
    assert_eq!(f["network"]["confirmed"], true);
    assert_eq!(
        f["network"]["label"],
        "on the network's appointed representatives list (FCA Register)"
    );
    assert_eq!(
        f["network_history"],
        serde_json::json!([{ "network_frn": "900002", "network_name": "Testnet Partners Ltd",
                 "status": "Current", "effective_from": "2015-04-03", "effective_to": null,
                 "current": true, "loaded": true }])
    );
    let list = f["people"]["list"].as_array().unwrap();
    assert_eq!(
        list.iter()
            .map(|p| (
                p["irn"].as_str().unwrap(),
                p["customer_facing"].as_bool().unwrap()
            ))
            .collect::<Vec<_>>(),
        [("EXM00002", false), ("EXM00001", true)],
        "by name: \"=Bob\" sorts first"
    );
    assert_eq!(
        (
            f["people"]["listed"].as_i64(),
            f["people"]["approved"].as_i64()
        ),
        (Some(2), Some(1))
    );
    assert_eq!(f["disciplinary"], serde_json::json!([{ "Action": "Fine" }]));
    // A firm that left a network shows it as previous, with both dates.
    let h = s.json("/api/firms/900010").await;
    assert_eq!(h["network_history"][0]["current"], false);
    assert_eq!(h["network_history"][0]["effective_to"], "2024-12-01");
    assert_eq!(h["disciplinary"], serde_json::json!([]));
}

#[tokio::test]
async fn person_page_lists_current_and_previous_firms() {
    let s = start_register().await;
    let p = s.json("/api/people/exm00001").await;
    assert_eq!(
        (p["irn"].as_str(), p["name"].as_str()),
        (Some("EXM00001"), Some("Ann Example"))
    );
    assert_eq!(p["workplace_firm"], "Bramble Advice Ltd");
    let firms: Vec<(String, bool, bool)> = p["firms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["frn"].as_str().unwrap().into(),
                f["current"].as_bool().unwrap(),
                f["customer_facing"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        firms,
        [
            ("900003".into(), true, true),
            ("900006".into(), false, false)
        ]
    );
    assert_eq!(p["firms"][1]["effective_to"], "2023-01-01");
    assert_eq!(s.get("/api/people/NOPE123").await.status(), 404);
    assert_eq!(s.get("/api/people/bad%20irn").await.status(), 404);
}

#[tokio::test]
async fn search_finds_people_by_name_and_irn_and_firms_by_trading_name() {
    let s = start_register().await;
    let v = s.json("/api/search?q=example").await;
    assert_eq!(v["people_total"], 2);
    let firms = |p: &Value| -> Vec<String> {
        p["firms"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["frn"].as_str().unwrap().to_string())
            .collect()
    };
    let v = s.json("/api/search?q=ann%20example").await;
    assert_eq!(v["people_total"], 1, "every word must match");
    assert_eq!(v["people"][0]["irn"], "EXM00001");
    assert_eq!(
        firms(&v["people"][0]),
        ["900003", "900006"],
        "current first"
    );
    let v = s.json("/api/search?q=EXM00002").await;
    assert_eq!(v["people"][0]["irn"], "EXM00002");
    assert_eq!(v["people_total"], 1);
    let v = s.json("/api/search?q=bramble%20wealth%20partners").await;
    assert_eq!(v["results"][0]["frn"], "900003");
    assert_eq!(v["results"][0]["match"], "other_name");
    // Filters don't change the people found; no query, no people.
    assert_eq!(s.json("/api/search").await["people"], serde_json::json!([]));
}

#[tokio::test]
async fn network_changes_counts_equal_the_filter() {
    let s = start_register().await;
    let o = s.json("/api/overview").await;
    let nc = &o["network_changes"];
    assert_eq!(nc["available"], true);
    // Joins: 6 months back from the latest join (2024-11-01).
    assert_eq!(nc["joined"]["until"], "2024-11-01");
    assert_eq!(nc["joined"]["since"], "2024-05-01");
    assert_eq!(nc["joined"]["count"], 1);
    assert_eq!(nc["joined"]["examples"][0]["frn"], "900006");
    assert_eq!(nc["joined"]["examples"][0]["date"], "2024-11-01");
    // Leaves: 12 months back from the latest leave; one leaver isn't loaded.
    assert_eq!(nc["left"]["until"], "2024-12-01");
    assert_eq!(nc["left"]["count"], 1);
    assert_eq!(nc["left"]["examples"][0]["frn"], "900010");
    assert_eq!(nc["left"]["not_loaded"], 1);
    for (value, key) in [("joined_6m", "joined"), ("left_12m", "left")] {
        let list = s.json(&format!("/api/search?network_change={value}")).await;
        assert_eq!(list["total"], nc[key]["count"], "{value}");
        // With another filter too: the panel follows the filters.
        let o = s
            .json("/api/overview?type=Appointed%20Representative")
            .await;
        let l = s
            .json(&format!(
                "/api/search?network_change={value}&type=Appointed%20Representative"
            ))
            .await;
        assert_eq!(
            l["total"], o["network_changes"][key]["count"],
            "{value} + type"
        );
    }
    assert_eq!(
        s.get("/api/search?network_change=joined_1y").await.status(),
        400
    );
}

#[tokio::test]
async fn people_csv_one_row_per_link_with_formula_protection() {
    let s = start_register().await;
    let csv = s.get("/api/people.csv").await.text().await.unwrap();
    let mut rows = csv::Reader::from_reader(csv.as_bytes());
    assert_eq!(
        rows.headers().unwrap().iter().collect::<Vec<_>>(),
        [
            "irn",
            "name",
            "status",
            "firm_frn",
            "firm_name",
            "customer_facing"
        ]
    );
    let rows: Vec<csv::StringRecord> = rows.records().map(Result::unwrap).collect();
    assert_eq!(rows.len(), 4, "one per person_role row");
    assert!(
        rows.iter().any(|r| &r[1] == "'=Bob Example"),
        "formula-safe: {rows:?}"
    );
    assert!(
        rows.iter()
            .any(|r| &r[0] == "EXM00001" && &r[3] == "900003" && &r[5] == "yes")
    );
    // Filters apply to the firms.
    let one = s
        .get("/api/people.csv?network=900002&type=Network")
        .await
        .text()
        .await
        .unwrap();
    assert_eq!(one.lines().count(), 1, "header only when no firm matches");
}

#[tokio::test]
async fn seed_version_has_no_people_or_network_changes() {
    let s = Server::start().await;
    let v = s.json("/api/search?q=bramble").await;
    assert_eq!(
        (v["people"].clone(), v["people_total"].clone()),
        (serde_json::json!([]), serde_json::json!(0))
    );
    assert!(v["total"].as_i64().unwrap() >= 1, "firm search unchanged");
    assert_eq!(
        s.json("/api/overview").await["network_changes"],
        serde_json::json!({ "available": false })
    );
    assert_eq!(s.get("/api/people/EXM00001").await.status(), 404);
    let csv = s.get("/api/people.csv").await.text().await.unwrap();
    assert_eq!(
        csv.trim(),
        "irn,name,status,firm_frn,firm_name,customer_facing"
    );
    let f = s.json("/api/firms/900003").await;
    assert_eq!(
        (
            f["network_history"].clone(),
            f["disciplinary"].clone(),
            f["people"].clone()
        ),
        (serde_json::json!([]), serde_json::json!([]), Value::Null)
    );
}

#[tokio::test]
async fn no_broken_link_report_endpoints() {
    let s = Server::start().await;
    let post = s
        .http
        .post(format!("{}/api/link-reports", s.base))
        .json(&serde_json::json!({ "frn": "900001", "url": "https://acme-wealth.example" }))
        .send()
        .await
        .unwrap();
    assert!(post.status().is_client_error(), "{}", post.status());
    assert_eq!(s.get("/api/link-reports.csv").await.status(), 404);
    assert!(!s.db.with_file_name("link-reports.csv").exists());
}

// ---------- Obsidian status ----------

fn exec(db: &Path, sql: &str) {
    Connection::open(db).unwrap().execute_batch(sql).unwrap();
}

/// The best prospects' FRNs (all pages) and rules.
async fn prospects(s: &Server) -> (Vec<String>, Value, Value) {
    let v = s.json("/api/overview").await;
    let bp = &v["best_prospects"];
    let list = s.json("/api/search?prospects=true&page_size=200").await;
    assert_eq!(list["total"], bp["count"]);
    (
        frns(&list, "results", "frn"),
        bp["rules"].clone(),
        bp["customers_excluded"].clone(),
    )
}

#[tokio::test]
async fn obsidian_status_stale_unknown_and_old_databases() {
    let s = Server::start().await;
    let (all, rules, excluded) = prospects(&s).await;
    assert!(!all.is_empty());
    assert_eq!(rules.as_array().unwrap().len(), 3);
    assert_eq!(excluded, false);
    let customer = all[0].clone();

    // A kept (stale) list: the customer leaves best prospects; meta says
    // as of when and why the update failed; the firm has its status.
    exec(
        &s.db,
        &format!(
            "INSERT INTO obsidian_status SELECT frn, 'NONE', 0, 0, NULL FROM firm;
             UPDATE obsidian_status SET status = 'CUSTOMER', firm_count = 1,
               active_adviser_count = 3, first_signed_up = '2026-04-01' WHERE frn = '{customer}';
             INSERT OR REPLACE INTO build_stat VALUES ('onboarded_state', 'stale'),
               ('onboarded_stale', 1), ('onboarded_fetched_at', '2026-12-01T09:00:00Z'),
               ('onboarded_error', 'couldn''t load the onboarded list: not authorised (Metabase refused the API key; check METABASE_API_KEY)');"
        ),
    );
    let (kept, rules, excluded) = prospects(&s).await;
    assert_eq!(kept.len(), all.len() - 1);
    assert!(!kept.contains(&customer));
    assert_eq!(rules[3], "Not an Obsidian customer and not signing up");
    assert_eq!(excluded, true);
    let m = s.json("/api/meta").await["obsidian"].clone();
    assert_eq!(m["state"], "stale");
    assert_eq!(m["as_of"], "2026-12-01T09:00:00Z");
    assert_eq!(
        m["error"],
        "not authorised (Metabase refused the API key; check METABASE_API_KEY)"
    );
    let f = s.json(&format!("/api/firms/{customer}")).await;
    let o = &f["obsidian"];
    assert_eq!(
        (
            &o["status"],
            &o["firm_count"],
            &o["active_adviser_count"],
            &o["first_signed_up"]
        ),
        (
            &serde_json::json!("CUSTOMER"),
            &serde_json::json!(1),
            &serde_json::json!(3),
            &serde_json::json!("2026-04-01")
        )
    );

    // First build that couldn't load the list: every firm UNKNOWN, which
    // isn't "not a customer", so nobody is left out.
    exec(
        &s.db,
        "UPDATE obsidian_status SET status = 'UNKNOWN', firm_count = 0,
           active_adviser_count = 0, first_signed_up = NULL;
         DELETE FROM build_stat WHERE key = 'onboarded_fetched_at';
         INSERT OR REPLACE INTO build_stat VALUES ('onboarded_state', 'unknown'), ('onboarded_stale', 0);",
    );
    let (unknown, rules, excluded) = prospects(&s).await;
    assert_eq!(unknown, all);
    assert_eq!(rules.as_array().unwrap().len(), 3);
    assert_eq!(excluded, false);
    let m = s.json("/api/meta").await["obsidian"].clone();
    assert_eq!(m["state"], "unknown");
    assert_eq!(m["as_of"], Value::Null);
    assert_eq!(
        s.json(&format!("/api/firms/{customer}")).await["obsidian"]["status"],
        "UNKNOWN"
    );

    // A database built before the status existed still serves.
    exec(
        &s.db,
        "DROP TABLE obsidian_status; DROP TABLE obsidian_unmatched;
         DELETE FROM build_stat WHERE key LIKE 'onboarded%';",
    );
    let (old, _, excluded) = prospects(&s).await;
    assert_eq!(old, all);
    assert_eq!(excluded, false);
    assert_eq!(s.json("/api/meta").await["obsidian"]["state"], "off");
    assert_eq!(
        s.json(&format!("/api/firms/{customer}")).await["obsidian"],
        Value::Null
    );
}

/// Fixture statuses: network 900002 and two firms are customers (900001
/// and its AR 900006, both with more FCA advisers than on Obsidian), one
/// former customer, one signing up; everyone else NONE.
fn set_statuses(db: &Path) {
    exec(
        db,
        "DELETE FROM obsidian_status;
         INSERT INTO obsidian_status SELECT frn, 'NONE', 0, 0, NULL FROM firm;
         UPDATE obsidian_status SET status = 'CUSTOMER', firm_count = 1, active_adviser_count = 1,
           first_signed_up = '2026-03-14' WHERE frn = '900002';
         UPDATE obsidian_status SET status = 'CUSTOMER', firm_count = 1, active_adviser_count = 5,
           first_signed_up = '2026-04-01' WHERE frn = '900001';
         UPDATE obsidian_status SET status = 'CUSTOMER', firm_count = 2, active_adviser_count = 2,
           first_signed_up = '2026-05-01' WHERE frn = '900006';
         UPDATE obsidian_status SET status = 'FORMER', firm_count = 1 WHERE frn = '900008';
         UPDATE obsidian_status SET status = 'SIGNING_UP', firm_count = 1 WHERE frn = '900009';
         UPDATE firm SET client_facing_count = 8 WHERE frn = '900001';
         UPDATE firm SET client_facing_count = 9 WHERE frn = '900006';
         INSERT INTO obsidian_unmatched VALUES ('9800001', 'CUSTOMER', 1, 3, '2026-07-01');
         INSERT OR REPLACE INTO build_stat VALUES ('onboarded_state', 'ok'),
           ('onboarded_source', 'mock (x.json)'), ('onboarded_fetched_at', '2026-12-10T09:00:00Z'),
           ('onboarded_is_mock', 1);",
    );
}

async fn total(s: &Server, q: &str) -> Value {
    s.json(&format!("/api/search?{q}&page_size=1")).await["total"].clone()
}

#[tokio::test]
async fn obsidian_filter_facet_and_exports() {
    let s = Server::start().await;
    set_statuses(&s.db);
    let counts = s.json("/api/filters").await["counts"]["obsidian"].clone();
    assert_eq!(
        counts,
        serde_json::json!({ "customer": 3, "signing_up": 1, "former": 1, "none": 9 })
    );
    // The facet's counts are what the filter gives; they add up to all firms.
    for (v, n) in counts.as_object().unwrap() {
        assert_eq!(total(&s, &format!("obsidian={v}")).await, *n, "{v}");
    }
    let sum: i64 = counts
        .as_object()
        .unwrap()
        .values()
        .map(|v| v.as_i64().unwrap())
        .sum();
    assert_eq!(total(&s, "").await, sum);
    assert_eq!(total(&s, "obsidian=customer,former").await, 4);
    assert_eq!(s.get("/api/search?obsidian=maybe").await.status(), 400);
    assert_eq!(s.get("/api/search?near=x'y").await.status(), 400);

    // Map rings and export columns.
    let map = s.json("/api/map").await;
    let ring = |frn: &str| {
        map["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["properties"]["frn"] == frn)
            .unwrap()["properties"]["obsidian"]
            .clone()
    };
    assert_eq!(ring("900001"), "customer");
    assert_eq!(ring("900008"), "former");
    assert_eq!(ring("900003"), Value::Null);
    let rows = s.csv("/api/export.csv?obsidian=customer").await;
    let col = |name: &str| api::EXPORT_COLUMNS.iter().position(|c| *c == name).unwrap();
    assert_eq!(rows.len(), 3);
    let r = rows.iter().find(|r| r[0] == "900006").unwrap();
    assert_eq!(
        (
            &r[col("obsidian_status")][..],
            &r[col("obsidian_active_advisers")][..],
            &r[col("obsidian_since")][..]
        ),
        ("CUSTOMER", "2", "2026-05-01")
    );
}

#[tokio::test]
async fn customers_never_in_best_prospects_and_win_back_expand_lists() {
    let s = Server::start().await;
    let before: Vec<String> = frns(
        &s.json("/api/search?prospects=true&page_size=200").await,
        "results",
        "frn",
    );
    set_statuses(&s.db);
    let o = s.json("/api/overview").await;
    // Best prospects: no customer or firm signing up, here or in the list.
    for kind in ["customer", "signing_up"] {
        assert_eq!(
            s.json(&format!(
                "/api/search?prospects=true&obsidian={kind}&page_size=1"
            ))
            .await["total"],
            0,
            "{kind}"
        );
    }
    let best = frns(
        &s.json("/api/search?prospects=true&page_size=200").await,
        "results",
        "frn",
    );
    assert!(
        best.iter()
            .all(|f| !["900001", "900002", "900006", "900009"].contains(&f.as_str()))
    );
    assert!(best.len() <= before.len());
    assert_eq!(o["best_prospects"]["count"], best.len() as i64);
    assert_eq!(o["best_prospects"]["customers_excluded"], true);

    // Win back: former customers.
    assert_eq!(o["win_back"]["count"], 1);
    assert_eq!(o["win_back"]["top"][0]["frn"], "900008");
    assert_eq!(
        o["win_back"]["filter"],
        serde_json::json!({ "prospects": "winback" })
    );
    // Expand: customers with more FCA advisers than on Obsidian, biggest gap first.
    let e = &o["expand"];
    let top: Vec<(String, i64, i64)> = e["top"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["frn"].as_str().unwrap().to_string(),
                t["obsidian_advisers"].as_i64().unwrap(),
                t["gap"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        top,
        [("900006".to_string(), 2, 7), ("900001".to_string(), 5, 3)]
    );
    assert_eq!(
        s.json("/api/search?prospects=expand&page_size=1").await["total"],
        2
    );
    let paged = s.json("/api/prospects?kind=expand&page=1").await;
    assert_eq!(paged["top"], e["top"]);
    assert_eq!(s.get("/api/prospects?kind=bogus").await.status(), 400);
}

#[tokio::test]
async fn obsidian_overview_coverage_adds_up() {
    let s = Server::start().await;
    set_statuses(&s.db);
    for q in ["", "region=London", "type=Appointed%20Representative"] {
        let v = s.json(&format!("/api/overview?{q}")).await;
        let ob = &v["obsidian"];
        let total = v["total"].as_i64().unwrap();
        let sum = |list: &str, key: &str| -> i64 {
            ob[list]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r[key].as_i64().unwrap())
                .sum()
        };
        assert_eq!(ob["firms"], total, "{q}");
        assert_eq!(sum("by_status", "count"), total, "{q}");
        // Every firm is in one region row (no region included).
        assert_eq!(sum("coverage_by_region", "firms"), total, "{q}");
        assert_eq!(
            sum("coverage_by_region", "customers"),
            ob["customers"].as_i64().unwrap(),
            "{q}"
        );
        let customers = s
            .json(&format!("/api/search?{q}&obsidian=customer&page_size=1"))
            .await["total"]
            .clone();
        assert_eq!(ob["customers"], customers, "{q}");
        // Largest white space (firms that aren't customers) first.
        let space: Vec<i64> = ob["coverage_by_region"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| !r["region"].is_null())
            .map(|r| r["firms"].as_i64().unwrap() - r["customers"].as_i64().unwrap())
            .collect();
        assert!(space.windows(2).all(|w| w[0] >= w[1]), "{q}: {space:?}");
    }
    let ob = s.json("/api/overview").await["obsidian"].clone();
    assert_eq!(ob["available"], true);
    assert_eq!(ob["unmatched"], 1);
    let net = &ob["coverage_by_network"][0];
    assert_eq!(
        (&net["network_frn"], &net["firms"], &net["customers"]),
        (
            &serde_json::json!("900002"),
            &serde_json::json!(2),
            &serde_json::json!(1)
        )
    );
    let m = s.json("/api/meta").await["obsidian"].clone();
    assert_eq!(
        (&m["source"], &m["as_of"]),
        (
            &serde_json::json!("mock"),
            &serde_json::json!("2026-12-10T09:00:00Z")
        )
    );
}

#[tokio::test]
async fn firm_page_obsidian_strip_and_proof_lines() {
    let s = Server::start().await;
    set_statuses(&s.db);
    // An AR of a customer network: the network's status and its coverage.
    let o = s.json("/api/firms/900003").await["obsidian"].clone();
    assert_eq!(o["status"], "NONE");
    assert_eq!(o["network"]["frn"], "900002");
    assert_eq!(o["network"]["status"], "CUSTOMER");
    let nc = &o["network_coverage"];
    assert_eq!(
        (nc["firms"].as_i64(), nc["customers"].as_i64()),
        (Some(2), Some(1))
    );
    assert_eq!(
        s.json("/api/search?network=900002&obsidian=customer&page_size=1")
            .await["total"],
        nc["customers"]
    );
    // Customers within 10 miles: 900006 is beside 900001 in London.
    let o = s.json("/api/firms/900001").await["obsidian"].clone();
    assert_eq!(o["nearby_customers"]["count"], 1);
    assert_eq!(
        s.json("/api/search?near=900001&obsidian=customer&page_size=10")
            .await["results"][0]["frn"],
        "900006"
    );
    // The near filter agrees with the nearby endpoint (all firms within 10 miles).
    let nearby = s.json("/api/firms/900001/nearby").await;
    let n = nearby["nearby"].as_array().unwrap().len() as i64;
    assert!(
        n > 0 && n < 5,
        "under the limit, so this is every nearby firm"
    );
    assert_eq!(
        s.json("/api/search?near=900001&page_size=1").await["total"],
        n
    );
    // Manchester and Liverpool are 30 miles apart: nothing near.
    assert_eq!(
        s.json("/api/search?near=900003&page_size=1").await["total"],
        0
    );
    // A network itself: no "network is a customer" line, coverage of its members.
    let o = s.json("/api/firms/900002").await["obsidian"].clone();
    assert_eq!(o["network"], Value::Null);
    assert_eq!(o["network_coverage"]["firms"], 2);
}

// ---- notifications ----

fn notifications_db(is_mock: bool) -> (TempDir, Connection) {
    let dir = TempDir::new("notify");
    let db = dir.0.join("market.sqlite");
    build_db(&db, &[]);
    let conn = Connection::open(&db).unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO build_stat (key, value) VALUES ('is_mock', ?1)",
        [is_mock as i64],
    )
    .unwrap();
    for (kind, date) in [
        ("adviser_left_customer", "2026-12-01"),
        ("team_move", "2026-12-10"),
        ("new_firm", "2026-11-20"),
        ("signup_stalled", "2026-12-05"),
    ] {
        conn.execute(
            "INSERT INTO notification (type, date, title, source, title_parts)
             VALUES (?1, ?2, 'x', 'Mock FCA data', '[{\"text\": \"x\"}]')",
            [kind, date],
        )
        .unwrap();
    }
    (dir, conn)
}

fn types_of(feed: &Value) -> Vec<String> {
    feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["type"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn person_level_notifications_follow_adviser_moves_enabled() {
    use super::notifications::feed;
    // Unset: on for a mock database...
    let (_d, conn) = notifications_db(true);
    let f = feed(&conn, None).unwrap();
    assert_eq!(f["moves_enabled"], true);
    assert_eq!(
        types_of(&f),
        [
            "team_move",
            "signup_stalled",
            "adviser_left_customer",
            "new_firm"
        ],
        "newest first"
    );
    assert_eq!(f["hidden"], 0);
    // ...and switched off explicitly.
    let f = feed(&conn, Some(false)).unwrap();
    assert_eq!(f["moves_enabled"], false);
    assert_eq!(types_of(&f), ["signup_stalled", "new_firm"]);
    assert_eq!(f["hidden"], 2);
    assert_eq!(f["moves_reason"], super::notifications::REASON_MOVES_OFF);

    // Unset: off for the real database, unless switched on.
    let (_d, conn) = notifications_db(false);
    let f = feed(&conn, None).unwrap();
    assert_eq!(f["moves_enabled"], false);
    assert_eq!(types_of(&f), ["signup_stalled", "new_firm"]);
    assert_eq!(feed(&conn, Some(true)).unwrap()["hidden"], 0);
}

#[test]
fn notifications_without_snapshots_say_why() {
    use super::notifications::{REASON_NO_SNAPSHOTS, feed};
    let (_d, conn) = notifications_db(false);
    let f = feed(&conn, None).unwrap();
    assert_eq!(f["snapshots"], Value::Null);
    assert_eq!(f["reason"], REASON_NO_SNAPSHOTS);
    assert_eq!(f["types"].as_array().unwrap().len(), 13);
    conn.execute_batch(
        "INSERT INTO build_stat (key, value) VALUES
           ('notify_previous_snapshot', '2026-11-10'), ('notify_latest_snapshot', '2026-12-10');",
    )
    .unwrap();
    let f = feed(&conn, None).unwrap();
    assert_eq!(f["snapshots"]["latest"], "2026-12-10");
    assert_eq!(f["reason"], Value::Null);
}

#[tokio::test]
async fn notifications_endpoint_and_event_filter() {
    let s = Server::start().await;
    let f: Value = s.get("/api/notifications").await.json().await.unwrap();
    assert_eq!(f["items"].as_array().unwrap().len(), 0);
    let r = s.get("/api/search?event=abc").await;
    assert_eq!(r.status(), 400);
    // An event with no firms around it: none listed.
    Connection::open(&s.db)
        .unwrap()
        .execute(
            "INSERT INTO event (event_id, name, date, latitude, longitude) VALUES (1, 'Sample', '2027-01-14', 0.0, 0.0)",
            [],
        )
        .unwrap();
    let r: Value = s.get("/api/search?event=1").await.json().await.unwrap();
    assert_eq!(r["total"], 0, "{r}");
}

// ---- check-ins ----

#[tokio::test]
async fn checkins_list_due_customers_only() {
    let s = Server::start().await;
    let conn = Connection::open(&s.db).unwrap();
    let frns: Vec<String> = conn
        .prepare("SELECT frn FROM firm WHERE is_network = 0 ORDER BY frn LIMIT 4")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    // A customer a year in 10 days ago, one 3 days from now, one 60 days
    // ago (not due), and a former customer at its anniversary (never due).
    for (frn, status, signed) in [
        (
            &frns[0],
            "CUSTOMER",
            "date('now', 'localtime', '-1 year', '-10 days')",
        ),
        (
            &frns[1],
            "CUSTOMER",
            "date('now', 'localtime', '-1 year', '+3 days')",
        ),
        (
            &frns[2],
            "CUSTOMER",
            "date('now', 'localtime', '-1 year', '-60 days')",
        ),
        (&frns[3], "FORMER", "date('now', 'localtime', '-1 year')"),
    ] {
        conn.execute(
            &format!(
                "INSERT OR REPLACE INTO obsidian_status (frn, status, firm_count, active_adviser_count, first_signed_up)
                 VALUES (?1, ?2, 1, 3, {signed})"
            ),
            [frn, status],
        )
        .unwrap();
    }
    conn.execute(
        "UPDATE firm SET client_facing_count = 12 WHERE frn = ?1",
        [&frns[0]],
    )
    .unwrap();
    let r: Value = s.get("/api/checkins").await.json().await.unwrap();
    assert_eq!(r["window_days"], 30);
    let got: Vec<(String, i64)> = r["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["frn"].as_str().unwrap().to_string(),
                i["days_until"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [(frns[0].clone(), -10), (frns[1].clone(), 3)],
        "by anniversary date"
    );
    let first = &r["items"][0];
    assert_eq!(first["adoption"], "3 of 12 advisers");
    assert_eq!(first["years"], 1);
    assert_eq!(first["months"], 12);
    // A wider window takes in the one 60 days ago; a narrower one drops it.
    let wide: Value = s.get("/api/checkins?window=90").await.json().await.unwrap();
    assert_eq!(wide["count"], 3);
    let narrow: Value = s.get("/api/checkins?window=5").await.json().await.unwrap();
    assert_eq!(narrow["count"], 1);
    assert_eq!(s.get("/api/checkins?window=0").await.status(), 400);
    assert_eq!(s.get("/api/checkins?window=x").await.status(), 400);
}

// ---- the Other service ----

#[tokio::test]
async fn other_service_is_hidden_but_kept() {
    let s = Server::start().await;
    let conn = Connection::open(&s.db).unwrap();
    let frns: Vec<String> = conn
        .prepare("SELECT frn FROM firm WHERE is_network = 0 ORDER BY frn LIMIT 2")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for frn in &frns {
        conn.execute(
            "INSERT OR IGNORE INTO firm_service (frn, service) VALUES (?1, 'OTHER')",
            [frn],
        )
        .unwrap();
    }
    // Not a Service option or count.
    let v = s.json("/api/filters").await;
    let options: Vec<&str> = v["service"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o.as_str().unwrap())
        .collect();
    assert!(
        !options.contains(&"OTHER") && !options.is_empty(),
        "{options:?}"
    );
    assert!(v["counts"]["service"].get("OTHER").is_none());
    // An old link's service=OTHER is ignored (any case), alone or with others.
    let all = s.json("/api/search").await["total"].clone();
    for q in ["service=OTHER", "service=other", "service=%20OTHER%20"] {
        assert_eq!(
            s.json(&format!("/api/search?{q}")).await["total"],
            all,
            "{q}"
        );
    }
    let adv = s.json("/api/search?service=ADVISORY").await["total"].clone();
    assert_eq!(
        s.json("/api/search?service=ADVISORY&service=OTHER").await["total"],
        adv
    );
    assert_eq!(s.get("/api/export.csv?service=OTHER").await.status(), 200);
    // Kept in the data: the firm page's data still lists it (the page hides it).
    let firm = s.json(&format!("/api/firms/{}", frns[0])).await;
    assert!(
        firm["services"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "OTHER")
    );
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM firm_service WHERE service = 'OTHER'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 2);
}
