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
        let listener = tokio::net::TcpListener::bind(std::net::SocketAddr::from((HOST, 0)))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let app = router(db.clone(), static_dir);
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
    assert_eq!(hit["active"], true);
    assert_eq!(hit["match"], "word");

    // FRN search; stubs show the unknown label and count as active.
    let v = s.json("/api/search?q=999999").await;
    let hit = &v["results"][0];
    assert_eq!(hit["match"], "frn");
    assert_eq!(hit["status"], "Unknown (not in seed)");
    assert_eq!(hit["is_active"], Value::Null);
    assert_eq!(hit["active"], true);
    assert_eq!(hit["active_state"], "unknown");
}

#[tokio::test]
async fn search_applies_filters() {
    let s = Server::start().await;
    // "ltd" matches many; the network filter keeps Testnet's members only.
    let v = s.json("/api/search?q=ltd&network=900002").await;
    assert_eq!(frns(&v, "results", "frn"), vec!["900003"]);
    // Closed firm hidden by default, shown with active_only=false.
    assert_eq!(s.json("/api/search?q=dormant").await["total"], 0);
    let v = s.json("/api/search?q=dormant&active_only=false").await;
    assert_eq!(v["results"][0]["active_state"], "closed");
}

#[tokio::test]
async fn search_pages_default_to_50_and_browse_without_query() {
    let s = Server::start().await;
    // 14 firms, 2 of them out of scope (hidden unless included).
    let v = s.json("/api/search?active_only=false").await;
    assert_eq!(v["total"], 12);
    let all = s
        .json("/api/search?active_only=false&include_out_of_scope=true")
        .await;
    assert_eq!(all["total"], 14);
    let v = all;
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
        "active_only=false",
        "",
        "include_out_of_scope=true&active_only=false",
        "q=ltd&active_only=false",
        "q=advice",
        "region=London&region=North+West&active_only=false",
        "q=zzzz-no-match",
        "sort=name&active_only=false",
        "sort=-town&active_only=false",
        "sort=network",
        "q=ltd&sort=-network&active_only=false",
        "q=advice&sort=town",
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

    let all = s.json("/api/search?active_only=false&page_size=200").await;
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
        let hit = &s
            .json(&format!("/api/search?active_only=false&q={frn}"))
            .await["results"][0];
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
    for url in [
        "/api/search?active_only=false",
        "/api/search?active_only=false&include_out_of_scope=true&q=testnet",
    ] {
        let v = s.json(url).await;
        let hit = v["results"][0].as_object().unwrap();
        let mut keys: Vec<&str> = hit.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "active",
                "active_state",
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
        for base in ["active_only=false", "q=ltd&active_only=false"] {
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
    for q in [
        "netwrok=1",
        "network=abc",
        "active_only=maybe",
        "has_location=2",
    ] {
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
    assert!(
        v["seed_estimates"]["note"]
            .as_str()
            .unwrap()
            .contains("Seed estimates")
    );
    assert_eq!(v["seed_estimates"]["employee_count_estimate"], "11-50");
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
    // 900002 (Testnet Partners, out of scope) is placed but hidden.
    assert_eq!(features.len(), PLACED.len() - 1);
    assert!(!features.iter().any(|f| f["properties"]["frn"] == "900002"));
    let all = s.json("/api/map?include_out_of_scope=true").await;
    assert_eq!(all["features"].as_array().unwrap().len(), PLACED.len());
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
    assert_eq!(p["employee_count_estimate"], 3);
    assert_eq!(p["region"], "North West");
    assert_eq!(p["district_code"], "E08000003");
    // Only the listed keys: nothing that reads as a client-facing count.
    let mut keys: Vec<_> = p.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "active",
            "active_state",
            "district_code",
            "employee_count_estimate",
            "frn",
            "is_active",
            "name",
            "network_frn",
            "region",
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
    assert!(
        v["status"]
            .as_array()
            .unwrap()
            .contains(&"Unknown (not in seed)".into())
    );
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
    assert_eq!(
        rows.len(),
        11,
        "14 firms minus the closed one and the two out of scope"
    );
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
    assert_eq!(r[col("employee_count_estimate_seed")], "25");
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
        "active_only=false",
        "network=900002",
        "network=900002,999001&network=999999",
        "region=London",
        "region=London&region=North%20West",
        "type=Appointed%20Representative",
        "status=Unknown%20(not%20in%20seed)",
        "status=Authorised",
        "service=Pensions",
        "service=Pensions&service=Mortgages&active_only=false",
        "has_location=true",
        "has_location=false",
        "type=Network&has_location=false&active_only=false",
        "include_out_of_scope=true",
        "include_out_of_scope=true&active_only=false&network=900002",
        "include_out_of_scope=false&service=Mortgages",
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
    assert_eq!(count(s.json("/api/overview").await), 11);
    assert_eq!(count(s.json("/api/overview?active_only=false").await), 12);
    assert_eq!(
        count(
            s.json("/api/overview?active_only=false&include_out_of_scope=true")
                .await
        ),
        14
    );
    assert_eq!(count(s.json("/api/overview?network=900002").await), 2);
    assert_eq!(
        count(
            s.json("/api/overview?status=Unknown%20(not%20in%20seed)")
                .await
        ),
        3
    );
    assert_eq!(count(s.json("/api/overview?has_location=true").await), 4);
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
    assert_eq!(s.json("/api/overview").await["total"], 11);
    // Rebuild without two firms (900011 already out of scope) and swap it
    // in, as `fca-map build` does.
    let tmp = s.db.with_extension("sqlite.tmp");
    build_db(&tmp, &["900001", "900011"]);
    fs::rename(&tmp, &s.db).unwrap();
    assert_eq!(s.json("/api/overview").await["total"], 10);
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
           WHERE frn = '900001';
         -- A text value starting with '-' in a numeric column stays as it is.
         UPDATE seed_extra SET employee_count_estimate = '-5' WHERE frn = '900001';",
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
    // Numbers are untouched: a negative longitude, the latitude, and the
    // numeric seed estimate column (even holding text).
    assert_eq!(r[col("longitude")], "-0.12");
    assert_eq!(r[col("latitude")], "51.5");
    assert_eq!(r[col("employee_count_estimate_seed")], "-5");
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
        "active_only=false",
        "region=London",
        "region=North+West&type=Appointed+Representative",
        "service=Mortgages&active_only=false",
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
        for key in ["network", "region", "type", "status", "service"] {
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
    // 900002 (West Midlands) is out of scope: hidden by default.
    let scoped = s.json("/api/areas?active_only=false").await;
    assert_eq!(
        scoped["regions"],
        serde_json::json!([
            { "name": "London", "count": 2 },
            { "name": "North West", "count": 2 },
        ])
    );
    let v = s
        .json("/api/areas?active_only=false&include_out_of_scope=true")
        .await;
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
    let london = s.json("/api/areas?active_only=false&region=London").await;
    assert_eq!(
        london["regions"],
        serde_json::json!([{ "name": "London", "count": 2 }])
    );
    assert_eq!(london["districts"].as_array().unwrap().len(), 1);

    // Region and district totals match the map's point count for any filter.
    for q in [
        "",
        "active_only=false",
        "type=Appointed+Representative",
        "region=North+West",
    ] {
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
    // Founded.
    assert!(n(&o["founded"]["known"]) <= total, "{filters}");
    assert_eq!(
        sum(&o["founded"]["by_decade"], "count"),
        n(&o["founded"]["known"]),
        "{filters}"
    );
    // Size, per measure: bands (with "Unknown") add up to the firm count.
    let size = &o["size"];
    assert_eq!(
        size["client_facing_available"], false,
        "no FCA counts yet: {filters}"
    );
    for m in ["headcount", "client_facing"] {
        let s = &size[m];
        assert_eq!(sum(&s["bands"], "count"), total, "{m} bands: {filters}");
        assert_eq!(
            sum(&s["by_region"], "firms"),
            total,
            "{m} by_region: {filters}"
        );
        assert_eq!(sum(&s["by_type"], "firms"), total, "{m} by_type: {filters}");
        assert_eq!(
            sum(&s["by_type"], "known"),
            n(&s["known"]),
            "{m} known: {filters}"
        );
        assert_eq!(
            sum(&s["bands_by_region"], "total"),
            total,
            "{m} bands_by_region: {filters}"
        );
        for r in s["bands_by_region"].as_array().unwrap() {
            let counts: i64 = r["counts"].as_array().unwrap().iter().map(n).sum();
            assert_eq!(counts, n(&r["total"]), "{m}: {filters}");
        }
        let unknown = s["bands"].as_array().unwrap().last().unwrap();
        assert_eq!(unknown["band"], "Unknown");
        assert_eq!(
            n(&unknown["count"]),
            total - n(&s["known"]),
            "{m}: {filters}"
        );
    }
    // No client-facing values: every client-facing firm is "Unknown".
    assert_eq!(n(&size["client_facing"]["known"]), 0, "{filters}");
    assert!(
        size["client_facing"]["by_network"]
            .as_array()
            .unwrap()
            .is_empty(),
        "{filters}"
    );
}

/// Scope: firms without advisory, retirement planning and investment are
/// hidden everywhere by default, shown with include_out_of_scope=true, and
/// still open directly with a note of what they lack.
#[tokio::test]
async fn out_of_scope_firms_are_hidden_by_default() {
    let s = Server::start().await;
    let hidden = ["900002", "900011"];
    let everywhere = |q: &str| {
        [
            format!("/api/search?active_only=false&page_size=200{q}"),
            format!("/api/map?active_only=false{q}"),
        ]
    };
    for url in everywhere("") {
        let body = s.json(&url).await.to_string();
        for frn in hidden {
            assert!(
                !body.contains(&format!("\"frn\":\"{frn}\"")),
                "{url} shows {frn}"
            );
        }
    }
    let export = s.csv("/api/export.csv?active_only=false").await;
    assert!(export.iter().all(|r| !hidden.contains(&r[0].as_str())));
    // Search text doesn't find them either, unless included.
    assert_eq!(
        s.json("/api/search?q=juniper&active_only=false").await["total"],
        0
    );
    assert_eq!(
        s.json("/api/search?q=juniper&active_only=false&include_out_of_scope=true")
            .await["total"],
        1
    );
    // Filter counts: the Mortgages service is only listed by out-of-scope 900002.
    let f = s.json("/api/filters?active_only=false").await;
    assert_eq!(f["counts"]["service"]["Mortgages"], Value::Null);
    let f = s
        .json("/api/filters?active_only=false&include_out_of_scope=true")
        .await;
    assert_eq!(f["counts"]["service"]["Mortgages"], 1);

    // The firm page still opens, flagged with what it lacks.
    let firm = s.json("/api/firms/900002").await;
    assert_eq!(firm["in_scope"], false);
    assert_eq!(
        firm["scope_missing"],
        serde_json::json!(["ADVISORY", "RETIREMENT_PLANNING", "INVESTMENT"])
    );
    let issue = firm["data_issues"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["issue"] == "out_of_scope_services")
        .unwrap();
    assert_eq!(issue["detail"], "Mortgages");
    let juniper = s.json("/api/firms/900011").await;
    assert_eq!(juniper["in_scope"], false);
    assert_eq!(
        juniper["data_issues"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["issue"] == "out_of_scope_services")
            .unwrap()["detail"],
        "(none)"
    );
    let acme = s.json("/api/firms/900001").await;
    assert_eq!(acme["in_scope"], true);
    assert_eq!(acme["scope_missing"], serde_json::json!([]));

    // Network stubs are always in scope (the seed lists no services for them).
    assert_eq!(s.json("/api/firms/999999").await["in_scope"], true);

    // An out-of-scope network keeps its in-scope members, and its member
    // counts leave out-of-scope members out.
    assert_eq!(firm["members"]["count"], 2);
    assert_eq!(firm["members"]["out_of_scope"], 0);
}
