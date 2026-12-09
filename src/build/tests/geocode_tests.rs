//! Geocoding tests against a wiremock stand-in for postcodes.io.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use wiremock::matchers::{any, method, path, path_regex, query_param};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::super::geocode::*;
use super::{one, sample_db, temp_dir};

/// postcodes.io's answer for each fixture postcode (None = not found).
fn lookup(pc: &str) -> Option<Value> {
    let (lat, lng, region, country) = match pc {
        "ZZ1 1AA" => (51.5, -0.12, json!("London"), "England"),
        // Empty region: country is used for Scotland/Wales/NI only.
        "ZZ2 2BB" => (55.95, -3.19, Value::Null, "Scotland"),
        "ZZ6 6FF" => (54.15, -4.48, Value::Null, "Isle of Man"),
        "ZZ3 3CC" | "ZZ4 4DD" => return None,
        // 900011's second listed postcode: ~780 km from its first (ZZ11 1LL).
        "ZZ99 9ZZ" => (57.0, -2.0, json!("Scotland"), "Scotland"),
        _ => (50.0, -4.0, json!("South West"), "England"),
    };
    // District: blank for the Isle of Man, as postcodes.io gives none there.
    let (district, code) = match pc {
        "ZZ1 1AA" => (json!("Westminster"), json!("E09000033")),
        "ZZ2 2BB" => (json!("City of Edinburgh"), json!("S12000036")),
        "ZZ6 6FF" => (Value::Null, Value::Null),
        _ => (json!("Cornwall"), json!("E06000052")),
    };
    Some(json!({
        "postcode": pc, "latitude": lat, "longitude": lng,
        "region": region, "country": country,
        "admin_district": district, "codes": { "admin_district": code },
    }))
}

struct BulkResponder;

impl Respond for BulkResponder {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let body: Value = serde_json::from_slice(&req.body).unwrap();
        let queries = body["postcodes"].as_array().unwrap();
        assert!(queries.len() <= BULK_LIMIT, "bulk request over 100");
        let result: Vec<Value> = queries
            .iter()
            .map(|q| {
                let q = q.as_str().unwrap();
                json!({ "query": q, "result": lookup(q) })
            })
            .collect();
        ResponseTemplate::new(200).set_body_json(json!({ "status": 200, "result": result }))
    }
}

async fn postcodes_io_mock() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/postcodes"))
        .respond_with(BulkResponder)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/terminated_postcodes/ZZ3(%20| )3CC$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": 200,
            "result": { "postcode": "ZZ3 3CC", "year_terminated": 2010,
                        "month_terminated": 6, "latitude": 53.0, "longitude": -2.0 }
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path_regex(r"^/terminated_postcodes/ZZ4(%20| )4DD$"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "status": 404, "error": "Terminated postcode not found"
        })))
        .expect(1)
        .mount(&server)
        .await;
    // Nearest live postcode to terminated ZZ3 3CC, for its region.
    Mock::given(method("GET"))
        .and(path("/postcodes"))
        .and(query_param("lat", "53"))
        .and(query_param("lon", "-2"))
        .and(query_param("limit", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": 200,
            "result": [{ "postcode": "ZZ3 9XX", "region": "North West",
                         "country": "England", "distance": 120.5,
                         "admin_district": "Cheshire East",
                         "codes": { "admin_district": "E06000049" } }]
        })))
        .expect(1)
        .mount(&server)
        .await;
    server
}

#[test]
fn normalise_postcode_rules() {
    assert_eq!(normalise_postcode("sw1a1aa"), Some("SW1A 1AA".into()));
    assert_eq!(normalise_postcode(" sw1a   1aa "), Some("SW1A 1AA".into()));
    assert_eq!(normalise_postcode("M1 1AE"), Some("M1 1AE".into()));
    assert_eq!(normalise_postcode("  "), None);
    // Too short to split: uppercased, left as is.
    assert_eq!(normalise_postcode("n/a"), Some("N/A".into()));
}

#[test]
fn plausible_postcodes() {
    for ok in ["M1 1AE", "SW1A 1AA", "EC1A 1BB", "ZZ10 1KK"] {
        assert!(is_plausible_postcode(ok), "{ok}");
    }
    for bad in ["N/A", "LONDON", "12345", "SW1A 1A1", "ABCDEFGH"] {
        assert!(!is_plausible_postcode(bad), "{bad}");
    }
}

#[test]
fn haversine_known_distance() {
    // London to Paris, about 344 km.
    let km = haversine_km(51.5074, -0.1278, 48.8566, 2.3522);
    assert!((km - 343.5).abs() < 1.0, "{km}");
    assert!(haversine_km(51.5, -0.12, 51.5, -0.12) < 1e-9);
}

#[tokio::test]
async fn geocodes_caches_and_never_looks_up_twice() {
    let dir = temp_dir("geo-online");
    let raw = dir.join("raw.sqlite");

    // First build: 9 distinct valid firm postcodes (900007's "TBC" fails the
    // format check) plus 900011's second listed postcode; one bulk request,
    // two terminated checks, one nearest lookup.
    let server = postcodes_io_mock().await;
    let (conn, _) = sample_db();
    let geocoder = Geocoder::new(&server.uri()).unwrap();
    let s = geocode(&conn, &raw, Some(&geocoder)).await.unwrap();
    server.verify().await;

    assert_eq!(s.cache.postcodes, 10);
    assert_eq!(s.cache.looked_up, 10);
    assert_eq!((s.cache.bulk_requests, s.cache.terminated_requests), (1, 2));
    assert_eq!((s.nearest.locations, s.nearest.requests), (1, 1));
    assert_eq!(s.placed, 8);
    assert_eq!((s.placed_terminated, s.terminated_with_region), (1, 1));
    assert_eq!((s.no_postcode, s.not_found, s.invalid_postcode), (1, 1, 1));
    // 900001 matches, 900002 is ~440 km off, 900003 (terminated) matches.
    assert_eq!((s.seed_compared, s.seed_over_1km), (3, 1));
    assert_eq!(s.seed_bands, [2, 0, 0, 0, 1]);
    let far: Vec<&str> = s.seed_largest.iter().map(|f| f.frn.as_str()).collect();
    assert_eq!(far, vec!["900002", "900001", "900003"]);
    assert_eq!(s.seed_largest[0].postcode.as_deref(), Some("ZZ2 2BB"));

    // 900011 lists ZZ11 1LL and ZZ99 9ZZ, ~780 km apart.
    assert_eq!(
        (s.multi_checked, s.multi_unchecked, s.postcodes_far_apart),
        (1, 0, 1)
    );
    let detail: String = one(
        &conn,
        "SELECT detail FROM data_issue WHERE frn = '900011' AND issue = 'postcodes_far_apart'",
    );
    assert!(detail.ends_with(" km (ZZ11 1LL to ZZ99 9ZZ)"), "{detail}");
    let km: f64 = detail.split(' ').next().unwrap().parse().unwrap();
    assert!((km - 780.0).abs() < 20.0, "{detail}");
    let far_stat: i64 = one(
        &conn,
        "SELECT value FROM build_stat WHERE key = 'postcodes_far_apart'",
    );
    assert_eq!(far_stat, 1);
    // The firm is still placed at its first postcode.
    let placed_at: f64 = one(&conn, "SELECT latitude FROM firm WHERE frn = '900011'");
    assert_eq!(placed_at, 50.0);
    assert!((s.seed_largest[0].km - 440.0).abs() < 10.0);

    // The lowercase fixture postcode was normalised before lookup.
    let pc: String = one(&conn, "SELECT postcode FROM firm WHERE frn = '900003'");
    assert_eq!(pc, "ZZ3 3CC");

    let region = |frn: &str| -> Option<String> {
        one(
            &conn,
            &format!("SELECT region FROM firm WHERE frn = '{frn}'"),
        )
    };
    assert_eq!(region("900001").as_deref(), Some("London"));
    assert_eq!(region("900002").as_deref(), Some("Scotland"));
    assert_eq!(region("900008").as_deref(), Some("South West"));
    assert_eq!(region("900006"), None); // Isle of Man: no region, no fallback
    // Terminated: region from the nearest live postcode.
    assert_eq!(region("900003").as_deref(), Some("North West"));

    // District name and ONS code from the cached postcodes.io result; the
    // terminated postcode takes the nearest live postcode's.
    let district = |frn: &str| -> (Option<String>, Option<String>) {
        conn.query_row(
            "SELECT district, district_code FROM firm WHERE frn = ?1",
            [frn],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    };
    let some = |a: &str, b: &str| (Some(a.to_string()), Some(b.to_string()));
    assert_eq!(district("900001"), some("Westminster", "E09000033"));
    assert_eq!(district("900002"), some("City of Edinburgh", "S12000036"));
    assert_eq!(district("900008"), some("Cornwall", "E06000052"));
    assert_eq!(district("900003"), some("Cheshire East", "E06000049"));
    assert_eq!(district("900006"), (None, None)); // Isle of Man
    // Unplaced firms have none.
    let unplaced_with_district: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm WHERE has_location = 0 AND district IS NOT NULL",
    );
    assert_eq!(unplaced_with_district, 0);

    let src: String = one(
        &conn,
        "SELECT location_source FROM firm WHERE frn = '900003'",
    );
    assert_eq!(src, LOCATION_TERMINATED);
    let unplaced: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm WHERE source = 'gtm_seed' AND has_location = 0",
    );
    assert_eq!(unplaced, 3);
    let issue: String = one(
        &conn,
        "SELECT frn FROM data_issue WHERE issue = 'seed_location_over_1km'",
    );
    assert_eq!(issue, "900002");
    let stat: i64 = one(
        &conn,
        "SELECT value FROM build_stat WHERE key = 'seed_coords_over_1km'",
    );
    assert_eq!(stat, 1);
    let bands: Vec<(String, i64)> = conn
        .prepare("SELECT key, value FROM build_stat WHERE key LIKE 'seed_dist_%' ORDER BY key")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        bands,
        vec![
            ("seed_dist_0_1km".into(), 2),
            ("seed_dist_1_5km".into(), 0),
            ("seed_dist_20_100km".into(), 0),
            ("seed_dist_5_20km".into(), 0),
            ("seed_dist_over_100km".into(), 1),
        ]
    );

    let cache = open_cache(&raw).unwrap();
    let statuses: Vec<(String, i64)> = cache
        .prepare("SELECT status, COUNT(*) FROM postcode_cache GROUP BY 1 ORDER BY 1")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        statuses,
        vec![
            ("found".into(), 8),
            ("not_found".into(), 1),
            ("terminated".into(), 1)
        ]
    );
    let nearest: (String, String) = cache
        .query_row(
            "SELECT status, region FROM nearest_postcode_cache WHERE latitude = 53.0",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(nearest, ("found".into(), "North West".into()));
    drop(cache);

    // Rebuild: everything (found, terminated and not found) comes from the cache.
    let quiet = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&quiet)
        .await;
    let (conn2, _) = sample_db();
    let geocoder2 = Geocoder::new(&quiet.uri()).unwrap();
    let s2 = geocode(&conn2, &raw, Some(&geocoder2)).await.unwrap();
    quiet.verify().await;
    assert_eq!((s2.cache.from_cache, s2.cache.looked_up), (10, 0));
    assert_eq!((s2.multi_checked, s2.postcodes_far_apart), (1, 1));
    assert_eq!((s2.nearest.from_cache, s2.nearest.requests), (1, 0));
    assert_eq!(
        (s2.placed, s2.not_found, s2.terminated_with_region),
        (8, 1, 1)
    );

    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn offline_uses_cache_only() {
    let dir = temp_dir("geo-offline");
    let raw = dir.join("raw.sqlite");

    let (conn, _) = sample_db();
    let s = geocode(&conn, &raw, None).await.unwrap();
    assert!(s.offline);
    assert_eq!((s.placed, s.not_in_cache, s.no_postcode), (0, 9, 1));
    // Nothing cached: the multiple-postcode field can't be compared.
    assert_eq!(
        (s.multi_checked, s.multi_unchecked, s.postcodes_far_apart),
        (0, 1, 0)
    );

    // One cached postcode: just that firm gets placed.
    let cache = open_cache(&raw).unwrap();
    cache
        .execute(
            "INSERT INTO postcode_cache (postcode, status, latitude, longitude, region, country,
                                         fetched_at)
             VALUES ('ZZ1 1AA', 'found', 51.5, -0.12, 'London', 'England', 'now')",
            [],
        )
        .unwrap();
    drop(cache);
    let (conn2, _) = sample_db();
    let s2 = geocode(&conn2, &raw, None).await.unwrap();
    assert_eq!((s2.placed, s2.not_in_cache, s2.cache.from_cache), (1, 8, 1));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn bulk_requests_hold_at_most_100() {
    let dir = temp_dir("geo-batch");
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/postcodes"))
        .respond_with(BulkResponder)
        .expect(3)
        .mount(&server)
        .await;
    let postcodes: BTreeSet<String> = (0..250)
        .map(|i| format!("ZZ{} {}AA", i / 10 + 1, i % 10))
        .collect();
    assert_eq!(postcodes.len(), 250);

    let cache = open_cache(&dir.join("raw.sqlite")).unwrap();
    let geocoder = Geocoder::new(&server.uri()).unwrap();
    let stats = fill_cache(&cache, &postcodes, Some(&geocoder))
        .await
        .unwrap();
    server.verify().await;
    assert_eq!(stats.bulk_requests, 3);
    let cached: i64 = cache
        .query_row("SELECT COUNT(*) FROM postcode_cache", [], |r| r.get(0))
        .unwrap();
    assert_eq!(cached, 250);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn retries_after_429() {
    let dir = temp_dir("geo-retry");
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/postcodes"))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .with_priority(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/postcodes"))
        .respond_with(BulkResponder)
        .with_priority(2)
        .expect(1)
        .mount(&server)
        .await;

    let cache = open_cache(&dir.join("raw.sqlite")).unwrap();
    let geocoder = Geocoder::new(&server.uri()).unwrap();
    let postcodes = BTreeSet::from(["ZZ1 1AA".to_string()]);
    let stats = fill_cache(&cache, &postcodes, Some(&geocoder))
        .await
        .unwrap();
    server.verify().await;
    assert_eq!(stats.bulk_requests, 1);
    assert_eq!(
        geocoder.requests.load(std::sync::atomic::Ordering::Relaxed),
        2
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pick_postcode_uses_first_valid_part() {
    let pick = |raw| {
        let p = pick_postcode(raw);
        (p.postcode, p.several)
    };
    assert_eq!(pick("ab12cd;EF3 4GH"), (Some("AB1 2CD".into()), true));
    // Separators: ; / , with surrounding spaces; invalid first part skipped.
    assert_eq!(
        pick("n/a, M1 1AE / SW1A 1AA"),
        (Some("M1 1AE".into()), true)
    );
    // A single postcode is just normalised.
    assert_eq!(pick("sw1a 1aa"), (Some("SW1A 1AA".into()), false));
    // No valid part: whole field normalised, not flagged.
    assert_eq!(pick("N/A"), (Some("N/A".into()), false));
    assert_eq!(pick(" ; "), (None, false));
}

#[test]
fn distance_band_edges() {
    let bands: Vec<usize> = [0.0, 1.0, 1.01, 5.0, 5.5, 20.0, 20.1, 100.0, 100.1, 900.0]
        .into_iter()
        .map(distance_band)
        .collect();
    assert_eq!(bands, vec![0, 0, 1, 1, 2, 2, 3, 3, 4, 4]);
}

#[test]
fn listed_postcodes_keeps_every_plausible_part() {
    assert_eq!(
        listed_postcodes("zz111ll; ZZ99 9ZZ"),
        vec!["ZZ11 1LL", "ZZ99 9ZZ"]
    );
    assert_eq!(
        listed_postcodes("SW1A 1AA / sw1a1aa, TBC, EC2V 7HH"),
        vec!["SW1A 1AA", "EC2V 7HH"]
    );
    assert!(listed_postcodes(" ; ").is_empty());
}

#[test]
fn max_pairwise_distance() {
    assert_eq!(max_pairwise_km(&[]), None);
    assert_eq!(max_pairwise_km(&[(51.5, -0.12)]), None);
    // London, Birmingham (~160 km), Manchester (~260 km from London).
    let pts = [(51.5074, -0.1278), (52.4862, -1.8904), (53.4808, -2.2426)];
    let (km, i, j) = max_pairwise_km(&pts).unwrap();
    assert_eq!((i, j), (0, 2));
    assert!((km - 262.0).abs() < 5.0, "{km}");
    // Two postcodes a few km apart stay under the 50 km threshold.
    let (near, _, _) = max_pairwise_km(&[(51.5074, -0.1278), (51.52, -0.1)]).unwrap();
    assert!(near < POSTCODES_FAR_APART_KM);
}

#[tokio::test]
async fn multi_postcode_firm_placed_at_first_found_postcode() {
    let dir = temp_dir("geo-repick");
    let raw = dir.join("raw.sqlite");
    // 900011 lists ZZ4 4DD (unknown to postcodes.io) then ZZ99 9ZZ (found).
    let (conn, _) = sample_db();
    conn.execute_batch(
        "UPDATE data_issue SET detail = 'zz44dd; ZZ99 9ZZ'
           WHERE frn = '900011' AND issue = 'multiple_postcodes';
         UPDATE firm SET postcode = 'ZZ4 4DD' WHERE frn = '900011';
         UPDATE firm_contact SET postcode = 'ZZ4 4DD' WHERE frn = '900011';",
    )
    .unwrap();

    // Offline with an empty cache: nothing to go on, nothing changes.
    let s = geocode(&conn, &raw, None).await.unwrap();
    assert_eq!(s.multi_repicked, 0);
    let pc: String = one(&conn, "SELECT postcode FROM firm WHERE frn = '900011'");
    assert_eq!(pc, "ZZ4 4DD");

    let server = postcodes_io_mock().await;
    let geocoder = Geocoder::new(&server.uri()).unwrap();
    let s = geocode(&conn, &raw, Some(&geocoder)).await.unwrap();
    server.verify().await;
    assert_eq!(s.multi_repicked, 1);
    // Only one placeable postcode: nothing to compare.
    assert_eq!(
        (s.multi_checked, s.multi_unchecked, s.postcodes_far_apart),
        (0, 1, 0)
    );

    let row: (String, String, f64, f64, bool) = conn
        .query_row(
            "SELECT f.postcode, c.postcode, f.latitude, f.longitude, f.has_location
             FROM firm f JOIN firm_contact c ON c.frn = f.frn WHERE f.frn = '900011'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(
        row,
        ("ZZ99 9ZZ".into(), "ZZ99 9ZZ".into(), 57.0, -2.0, true)
    );
    let region: String = one(&conn, "SELECT region FROM firm WHERE frn = '900011'");
    assert_eq!(region, "Scotland");
    let stat: i64 = one(
        &conn,
        "SELECT value FROM build_stat WHERE key = 'multi_postcode_repicked'",
    );
    assert_eq!(stat, 1);
    // The original field is still recorded.
    let field: String = one(
        &conn,
        "SELECT detail FROM data_issue WHERE frn = '900011' AND issue = 'multiple_postcodes'",
    );
    assert_eq!(field, "zz44dd; ZZ99 9ZZ");
    std::fs::remove_dir_all(&dir).unwrap();
}
