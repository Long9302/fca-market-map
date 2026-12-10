use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::mock::{Config, MOCK_API_KEY, MOCK_CARD_ID, MockServer};
use super::*;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/onboarded")
        .join(name)
}

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let m: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    move |k| m.get(k).cloned()
}

/// No delay, for tests that aren't about it.
fn quick() -> Config {
    Config {
        delay_min: Duration::ZERO,
        delay_max: Duration::ZERO,
        ..Default::default()
    }
}

#[test]
fn source_from_env() {
    assert_eq!(Source::from_env(env(&[])).unwrap(), None);
    assert_eq!(
        Source::from_env(env(&[("ONBOARDED_SOURCE", " ")])).unwrap(),
        None
    );
    assert_eq!(
        Source::from_env(env(&[("ONBOARDED_SOURCE", "mock")])).unwrap(),
        Some(Source::Mock {
            file: DEFAULT_MOCK_FILE.into()
        })
    );
    assert_eq!(
        Source::from_env(env(&[
            ("ONBOARDED_SOURCE", "file"),
            ("ONBOARDED_FILE", "x.csv")
        ]))
        .unwrap(),
        Some(Source::File {
            path: "x.csv".into()
        })
    );
    let e = Source::from_env(env(&[("ONBOARDED_SOURCE", "file")])).unwrap_err();
    assert!(e.contains("ONBOARDED_FILE"), "{e}");
    let e = Source::from_env(env(&[
        ("ONBOARDED_SOURCE", "metabase"),
        ("METABASE_URL", "https://mb.example"),
        ("METABASE_CARD_ID", "7"),
    ]))
    .unwrap_err();
    assert!(e.contains("METABASE_API_KEY"), "{e}");
    assert!(Source::from_env(env(&[("ONBOARDED_SOURCE", "sheets")])).is_err());
}

#[test]
fn the_key_is_never_in_debug_or_label() {
    let s = Source::from_env(env(&[
        ("ONBOARDED_SOURCE", "metabase"),
        ("METABASE_URL", "https://mb.example"),
        ("METABASE_CARD_ID", "7"),
        ("METABASE_API_KEY", "secret-key-123"),
    ]))
    .unwrap()
    .unwrap();
    for text in [format!("{s:?}"), s.label()] {
        assert!(!text.contains("secret-key-123"), "{text}");
        assert!(!text.contains("mb.example"), "{text}");
    }
    assert_eq!(s.label(), "metabase (card 7)");
}

#[test]
fn json_and_csv_files_read_the_same() {
    let json = read_file(&fixture("onboarded-firms.json")).unwrap();
    let csv = read_file(&fixture("onboarded-firms.csv")).unwrap();
    assert_eq!(json.len(), 6);
    assert_eq!(json, csv);
    assert_eq!(json[0].frn, " 900002 ");
    assert_eq!(json[0].obsidian_status, "CUSTOMER");
    assert_eq!(json[0].firm_count, 2);
    assert_eq!(json[0].active_adviser_count, 4);
    assert_eq!(json[0].first_signed_up, "2026-03-14");
}

#[test]
fn frns_stay_text() {
    // A number is read as text; CSV keeps a leading zero.
    let rows = parse_json(
        br#"[{"frn": 195351, "obsidian_status": "CUSTOMER", "firm_count": 1,
              "active_adviser_count": 1, "first_signed_up": "2026-03-01"}]"#,
    )
    .unwrap();
    assert_eq!(rows[0].frn, "195351");
    let dir = std::env::temp_dir().join(format!("fca-map-onb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("list.csv");
    std::fs::write(
        &p,
        "first_signed_up,frn,obsidian_status,firm_count,active_adviser_count\n2026-03-01,012345,FORMER,1,0\n",
    )
    .unwrap();
    assert_eq!(read_file(&p).unwrap()[0].frn, "012345");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn bad_files_are_clear_errors() {
    let e = read_file(&fixture("missing.json")).unwrap_err();
    assert!(matches!(e, FetchError::File(_)), "{e:?}");
    assert!(
        e.to_string()
            .starts_with("couldn't load the onboarded list")
    );
    assert!(matches!(
        parse_json(br#"{"error": "x"}"#),
        Err(FetchError::Parse(_))
    ));
}

#[tokio::test]
async fn mock_serves_the_list_to_the_right_key_and_card() {
    let server = MockServer::start(&fixture("onboarded-firms.json"), quick())
        .await
        .unwrap();
    let rows = query(&server.url(), MOCK_CARD_ID, MOCK_API_KEY)
        .await
        .unwrap();
    assert_eq!(rows, read_file(&fixture("onboarded-firms.json")).unwrap());
    // A trailing slash on the base URL is fine.
    let rows2 = query(&format!("{}/", server.url()), MOCK_CARD_ID, MOCK_API_KEY)
        .await
        .unwrap();
    assert_eq!(rows, rows2);
    server.stop();
}

#[tokio::test]
async fn wrong_or_missing_key_is_401_unauthenticated() {
    let server = MockServer::start(&fixture("onboarded-firms.json"), quick())
        .await
        .unwrap();
    let e = query(&server.url(), MOCK_CARD_ID, "wrong")
        .await
        .unwrap_err();
    assert_eq!(e, FetchError::NotAuthorised);
    assert!(e.to_string().contains("not authorised"), "{e}");

    let url = format!("{}/api/card/{MOCK_CARD_ID}/query/json", server.url());
    let resp = reqwest::Client::new().post(&url).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), 401);
    assert_eq!(resp.text().await.unwrap(), "Unauthenticated");
    // The key is checked before the card.
    let e = query(&server.url(), "999", "wrong").await.unwrap_err();
    assert_eq!(e, FetchError::NotAuthorised);
    server.stop();
}

#[tokio::test]
async fn unknown_card_is_404() {
    let server = MockServer::start(&fixture("onboarded-firms.json"), quick())
        .await
        .unwrap();
    let e = query(&server.url(), "999", MOCK_API_KEY).await.unwrap_err();
    assert_eq!(e, FetchError::CardNotFound("999".into()));
    assert!(e.to_string().contains("card) 999 not found"), "{e}");
    // GET isn't routed.
    let url = format!("{}/api/card/{MOCK_CARD_ID}/query/json", server.url());
    let resp = reqwest::Client::new()
        .get(&url)
        .header("x-api-key", MOCK_API_KEY)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 405);
    server.stop();
}

#[tokio::test]
async fn the_1_to_2_second_delay_does_not_time_out() {
    // The default config: 1-2 s before a good reply.
    let server = MockServer::start(&fixture("onboarded-firms.json"), Config::default())
        .await
        .unwrap();
    let t = Instant::now();
    let rows = query(&server.url(), MOCK_CARD_ID, MOCK_API_KEY)
        .await
        .unwrap();
    let took = t.elapsed();
    assert_eq!(rows.len(), 6);
    assert!(took >= Duration::from_millis(1000), "{took:?}");
    assert!(took < Duration::from_millis(2900), "{took:?}");
    assert!(TIMEOUT > Duration::from_secs(2));
    // A client that gives up sooner says so clearly.
    let e = query_with_timeout(
        &server.url(),
        MOCK_CARD_ID,
        MOCK_API_KEY,
        Duration::from_millis(300),
    )
    .await
    .unwrap_err();
    assert_eq!(e, FetchError::Unreachable("timed out".into()));
    server.stop();
}

#[tokio::test]
async fn server_off_is_a_clear_error() {
    // Bind and drop to get a port nothing listens on.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let e = query(
        &format!("http://127.0.0.1:{port}"),
        MOCK_CARD_ID,
        MOCK_API_KEY,
    )
    .await
    .unwrap_err();
    assert!(matches!(e, FetchError::Unreachable(_)), "{e:?}");
    assert!(e.to_string().contains("is the server running?"), "{e}");
}

#[tokio::test]
async fn mock_and_file_sources_give_identical_rows() {
    // ONBOARDED_SOURCE=mock (through the HTTP client and the delay) and
    // ONBOARDED_SOURCE=file over the same JSON.
    let file = fixture("onboarded-firms.json");
    let mock = Source::Mock { file: file.clone() }.fetch().await.unwrap();
    let from_file = Source::File { path: file }.fetch().await.unwrap();
    assert_eq!(mock, from_file);
}

#[tokio::test]
async fn mock_with_no_list_file_says_how_to_make_one() {
    let e = Source::Mock {
        file: fixture("missing.json"),
    }
    .fetch()
    .await
    .unwrap_err();
    assert!(e.to_string().contains("make metabase-mock-data"), "{e}");
}
