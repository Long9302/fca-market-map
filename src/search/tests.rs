use std::fs;

use rusqlite::Connection;

use super::*;
use crate::build::{load, seed::SeedFirm};

const SAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/seed_sample.json"
);

fn indexed_db() -> Connection {
    let firms: Vec<SeedFirm> = serde_json::from_str(&fs::read_to_string(SAMPLE).unwrap()).unwrap();
    let mut conn = Connection::open_in_memory().unwrap();
    load(&mut conn, firms).unwrap();
    assert_eq!(build_index(&conn).unwrap(), 14);
    conn
}

fn frns(conn: &Connection, q: &str) -> Vec<String> {
    search(conn, q, 20)
        .unwrap()
        .into_iter()
        .map(|h| h.frn)
        .collect()
}

fn first(conn: &Connection, q: &str) -> SearchHit {
    search(conn, q, 20)
        .unwrap()
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no results for {q:?}"))
}

#[test]
fn normalise_rules() {
    assert_eq!(normalise("Acme Wealth Ltd."), "acme wealth limited");
    assert_eq!(normalise("Smith & Jones PLC"), "smith and jones plc");
    assert_eq!(normalise("St. James's Place"), "st jamess place");
    assert_eq!(normalise("  A--B   c  "), "a b c");
    // Only the whole word "ltd" changes.
    assert_eq!(normalise("Ltdx Holdings"), "ltdx holdings");
}

#[test]
fn partial_names() {
    let conn = indexed_db();
    assert_eq!(frns(&conn, "acme wea"), vec!["900001"]);
    assert_eq!(frns(&conn, "bramble adv"), vec!["900003"]);
    // Word order doesn't matter: each word must appear somewhere.
    assert_eq!(frns(&conn, "advice bramble"), vec!["900003"]);
    // Middle of a word.
    assert_eq!(frns(&conn, "uniper"), vec!["900011"]);
}

#[test]
fn ltd_and_limited_match_each_other() {
    let conn = indexed_db();
    for q in [
        "Testnet Partners Ltd",
        "testnet partners limited",
        "TESTNET PARTNERS LTD.",
    ] {
        let hit = first(&conn, q);
        assert_eq!(hit.frn, "900002", "{q}");
        assert_eq!(hit.kind, MatchKind::ExactName, "{q}");
    }
}

#[test]
fn ampersand_and_and_match_each_other() {
    let conn = indexed_db();
    assert_eq!(frns(&conn, "gorse & heath"), vec!["900008"]);
    assert_eq!(frns(&conn, "gorse and heath"), vec!["900008"]);
    assert_eq!(
        first(&conn, "Gorse and Heath Planning Limited").kind,
        MatchKind::ExactName
    );
}

#[test]
fn postcode_with_or_without_space() {
    let conn = indexed_db();
    for q in ["ZZ2 2BB", "zz22bb", "zz2 2bb", "ZZ22BB"] {
        assert_eq!(first(&conn, q).frn, "900002", "{q}");
    }
    // The firm stored from "zz33cc" is found either way too.
    assert_eq!(frns(&conn, "zz33cc"), vec!["900003"]);
}

#[test]
fn exact_frn_ranks_first() {
    let conn = indexed_db();
    let hit = first(&conn, "900003");
    assert_eq!(
        (hit.frn.as_str(), hit.kind),
        ("900003", MatchKind::ExactFrn)
    );
    // Network stubs are searchable too.
    assert_eq!(first(&conn, " 999999 ").frn, "999999");
    // A partial FRN is not a match.
    assert!(frns(&conn, "90000").is_empty());
}

#[test]
fn two_character_query_uses_prefix_match() {
    let conn = indexed_db();
    // Name prefix only: "ac" is in no other name, town or postcode start.
    assert_eq!(frns(&conn, "ac"), vec!["900001"]);
    assert_eq!(frns(&conn, "AC"), vec!["900001"]);
    // Prefix, not substring: "me" starts nothing ("acme" doesn't count).
    assert!(frns(&conn, "me").is_empty());
    // Postcode prefix: every firm with a ZZ postcode.
    assert_eq!(frns(&conn, "zz").len(), 9);
}

#[test]
fn town_search() {
    let conn = indexed_db();
    let mut got = frns(&conn, "mocksford");
    got.sort();
    assert_eq!(got, vec!["900002", "900007", "900011"]);
}

#[test]
fn active_firms_before_closed() {
    let conn = indexed_db();
    let hits = search(&conn, "plan", 20).unwrap();
    let order: Vec<(&str, Option<bool>)> =
        hits.iter().map(|h| (h.frn.as_str(), h.is_active)).collect();
    // Dormant Planners Ltd is "No longer authorised": last.
    assert_eq!(order.last(), Some(&("900005", Some(false))));
    assert!(
        order[..order.len() - 1]
            .iter()
            .all(|(_, active)| *active == Some(true))
    );
    assert_eq!(order.len(), 3);
}

#[test]
fn exact_name_beats_partial() {
    let conn = indexed_db();
    // "testnet partners limited" exactly vs partial matches on "partners".
    let hits = search(&conn, "testnet partners limited", 20).unwrap();
    assert_eq!(hits[0].kind, MatchKind::ExactName);
    assert!(search(&conn, "", 20).unwrap().is_empty());
    // Punctuation only normalises to nothing. ("&" alone would become "and".)
    assert!(search(&conn, " ., -", 20).unwrap().is_empty());
}

#[test]
fn name_without_spaces_matches() {
    let conn = indexed_db();
    // "1fs" for "1 FS Limited": names are also indexed without spaces.
    let hit = first(&conn, "acmewealth");
    assert_eq!(
        (hit.frn.as_str(), hit.kind),
        ("900001", MatchKind::WordStart)
    );
    assert_eq!(first(&conn, "acmewealthlimited").frn, "900001");
    assert_eq!(frns(&conn, "bramblead"), vec!["900003"]);
}

/// A small DB of invented firms for ranking tests.
/// Each firm gets the three scope services, so all are loaded.
fn ranking_db(firms_json: &str) -> Connection {
    let mut v: serde_json::Value = serde_json::from_str(firms_json).unwrap();
    for firm in v.as_array_mut().unwrap() {
        firm["services"] = serde_json::json!(crate::build::SCOPE_SERVICES);
    }
    let firms: Vec<SeedFirm> = serde_json::from_value(v).unwrap();
    let mut conn = Connection::open_in_memory().unwrap();
    load(&mut conn, firms).unwrap();
    build_index(&conn).unwrap();
    conn
}

#[test]
fn whole_town_and_word_start_beat_inside_word() {
    let conn = ranking_db(
        r#"[
        {"regulatoryNumber": "800001", "name": "Winchester Investments Ltd",
         "regulatoryStatus": "Authorised", "city": "Winchester", "postcode": "ZY1 1AA"},
        {"regulatoryNumber": "800002", "name": "Chester Advice Ltd",
         "regulatoryStatus": "Authorised", "city": "Leeds", "postcode": "ZY2 2AA"},
        {"regulatoryNumber": "800003", "name": "Northgate Planning Ltd",
         "regulatoryStatus": "Authorised", "city": "Chester", "postcode": "ZY3 3AA"},
        {"regulatoryNumber": "800004", "name": "Old Rows Ltd",
         "regulatoryStatus": "No longer authorised", "city": "Chester", "postcode": "ZY4 4AA"},
        {"regulatoryNumber": "800005", "name": "Peak Money Ltd",
         "regulatoryStatus": "Authorised", "city": "Chesterfield", "postcode": "ZY5 5AA"}
    ]"#,
    );
    let hits = search(&conn, "chester", 20).unwrap();
    let got: Vec<(&str, MatchKind)> = hits.iter().map(|h| (h.frn.as_str(), h.kind)).collect();
    // Exact town (active first), then word starts, then inside a word.
    assert_eq!(
        &got[..2],
        &[
            ("800003", MatchKind::ExactTown),
            ("800004", MatchKind::ExactTown)
        ]
    );
    let mut word_start: Vec<&str> = got[2..4]
        .iter()
        .map(|(f, k)| {
            assert_eq!(*k, MatchKind::WordStart);
            *f
        })
        .collect();
    word_start.sort();
    assert_eq!(word_start, vec!["800002", "800005"]);
    assert_eq!(got[4], ("800001", MatchKind::Text));
}

#[test]
fn exact_postcode_beats_partial_postcode() {
    let conn = ranking_db(
        r#"[
        {"regulatoryNumber": "800011", "name": "Alpha Ltd",
         "regulatoryStatus": "Authorised", "city": "Anytown", "postcode": "ZY12 1FS"},
        {"regulatoryNumber": "800012", "name": "Beta Ltd",
         "regulatoryStatus": "Authorised", "city": "Anytown", "postcode": "ZY9 1FS"}
    ]"#,
    );
    // "zy121fs" is 800011's postcode exactly; nothing else contains it.
    let hit = first(&conn, "zy121fs");
    assert_eq!(
        (hit.frn.as_str(), hit.kind),
        ("800011", MatchKind::ExactPostcode)
    );
    // "1fs" is inside both postcodes and starts no name: plain text matches.
    assert!(
        search(&conn, "1fs", 20)
            .unwrap()
            .iter()
            .all(|h| h.kind == MatchKind::Text)
    );
}

#[test]
fn stub_status_unknown_ranks_as_active() {
    let conn = ranking_db(
        r#"[
        {"regulatoryNumber": "700010", "name": "Acorn Advisers Ltd",
         "regulatoryStatus": "No longer authorised", "city": "Elmford", "postcode": "ZY7 1AA"},
        {"regulatoryNumber": "700011", "name": "Birch Advice Ltd",
         "regulatoryStatus": "Appointed Representative", "city": "Elmford",
         "postcode": "ZY7 2AA",
         "network": {"name": "Acorn Partners Network", "regulatoryNumber": "700001"}},
        {"regulatoryNumber": "700012", "name": "Acorn Mystery Ltd",
         "city": "Elmford", "postcode": "ZY7 3AA"}
    ]"#,
    );

    // The stub's is_active is NULL; a seed firm with no status stays 0.
    let active = |frn: &str| -> Option<bool> {
        conn.query_row("SELECT is_active FROM firm WHERE frn = ?1", [frn], |r| {
            r.get(0)
        })
        .unwrap()
    };
    assert_eq!(active("700001"), None);
    assert_eq!(active("700012"), Some(false));
    assert_eq!(active("700010"), Some(false));

    // All three match "acorn" at a word start; the unknown stub ranks with
    // active firms, ahead of the two inactive seed firms.
    let hits = search(&conn, "acorn", 20).unwrap();
    assert_eq!(hits.len(), 3);
    let stub = &hits[0];
    assert_eq!(stub.frn, "700001");
    assert_eq!(stub.is_active, None);
    assert!(stub.counts_as_active());
    assert_eq!(stub.status.as_deref(), Some(UNKNOWN_STATUS));
    // A seed firm with no status shows no status, not "Unknown (not in seed)".
    let mystery = hits.iter().find(|h| h.frn == "700012").unwrap();
    assert_eq!(mystery.status, None);
    assert!(!mystery.counts_as_active());
}
