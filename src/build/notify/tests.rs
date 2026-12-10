use super::*;

const PREV: &str = "2026-11-10";
const LATEST: &str = "2026-12-10";
const TODAY: &str = "2026-12-10";

/// Leeds city centre, and a point ~15 miles and ~25 miles from it.
const LEEDS: (f64, f64) = (53.7960, -1.5470);
const NEAR_15: (f64, f64) = (53.7960 + 15.0 / 69.05, -1.5470);
const FAR_25: (f64, f64) = (53.7960 + 25.0 / 69.05, -1.5470);

fn db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(crate::build::schema::SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO build_stat (key, value) VALUES ('is_mock', 1), ('onboarded_source', 'mock (x.json)')",
        [],
    )
    .unwrap();
    conn
}

fn firm(conn: &Connection, frn: &str, kind: &str, at: Option<(f64, f64)>) {
    conn.execute(
        "INSERT INTO firm (frn, name, type, is_network, has_location, latitude, longitude, region,
                           advice_focus, client_facing_count, source)
         VALUES (?1, 'Firm ' || ?1, ?2, ?3, ?4, ?5, ?6, 'Yorkshire and The Humber', 'pure', 4, 'test')",
        params![
            frn,
            kind,
            (kind == "Network") as i64,
            at.is_some() as i64,
            at.map(|p| p.0),
            at.map(|p| p.1)
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO firm_contact (frn, address_type, phone) VALUES (?1, 'Principal Place of Business', '0113 496 0000')",
        [frn],
    )
    .unwrap();
}

fn status(conn: &Connection, frn: &str, st: &str, since: Option<&str>) {
    conn.execute(
        "INSERT INTO obsidian_status (frn, status, firm_count, active_adviser_count, first_signed_up)
         VALUES (?1, ?2, 1, 1, ?3)",
        params![frn, st, since],
    )
    .unwrap();
}

fn on_both(conn: &Connection, frn: &str) {
    for d in [PREV, LATEST] {
        conn.execute(
            "INSERT INTO firm_snapshot (snapshot_date, frn, name, status) VALUES (?1, ?2, 'Firm ' || ?2, 'Authorised')",
            [d, frn],
        )
        .unwrap();
    }
}

fn moved(conn: &Connection, irn: &str, from: &str, to: &str) {
    conn.execute(
        "INSERT INTO movement (detected_at, irn, name, type, from_frn, to_frn, effective_date)
         VALUES (?1, ?2, 'Person ' || ?2, 'moved', ?3, ?4, ?1)",
        [LATEST, irn, from, to],
    )
    .unwrap();
}

fn of_type(conn: &Connection, kind: &str) -> Vec<(Option<String>, Option<String>, String)> {
    conn.prepare("SELECT firm_frn, other_frn, title FROM notification WHERE type = ?1 ORDER BY id")
        .unwrap()
        .query_map([kind], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn run(conn: &Connection) -> NotifySummary {
    detect(conn, TODAY, &[], None).unwrap()
}

/// Firms 1 and 2 are customers; 3, 4, 5 aren't; both snapshots taken.
fn two_snapshots() -> Connection {
    let conn = db();
    for frn in ["1", "2", "3", "4", "5"] {
        firm(&conn, frn, "Directly authorised", None);
        on_both(&conn, frn);
    }
    status(&conn, "1", "CUSTOMER", Some("2026-01-01"));
    status(&conn, "2", "CUSTOMER", Some("2026-01-01"));
    conn
}

#[test]
fn adviser_left_customer_is_a_move_from_a_customer_to_a_non_customer() {
    let conn = two_snapshots();
    moved(&conn, "A", "1", "3"); // customer -> non-customer: yes
    moved(&conn, "B", "1", "2"); // customer -> customer: no
    moved(&conn, "C", "3", "4"); // neither: no
    run(&conn);
    let got = of_type(&conn, ADVISER_LEFT_CUSTOMER);
    assert_eq!(got.len(), 1);
    // The warm lead is the new firm; the customer is the other.
    assert_eq!(got[0].0.as_deref(), Some("3"));
    assert_eq!(got[0].1.as_deref(), Some("1"));
    assert_eq!(
        got[0].2,
        "Person A left Firm 1 (Obsidian customer) for Firm 3"
    );
    let source: String = conn
        .query_row(
            "SELECT source FROM notification WHERE type = ?1",
            [ADVISER_LEFT_CUSTOMER],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(source, "Mock FCA data, Nov vs Dec snapshot");
}

#[test]
fn adviser_joined_customer_is_a_move_to_a_customer_from_a_non_customer() {
    let conn = two_snapshots();
    moved(&conn, "A", "3", "2");
    moved(&conn, "B", "1", "2");
    run(&conn);
    let got = of_type(&conn, ADVISER_JOINED_CUSTOMER);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0.as_deref(), Some("3"));
    assert_eq!(got[0].1.as_deref(), Some("2"));
    assert!(of_type(&conn, ADVISER_LEFT_CUSTOMER).is_empty());
}

#[test]
fn team_move_needs_three_advisers_from_one_firm_to_the_same_firm() {
    let conn = two_snapshots();
    for irn in ["A", "B", "C"] {
        moved(&conn, irn, "3", "4");
    }
    moved(&conn, "D", "4", "5");
    moved(&conn, "E", "4", "5"); // two only
    moved(&conn, "F", "4", "3"); // a third, elsewhere
    run(&conn);
    let got = of_type(&conn, TEAM_MOVE);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0.as_deref(), Some("4"));
    assert_eq!(got[0].1.as_deref(), Some("3"));
    assert_eq!(got[0].2, "3 advisers moved together from Firm 3 to Firm 4");
}

#[test]
fn customers_losing_or_gaining_three_or_more_advisers() {
    let conn = two_snapshots();
    let fm = |frn: &str, joined: i64, left: i64, moved_in: i64, moved_out: i64| {
        conn.execute(
            "INSERT INTO firm_movement VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![frn, PREV, LATEST, joined, left, moved_in, moved_out],
        )
        .unwrap();
    };
    fm("1", 0, 2, 0, 1); // customer lost 3: yes
    fm("2", 2, 0, 1, 0); // customer gained 3: yes
    fm("3", 5, 5, 0, 0); // not a customer: no
    run(&conn);
    assert_eq!(of_type(&conn, CUSTOMER_LOSING).len(), 1);
    assert_eq!(
        of_type(&conn, CUSTOMER_LOSING)[0].2,
        "Firm 1 (Obsidian customer) lost 3 advisers"
    );
    assert_eq!(of_type(&conn, CUSTOMER_GAINING)[0].0.as_deref(), Some("2"));
    conn.execute("UPDATE firm_movement SET left_firm = 1 WHERE frn = '1'", [])
        .unwrap();
    run(&conn);
    assert!(
        of_type(&conn, CUSTOMER_LOSING).is_empty(),
        "2 lost is under the bar"
    );
}

#[test]
fn network_joins_and_leaves_come_from_the_ar_lists() {
    let conn = two_snapshots();
    firm(&conn, "90", "Network", None);
    firm(&conn, "91", "Network", None);
    status(&conn, "91", "CUSTOMER", None);
    let ar =
        |d: &str, net: &str, member: &str, current: bool, from: Option<&str>, to: Option<&str>| {
            conn.execute(
                "INSERT INTO ar_snapshot VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![d, net, member, current, from, to],
            )
            .unwrap();
        };
    // 3 leaves network 90; 4 stays; 5 joins customer network 91.
    ar(PREV, "90", "3", true, Some("2020-01-01"), None);
    ar(
        LATEST,
        "90",
        "3",
        false,
        Some("2020-01-01"),
        Some("2026-11-20"),
    );
    ar(PREV, "90", "4", true, None, None);
    ar(LATEST, "90", "4", true, None, None);
    ar(PREV, "91", "1", true, None, None);
    ar(LATEST, "91", "1", true, None, None);
    ar(LATEST, "91", "5", true, Some("2026-12-01"), None);
    run(&conn);
    let left = of_type(&conn, FIRM_LEFT_NETWORK);
    assert_eq!(left.len(), 1);
    assert_eq!(
        (left[0].0.as_deref(), left[0].1.as_deref()),
        (Some("3"), Some("90"))
    );
    let date: String = conn
        .query_row(
            "SELECT date FROM notification WHERE type = ?1",
            [FIRM_LEFT_NETWORK],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(date, "2026-11-20", "dated by the Termination Date");
    let joined = of_type(&conn, FIRM_JOINED_NETWORK);
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].0.as_deref(), Some("5"));
    assert!(
        joined[0].2.ends_with("(Obsidian customer network)"),
        "{}",
        joined[0].2
    );
}

#[test]
fn a_network_missing_from_one_snapshot_is_not_everyone_leaving() {
    let conn = two_snapshots();
    firm(&conn, "90", "Network", None);
    conn.execute(
        "INSERT INTO ar_snapshot VALUES (?1, '90', '3', 1, NULL, NULL)",
        [PREV],
    )
    .unwrap();
    run(&conn);
    assert!(of_type(&conn, FIRM_LEFT_NETWORK).is_empty());
}

#[test]
fn new_firm_is_on_the_latest_snapshot_only_and_authorised_since_the_previous() {
    let conn = two_snapshots();
    for (frn, since) in [("6", "2026-11-25"), ("7", "2019-05-01")] {
        firm(&conn, frn, "Appointed Representative", None);
        conn.execute(
            "INSERT INTO firm_snapshot (snapshot_date, frn, name, authorised_since) VALUES (?1, ?2, 'x', ?3)",
            [LATEST, frn, since],
        )
        .unwrap();
    }
    run(&conn);
    let got = of_type(&conn, NEW_FIRM);
    assert_eq!(
        got.len(),
        1,
        "7 was authorised long ago: missed before, not new"
    );
    assert_eq!(got[0].0.as_deref(), Some("6"));
}

#[test]
fn new_permission_is_one_a_firm_did_not_have() {
    let conn = two_snapshots();
    let perm = |d: &str, frn: &str, p: &str| {
        conn.execute(
            "INSERT INTO permission_snapshot VALUES (?1, ?2, ?3)",
            [d, frn, p],
        )
        .unwrap();
    };
    perm(PREV, "3", "Advising on investments");
    perm(LATEST, "3", "Advising on investments");
    perm(LATEST, "3", "Advising on regulated mortgage contracts");
    perm(PREV, "4", "Advising on investments");
    perm(LATEST, "4", "Advising on investments");
    // 5 had no permissions reply before: not a gain.
    perm(LATEST, "5", "Advising on regulated mortgage contracts");
    run(&conn);
    let got = of_type(&conn, NEW_PERMISSION);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0.as_deref(), Some("3"));
    let detail: String = conn
        .query_row(
            "SELECT detail FROM notification WHERE type = ?1",
            [NEW_PERMISSION],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(detail, "Advising on regulated mortgage contracts");
}

#[test]
fn signup_stalled_after_thirty_days_signing_up() {
    let conn = db();
    for frn in ["1", "2", "3", "4"] {
        firm(&conn, frn, "Directly authorised", None);
    }
    status(&conn, "1", "SIGNING_UP", Some("2026-11-10")); // 30 days: yes
    status(&conn, "2", "SIGNING_UP", Some("2026-11-11")); // 29 days: no
    status(&conn, "3", "CUSTOMER", Some("2026-01-01")); // not signing up
    status(&conn, "4", "SIGNING_UP", None); // no date
    let s = run(&conn);
    let got = of_type(&conn, SIGNUP_STALLED);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0.as_deref(), Some("1"));
    assert_eq!(
        got[0].2,
        "Firm 1 has been signing up for 30 days (since 10 Nov)"
    );
    let source: String = conn
        .query_row("SELECT source FROM notification", [], |r| r.get(0))
        .unwrap();
    assert_eq!(source, "Metabase mock");
    assert_eq!(s.compared, None, "no snapshots");
}

#[test]
fn without_two_snapshots_only_account_and_event_notifications() {
    let conn = db();
    firm(&conn, "1", "Directly authorised", None);
    firm(&conn, "3", "Directly authorised", None);
    status(&conn, "1", "CUSTOMER", None);
    // Movements from builds (not snapshots) don't count.
    moved(&conn, "A", "1", "3");
    conn.execute(
        "INSERT INTO firm_snapshot (snapshot_date, frn) VALUES (?1, '1')",
        [LATEST],
    )
    .unwrap();
    run(&conn);
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM notification", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}

fn event(name: &str, date: &str, at: (f64, f64)) -> Event {
    Event {
        name: name.into(),
        date: date.into(),
        town: "Leeds".into(),
        postcode: "LS1 2BH".into(),
        url: None,
        latitude: Some(at.0),
        longitude: Some(at.1),
        region: Some("Yorkshire and The Humber".into()),
    }
}

#[test]
fn event_nearby_counts_prospects_and_customers_within_twenty_miles() {
    let conn = db();
    firm(&conn, "1", "Directly authorised", Some(LEEDS)); // prospect, 0 miles
    firm(&conn, "2", "Appointed Representative", Some(NEAR_15)); // prospect, 15 miles
    firm(&conn, "3", "Directly authorised", Some(FAR_25)); // prospect, 25 miles: out
    firm(&conn, "4", "Directly authorised", Some(NEAR_15)); // customer
    firm(&conn, "5", "Directly authorised", Some(FAR_25)); // customer, out
    firm(&conn, "6", "Network", Some(LEEDS)); // a network: not a prospect
    status(&conn, "4", "CUSTOMER", None);
    status(&conn, "5", "CUSTOMER", None);
    let events = [
        event("Sample Adviser Forum", "2027-01-14", LEEDS),
        event("Sample Past Event", "2026-12-01", LEEDS),
        Event {
            latitude: None,
            longitude: None,
            ..event("Sample Unplaced", "2027-01-20", LEEDS)
        },
    ];
    let s = detect(&conn, TODAY, &events, Some("events-sample.csv")).unwrap();
    assert_eq!((s.events, s.events_unplaced), (3, 1));
    let got = of_type(&conn, EVENT_NEARBY);
    assert_eq!(
        got.len(),
        1,
        "past and unplaced events are listed, not notified"
    );
    assert_eq!(
        got[0].2,
        "Sample Adviser Forum, Leeds, 14 Jan: 2 prospects, 1 customers within 20 miles"
    );
    let (source, event_id, region): (String, i64, String) = conn
        .query_row(
            "SELECT source, event_id, region FROM notification WHERE type = ?1",
            [EVENT_NEARBY],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(source, SOURCE_SAMPLE_EVENTS);
    assert_eq!(region, "Yorkshire and The Humber");
    // The list's event filter finds the same firms.
    let within: Vec<String> = conn
        .prepare(&format!(
            "SELECT frn FROM firm f WHERE {} ORDER BY frn",
            crate::serve::filters::event_sql()
        ))
        .unwrap()
        .query_map([event_id], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(within, ["1", "2", "4", "6"]);
}

#[test]
fn read_events_takes_the_four_columns_and_an_optional_url() {
    let dir = std::env::temp_dir().join(format!("notify-events-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("events.csv");
    std::fs::write(
        &path,
        "name,date,town,postcode,url\n\
         Sample A,2027-01-14,Leeds,ls1 2bh,https://example.com/a\n\
         Sample B,2027-01-21,Bristol,BS1 4LF\n\
         ,2027-01-21,Nowhere,BS1 4LF,\n\
         Sample C,14 Jan,Leeds,LS1 2BH,\n",
    )
    .unwrap();
    let ev = read_events(&path).unwrap();
    assert_eq!(ev.len(), 2, "rows without a name or ISO date are skipped");
    assert_eq!(ev[0].postcode, "LS1 2BH");
    assert_eq!(ev[0].url.as_deref(), Some("https://example.com/a"));
    assert_eq!(ev[1].url, None);
    std::fs::write(&path, "title,when\nx,y\n").unwrap();
    assert!(read_events(&path).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_sample_events_file_is_labelled_and_upcoming() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/events/events-sample.csv");
    let ev = read_events(&path).unwrap();
    assert_eq!(ev.len(), 4);
    assert!(ev.iter().all(|e| e.name.starts_with("Sample")));
    // Within two months of the mock's latest snapshot (10 Dec 2026).
    assert!(
        ev.iter()
            .all(|e| e.date.as_str() > "2026-12-10" && e.date.as_str() <= "2027-02-10")
    );
    let towns: std::collections::HashSet<&str> = ev.iter().map(|e| e.town.as_str()).collect();
    assert_eq!(towns.len(), 4, "different places");
}

#[test]
fn source_labels() {
    assert_eq!(
        fca_source(true, PREV, LATEST),
        "Mock FCA data, Nov vs Dec snapshot"
    );
    assert_eq!(
        fca_source(false, PREV, LATEST),
        "FCA Register, Nov vs Dec snapshot"
    );
    assert_eq!(day_month("2027-01-04"), "4 Jan");
}

#[test]
fn leaving_one_network_and_joining_another_is_one_switch() {
    let conn = two_snapshots();
    firm(&conn, "90", "Network", None);
    firm(&conn, "91", "Network", None);
    status(&conn, "91", "CUSTOMER", None);
    let ar =
        |d: &str, net: &str, member: &str, current: bool, from: Option<&str>, to: Option<&str>| {
            conn.execute(
                "INSERT INTO ar_snapshot VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![d, net, member, current, from, to],
            )
            .unwrap();
        };
    // 3 switches from 90 to 91; 4 only leaves 90; 5 only joins 91.
    ar(PREV, "90", "3", true, Some("2020-01-01"), None);
    ar(
        LATEST,
        "90",
        "3",
        false,
        Some("2020-01-01"),
        Some("2026-11-19"),
    );
    ar(LATEST, "91", "3", true, Some("2026-11-20"), None);
    ar(PREV, "90", "4", true, None, None);
    ar(LATEST, "90", "4", false, None, Some("2026-11-25"));
    ar(PREV, "91", "1", true, None, None);
    ar(LATEST, "91", "1", true, None, None);
    ar(LATEST, "91", "5", true, Some("2026-12-01"), None);
    run(&conn);
    let switched = of_type(&conn, FIRM_SWITCHED_NETWORK);
    assert_eq!(switched.len(), 1);
    assert_eq!(
        (switched[0].0.as_deref(), switched[0].1.as_deref()),
        (Some("3"), Some("90"))
    );
    assert_eq!(
        switched[0].2,
        "Firm 3 switched from Firm 90 to Firm 91 (20 Nov 2026)"
    );
    let (date, network): (String, String) = conn
        .query_row(
            "SELECT date, network_frn FROM notification WHERE type = ?1",
            [FIRM_SWITCHED_NETWORK],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        (date.as_str(), network.as_str()),
        ("2026-11-20", "91"),
        "dated when it joined the new one"
    );
    // No separate left and joined items for the switch; the others stay.
    let left = of_type(&conn, FIRM_LEFT_NETWORK);
    assert_eq!(
        left.iter().map(|l| l.0.as_deref()).collect::<Vec<_>>(),
        [Some("4")]
    );
    let joined = of_type(&conn, FIRM_JOINED_NETWORK);
    assert_eq!(
        joined.iter().map(|j| j.0.as_deref()).collect::<Vec<_>>(),
        [Some("5")]
    );
}

/// id, type, firm, other firm, network, IRN, event.
type NoteRow = (
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
);

/// Every link part of a stored title or detail: (kind, id).
fn links(conn: &Connection, id: i64) -> Vec<(String, String)> {
    let (title, detail): (String, Option<String>) = conn
        .query_row(
            "SELECT title_parts, detail_parts FROM notification WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let mut out = Vec::new();
    for json in std::iter::once(title).chain(detail) {
        let parts: serde_json::Value = serde_json::from_str(&json).unwrap();
        for p in parts.as_array().unwrap() {
            for key in ["frn", "irn", "event"] {
                if let Some(v) = p.get(key) {
                    out.push((key.to_string(), v.to_string().trim_matches('"').to_string()));
                }
            }
        }
    }
    out
}

#[test]
fn every_frn_and_irn_in_a_notification_is_a_working_link() {
    let conn = two_snapshots();
    for irn in ["A", "B", "C", "D", "E"] {
        conn.execute(
            "INSERT INTO person (irn, name) VALUES (?1, 'Person ' || ?1)",
            [irn],
        )
        .unwrap();
    }
    // Person moves (one to a firm not loaded: named, but no link to a page
    // that doesn't exist), a team move, a network switch, a new permission,
    // a firm leaving a network (1, gone from 91's list), a stalled sign-up
    // and an event.
    moved(&conn, "A", "1", "3");
    moved(&conn, "B", "4", "2");
    for irn in ["C", "D", "E"] {
        moved(&conn, irn, "3", "5");
    }
    firm(&conn, "90", "Network", None);
    firm(&conn, "91", "Network", None);
    for (d, net, current, from, to) in [
        (PREV, "90", true, None, None),
        (LATEST, "90", false, None, Some("2026-11-19")),
        (LATEST, "91", true, Some("2026-11-20"), None),
    ] {
        conn.execute(
            "INSERT INTO ar_snapshot VALUES (?1, ?2, '4', ?3, ?4, ?5)",
            params![d, net, current, from, to],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO ar_snapshot VALUES (?1, '91', '1', 1, NULL, NULL)",
        [PREV],
    )
    .unwrap();
    for d in [PREV, LATEST] {
        conn.execute(
            "INSERT INTO permission_snapshot VALUES (?1, '5', 'Advising on investments')",
            [d],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO permission_snapshot VALUES (?1, '5', 'Advising on regulated mortgage contracts')",
        [LATEST],
    )
    .unwrap();
    firm(&conn, "6", "Directly authorised", Some(LEEDS));
    status(&conn, "6", "SIGNING_UP", Some("2026-10-01"));
    detect(
        &conn,
        TODAY,
        &[event("Sample Adviser Forum", "2027-01-14", LEEDS)],
        Some("events-sample.csv"),
    )
    .unwrap();

    let rows: Vec<NoteRow> = conn
        .prepare("SELECT id, type, firm_frn, other_frn, network_frn, irn, event_id FROM notification ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let kinds: std::collections::BTreeSet<&str> = rows.iter().map(|r| r.1.as_str()).collect();
    assert_eq!(
        kinds.into_iter().collect::<Vec<_>>(),
        [
            ADVISER_JOINED_CUSTOMER,
            ADVISER_LEFT_CUSTOMER,
            CUSTOMER_ANNIVERSARY,
            EVENT_NEARBY,
            FIRM_LEFT_NETWORK,
            FIRM_SWITCHED_NETWORK,
            NEW_PERMISSION,
            SIGNUP_STALLED,
            TEAM_MOVE
        ]
    );
    let exists = |table: &str, col: &str, id: &str| -> bool {
        conn.query_row(
            &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE {col} = ?1)"),
            [id],
            |r| r.get(0),
        )
        .unwrap()
    };
    for (id, kind, firm_frn, other_frn, network_frn, irn, event_id) in &rows {
        let l = links(&conn, *id);
        let has = |key: &str, v: &str| l.iter().any(|(k, x)| k == key && x == v);
        // Every FRN and IRN the notification is about is linked from its text...
        for frn in [firm_frn, other_frn].into_iter().flatten() {
            assert!(has("frn", frn), "{kind}: FRN {frn} not linked: {l:?}");
        }
        if kind.contains("network") {
            assert!(
                has("frn", network_frn.as_deref().unwrap()),
                "{kind}: network not linked"
            );
        }
        if let Some(irn) = irn {
            assert!(has("irn", irn), "{kind}: IRN {irn} not linked");
        }
        if let Some(e) = event_id {
            assert!(
                has("event", &e.to_string()),
                "{kind}: event town not linked"
            );
        }
        // ...and every link goes to a page that exists.
        for (k, v) in &l {
            match k.as_str() {
                "frn" => assert!(exists("firm", "frn", v), "{kind}: /firm/{v} doesn't exist"),
                "irn" => assert!(
                    exists("person", "irn", v),
                    "{kind}: /person/{v} doesn't exist"
                ),
                _ => assert!(
                    exists("event", "event_id", v),
                    "{kind}: event {v} doesn't exist"
                ),
            }
        }
    }
    // The team move links each of its people.
    let team = rows.iter().find(|r| r.1 == TEAM_MOVE).unwrap().0;
    let people: Vec<String> = links(&conn, team)
        .into_iter()
        .filter(|(k, _)| k == "irn")
        .map(|(_, v)| v)
        .collect();
    assert_eq!(people, ["C", "D", "E"]);
    // Titles stay plain text.
    let plain: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM notification WHERE instr(title, char(1)) OR instr(detail, char(1))",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(plain, 0);
}

#[test]
fn split_links_keeps_plain_text_and_parts() {
    let marked = format!(
        "{} left {} for X",
        link('p', "IRN1", "Ann"),
        link('f', "12", "Firm 12")
    );
    let (plain, parts) = split_links(&marked);
    assert_eq!(plain, "Ann left Firm 12 for X");
    assert_eq!(
        parts.unwrap(),
        serde_json::json!([
            { "text": "Ann", "irn": "IRN1" },
            { "text": " left " },
            { "text": "Firm 12", "frn": "12" },
            { "text": " for X" }
        ])
    );
    assert_eq!(split_links("no links"), ("no links".to_string(), None));
}

#[test]
fn customer_anniversary_for_customers_within_the_window_only() {
    let conn = db();
    for frn in ["1", "2", "3", "4", "5"] {
        firm(&conn, frn, "Directly authorised", None);
    }
    status(&conn, "1", "CUSTOMER", Some("2025-12-18")); // in 8 days: yes
    status(&conn, "2", "CUSTOMER", Some("2025-10-01")); // 70 days ago: no
    status(&conn, "3", "FORMER", Some("2025-12-18")); // not a customer
    status(&conn, "4", "SIGNING_UP", Some("2025-12-18")); // stalled, not an anniversary
    status(&conn, "5", "CUSTOMER", Some("2024-11-25")); // 2 years, 15 days ago: yes
    conn.execute(
        "INSERT INTO build_stat (key, value) VALUES ('onboarded_fetched_at', '2026-12-10T09:00:00Z')",
        [],
    )
    .unwrap();
    run(&conn);
    let got = of_type(&conn, CUSTOMER_ANNIVERSARY);
    assert_eq!(
        got.iter().map(|g| g.2.as_str()).collect::<Vec<_>>(),
        [
            "Firm 1: 1 year with Obsidian on 18 Dec",
            "Firm 5: 2 years with Obsidian on 25 Nov"
        ]
    );
    let (date, detail, source): (String, String, String) = conn
        .query_row(
            "SELECT date, detail, source FROM notification WHERE type = ?1 AND firm_frn = '1'",
            [CUSTOMER_ANNIVERSARY],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        date,
        "2025-12-18".replace("2025", "2026"),
        "dated on the anniversary"
    );
    assert_eq!(
        detail,
        "Check-in due: 1 of 4 advisers on Obsidian, a customer for 11 months"
    );
    assert_eq!(source, "Metabase mock, fetched 10 Dec");
    // The firm name links to the firm.
    let id: i64 = conn
        .query_row(
            "SELECT id FROM notification WHERE firm_frn = '1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(links(&conn, id), [("frn".to_string(), "1".to_string())]);
}
