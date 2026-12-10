use super::seed::non_empty;
use super::*;

const SAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/seed_sample.json"
);

/// frn, type, is_network, is_directly_authorised, is_active, source
type FirmRow = (String, String, bool, Option<bool>, Option<bool>, String);

fn sample_db() -> (Connection, Summary) {
    let firms: Vec<SeedFirm> = serde_json::from_str(&fs::read_to_string(SAMPLE).unwrap()).unwrap();
    let mut conn = Connection::open_in_memory().unwrap();
    let summary = load(&mut conn, firms).unwrap();
    (conn, summary)
}

fn one<T: rusqlite::types::FromSql>(conn: &Connection, sql: &str) -> T {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn non_empty_trims_and_nulls_blanks() {
    assert_eq!(non_empty(""), None);
    assert_eq!(non_empty("   "), None);
    assert_eq!(non_empty(" ZZ1 1AA "), Some("ZZ1 1AA".to_string()));
}

#[test]
fn firm_type_rules() {
    assert_eq!(firm_type(Some("Appointed Representative"), false), TYPE_AR);
    // AR wins even if another firm names it as a network.
    assert_eq!(
        firm_type(Some("appointed representative - x"), true),
        TYPE_AR
    );
    assert_eq!(firm_type(Some("Authorised"), true), TYPE_NETWORK);
    assert_eq!(firm_type(Some("Authorised"), false), TYPE_DA);
    assert_eq!(firm_type(None, false), TYPE_DA);
}

#[test]
fn is_active_rules() {
    assert!(is_active(Some("Authorised")));
    assert!(!is_active(Some("No longer authorised")));
    assert!(!is_active(None));
}

#[test]
fn closed_cancelling_and_statusless_firms_are_not_current() {
    let firm = |status: Option<&str>| SeedFirm {
        regulatory_status: status.map(String::from),
        ..firms_json(serde_json::json!([{ "regulatoryNumber": "1" }])).remove(0)
    };
    for status in ["Authorised", "Appointed Representative", " authorised "] {
        assert!(is_current(&firm(Some(status))), "{status}");
    }
    for status in REMOVED_STATUSES
        .iter()
        .copied()
        .chain(["no longer authorised", "", "  "])
    {
        assert!(!is_current(&firm(Some(status))), "{status:?}");
    }
    assert!(!is_current(&firm(None)));
}

#[test]
fn loads_firms_with_types_and_stub_network() {
    let (conn, s) = sample_db();
    // 14 seed firms less 900012 (out of scope), 900005 (no longer
    // authorised), 900013 (applied to cancel) and 900014 (no status).
    assert_eq!(s.firms_loaded, 10);
    // 900002 (seed firm) plus stubs 999001, 999002, 999003, 999999.
    assert_eq!(s.networks_found, 5);
    assert_eq!(s.network_stubs, 4);
    assert_eq!(s.no_postcode, 0);
    let gone: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm WHERE frn IN ('900005', '900012', '900013', '900014')",
    );
    assert_eq!(gone, 0);

    let rows: Vec<FirmRow> = conn
        .prepare(
            "SELECT frn, type, is_network, is_directly_authorised, is_active, source
             FROM firm WHERE frn <= '900005' OR frn = '999999' ORDER BY frn",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let row = |frn: &str, ty: &str, net, da, active, src: &str| {
        (
            frn.to_string(),
            ty.to_string(),
            net,
            da,
            active,
            src.to_string(),
        )
    };
    assert_eq!(
        rows,
        vec![
            row("900001", TYPE_DA, false, Some(true), Some(true), "gtm_seed"),
            row(
                "900002",
                TYPE_NETWORK,
                true,
                Some(true),
                Some(true),
                "gtm_seed"
            ),
            row(
                "900003",
                TYPE_AR,
                false,
                Some(false),
                Some(true),
                "gtm_seed"
            ),
            // Numeric FRN in the JSON is stored as text.
            row(
                "900004",
                TYPE_AR,
                false,
                Some(false),
                Some(true),
                "gtm_seed"
            ),
            row(
                "999999",
                TYPE_NETWORK,
                true,
                None,
                None, // stub: status unknown, not inactive
                "gtm_seed_network"
            ),
        ]
    );
    let stub_name: String = one(&conn, "SELECT name FROM firm WHERE frn = '999999'");
    assert_eq!(stub_name, "Phantom Network Ltd");
}

#[test]
fn network_members() {
    let (conn, _) = sample_db();
    let members: Vec<(String, String, String, String)> = conn
        .prepare(
            "SELECT network_frn, member_frn, status, link_source FROM network_member
             ORDER BY 1, 2",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let ar = "Appointed Representative";
    let m = |net: &str, member: &str, status: &str, src: &str| {
        (net.into(), member.into(), status.into(), src.into())
    };
    assert_eq!(
        members,
        vec![
            m("900002", "900003", ar, LINK_SEED_FRN),
            m("900002", "900006", ar, LINK_NAME_INFERRED),
            m("999001", "900007", ar, LINK_SEED_FRN),
            m("999002", "900008", ar, LINK_SEED_FRN),
            m(
                "999999",
                "900004",
                "Appointed Representative - Introducer",
                LINK_SEED_FRN
            ),
        ]
    );
}

fn issues(conn: &Connection, issue: &str) -> Vec<(String, Option<String>)> {
    conn.prepare("SELECT frn, detail FROM data_issue WHERE issue = ?1 ORDER BY frn")
        .unwrap()
        .query_map([issue], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

// Rule 2: a name-only network is linked only when that exact name maps to
// exactly one network FRN elsewhere in the seed.
#[test]
fn name_only_network_inferred_when_unique() {
    let (conn, s) = sample_db();
    // "Testnet Partners Ltd" -> only 900002.
    let src: String = one(
        &conn,
        "SELECT link_source FROM network_member WHERE member_frn = '900006'",
    );
    assert_eq!(src, LINK_NAME_INFERRED);
    // "Dupenet" -> 999001 and 999002; "Ghost Network" -> nothing. No links.
    let n: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM network_member WHERE member_frn IN ('900009', '900011')",
    );
    assert_eq!(n, 0);
    assert_eq!(
        issues(&conn, ISSUE_NAME_UNLINKED),
        vec![
            (
                "900009".into(),
                Some("Dupenet (matches 2 network FRNs)".into())
            ),
            (
                "900011".into(),
                Some("Ghost Network (matches 0 network FRNs)".into())
            ),
        ]
    );
    assert_eq!(
        s.links_by_source,
        vec![
            (LINK_SEED_FRN.to_string(), 4),
            (LINK_NAME_INFERRED.to_string(), 1)
        ]
    );
    assert_eq!(s.unlinked_by_network.len(), 2);
}

#[test]
fn network_name_kept_for_every_firm_naming_one() {
    let (conn, _) = sample_db();
    let names: Vec<(String, String)> = conn
        .prepare("SELECT frn, network_name FROM firm WHERE network_name IS NOT NULL ORDER BY frn")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let frns: Vec<&str> = names.iter().map(|(f, _)| f.as_str()).collect();
    // Linked, inferred, unlinked and self-referencing firms all keep the name.
    assert_eq!(
        frns,
        vec![
            "900003", "900004", "900006", "900007", "900008", "900009", "900010", "900011"
        ]
    );
    assert!(names.contains(&("900009".into(), "Dupenet".into())));
}

// Rule 4: self-referencing networks are skipped and recorded.
#[test]
fn self_reference_skipped_and_recorded() {
    let (conn, s) = sample_db();
    let n: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM network_member WHERE network_frn = '900010'
                                                OR member_frn = '900010'",
    );
    assert_eq!(n, 0);
    let is_network: bool = one(&conn, "SELECT is_network FROM firm WHERE frn = '900010'");
    assert!(!is_network);
    assert_eq!(
        issues(&conn, ISSUE_SELF_REFERENCE),
        vec![("900010".into(), Some("Ivy Financial Ltd".into()))]
    );
    assert_eq!(
        s.self_referencing,
        vec![("900010".into(), Some("Ivy Financial Ltd".into()))]
    );
}

// Rule 5: stubs that share a display name become "Name (FRN)".
#[test]
fn shared_stub_names_get_frn_suffix() {
    let (conn, _) = sample_db();
    let names: Vec<(String, String)> = conn
        .prepare("SELECT frn, name FROM firm WHERE source = 'gtm_seed_network' ORDER BY frn")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        names,
        vec![
            ("999001".into(), "Dupenet (999001)".into()),
            ("999002".into(), "Dupenet (999002)".into()),
            // Named only by a status-less firm, which isn't loaded: still a stub.
            ("999003".into(), "Stubbed Network Ltd".into()),
            // Unique name: unchanged.
            ("999999".into(), "Phantom Network Ltd".into()),
        ]
    );
}

#[test]
fn resolve_network_unit() {
    let firm = |name: Option<&str>, frn: Option<&str>| SeedFirm {
        network: Some(seed::SeedNetwork {
            name: name.map(Into::into),
            regulatory_number: frn.map(Into::into),
        }),
        ..Default::default()
    };
    let mut by_name = HashMap::new();
    by_name.insert("Solo".to_string(), BTreeSet::from(["100".to_string()]));
    by_name.insert(
        "Pair".to_string(),
        BTreeSet::from(["200".to_string(), "201".to_string()]),
    );

    assert_eq!(
        resolve_network("1", true, &firm(Some("Solo"), None), &by_name),
        NetworkLink::Linked {
            frn: "100".into(),
            source: LINK_NAME_INFERRED
        }
    );
    assert_eq!(
        resolve_network("1", true, &firm(Some("Pair"), None), &by_name),
        NetworkLink::Unlinked { candidates: 2 }
    );
    assert_eq!(
        resolve_network("1", true, &firm(Some("Nobody"), None), &by_name),
        NetworkLink::Unlinked { candidates: 0 }
    );
    // An explicit FRN wins over the name.
    assert_eq!(
        resolve_network("1", true, &firm(Some("Pair"), Some("300")), &by_name),
        NetworkLink::Linked {
            frn: "300".into(),
            source: LINK_SEED_FRN
        }
    );
    assert_eq!(
        resolve_network("100", true, &firm(Some("Solo"), None), &by_name),
        NetworkLink::SelfReference
    );
    assert_eq!(
        resolve_network("1", true, &firm(Some("X"), Some("1")), &by_name),
        NetworkLink::SelfReference
    );
    assert_eq!(
        resolve_network("1", true, &SeedFirm::default(), &by_name),
        NetworkLink::None
    );

    // Not an Appointed Representative: no link is inferred from the name,
    // whether the name is unique, ambiguous or unknown.
    for name in ["Solo", "Pair", "Nobody"] {
        assert_eq!(
            resolve_network("1", false, &firm(Some(name), None), &by_name),
            NetworkLink::NotInferred,
            "{name}"
        );
    }
    // ...but an FRN given in the seed still links, and a self-reference is
    // still recognised.
    assert_eq!(
        resolve_network("1", false, &firm(Some("Solo"), Some("300")), &by_name),
        NetworkLink::Linked {
            frn: "300".into(),
            source: LINK_SEED_FRN
        }
    );
    assert_eq!(
        resolve_network("100", false, &firm(Some("Solo"), None), &by_name),
        NetworkLink::SelfReference
    );
}

#[test]
fn client_facing_never_from_employee_count() {
    let (conn, _) = sample_db();
    let filled: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm WHERE client_facing_count IS NOT NULL
                                     OR client_facing_source <> 'none'",
    );
    assert_eq!(filled, 0);
    let est: i64 = one(
        &conn,
        "SELECT employee_count_estimate FROM seed_extra WHERE frn = '900001'",
    );
    assert_eq!(est, 25);
    // Non-numeric estimates are kept as text, not guessed.
    let range: String = one(
        &conn,
        "SELECT employee_count_estimate FROM seed_extra WHERE frn = '900002'",
    );
    assert_eq!(range, "11-50");
}

#[test]
fn coordinates_only_in_seed_extra() {
    let (conn, _) = sample_db();
    let located: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm WHERE latitude IS NOT NULL OR longitude IS NOT NULL
                                     OR region IS NOT NULL OR has_location <> 0",
    );
    assert_eq!(located, 0);
    let (lat, lng): (f64, f64) = conn
        .query_row(
            "SELECT seed_latitude, seed_longitude FROM seed_extra WHERE frn = '900002'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((lat, lng), (52.1, -1.5));
}

#[test]
fn blanks_become_null() {
    let firms = firms_json(serde_json::json!([
        { "regulatoryNumber": "1", "name": "Blank Ltd", "regulatoryStatus": "Authorised",
          "address": "", "city": "  ", "postcode": "", "phone": " ", "website": "",
          "fcaUrl": "" }
    ]));
    let mut conn = Connection::open_in_memory().unwrap();
    let s = load(&mut conn, firms).unwrap();
    assert_eq!(s.no_postcode, 1);
    let contact: Vec<Option<String>> = conn
        .query_row(
            "SELECT address_lines, town, postcode, phone, website FROM firm_contact
             WHERE frn = '1'",
            [],
            |r| (0..5).map(|i| r.get(i)).collect(),
        )
        .unwrap();
    assert_eq!(contact, vec![None; 5]);
    let fca_url: Option<String> = one(&conn, "SELECT fca_url FROM firm WHERE frn = '1'");
    assert_eq!(fca_url, None);
}

#[test]
fn contacts_and_services() {
    let (conn, _) = sample_db();
    let contacts: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm_contact WHERE address_type = 'seed_unspecified'",
    );
    assert_eq!(contacts, 10);
    // Duplicate and blank services are dropped.
    let acme: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm_service WHERE frn = '900001'",
    );
    // Pensions and Investments, plus the three scope services.
    assert_eq!(acme, 5);
    let bramble: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm_service WHERE frn = '900003'",
    );
    assert_eq!(bramble, 4);
}

#[test]
fn placeholder_tables_exist_and_are_empty() {
    let (conn, _) = sample_db();
    for table in [
        "firm_name",
        "firm_permission",
        "person",
        "person_role",
        "firm_record",
    ] {
        let n: i64 = one(&conn, &format!("SELECT COUNT(*) FROM {table}"));
        assert_eq!(n, 0, "{table}");
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fca-map-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn offline_opts(seed: &Path, dir: &Path) -> BuildOptions {
    BuildOptions {
        seed: seed.to_path_buf(),
        out: dir.join("market.sqlite"),
        raw: dir.join("raw.sqlite"),
        offline: true,
        postcodes_base_url: "http://127.0.0.1:9".into(),
        fca: None,
        onboarded: None,
        events: None,
    }
}

#[tokio::test]
async fn run_writes_via_tmp_and_replaces_existing() {
    let dir = temp_dir("build-test");
    let opts = offline_opts(Path::new(SAMPLE), &dir);
    fs::write(&opts.out, b"old file").unwrap();

    let summary = run(&opts).await.unwrap();
    assert_eq!(summary.firms_loaded, 10);
    assert!(!tmp_path(&opts.out).exists());
    let conn = Connection::open(&opts.out).unwrap();
    assert_eq!(one::<i64>(&conn, "SELECT COUNT(*) FROM firm"), 14);
    drop(conn);
    fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn run_failure_leaves_existing_db_alone() {
    let dir = temp_dir("build-fail");
    let bad_seed = dir.join("bad.json");
    fs::write(&bad_seed, b"{not json").unwrap();
    let opts = offline_opts(&bad_seed, &dir);
    fs::write(&opts.out, b"old file").unwrap();

    assert!(run(&opts).await.is_err());
    assert_eq!(fs::read(&opts.out).unwrap(), b"old file");
    assert!(!tmp_path(&opts.out).exists());
    fs::remove_dir_all(&dir).unwrap();
}

mod geocode_tests;

#[test]
fn multi_postcode_field_uses_first_and_is_recorded() {
    let (conn, s) = sample_db();
    assert_eq!(s.multi_postcode, 1);
    let pc: String = one(&conn, "SELECT postcode FROM firm WHERE frn = '900011'");
    assert_eq!(pc, "ZZ11 1LL");
    let contact_pc: String = one(
        &conn,
        "SELECT postcode FROM firm_contact WHERE frn = '900011'",
    );
    assert_eq!(contact_pc, "ZZ11 1LL");
    assert_eq!(
        issues(&conn, ISSUE_MULTIPLE_POSTCODES),
        vec![("900011".into(), Some("zz111ll; ZZ99 9ZZ".into()))]
    );
}

#[test]
fn invalid_postcode_nulled_and_original_kept() {
    let (conn, s) = sample_db();
    assert_eq!(s.invalid_postcode, 1);
    // Invalid postcodes don't count as "no postcode".
    assert_eq!(s.no_postcode, 0);
    let firm_pc: Option<String> = one(&conn, "SELECT postcode FROM firm WHERE frn = '900007'");
    assert_eq!(firm_pc, None);
    let contact_pc: String = one(
        &conn,
        "SELECT postcode FROM firm_contact WHERE frn = '900007'",
    );
    assert_eq!(contact_pc, "TBC");
    assert_eq!(
        issues(&conn, ISSUE_INVALID_POSTCODE),
        vec![("900007".into(), Some("TBC".into()))]
    );
    let stats: Vec<(String, i64)> = conn
        .prepare(
            "SELECT key, value FROM build_stat WHERE key LIKE 'postcode_fields_%' ORDER BY key",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        stats,
        vec![
            ("postcode_fields_invalid".into(), 1),
            ("postcode_fields_multiple".into(), 1)
        ]
    );
}

#[test]
fn directly_authorised_with_network_is_a_conflict() {
    let firms: Vec<SeedFirm> = firms_json(serde_json::json!([
        // The network itself (Directly authorised status, but is_network).
        { "regulatoryNumber": "800001", "name": "Conflict Net Ltd",
          "regulatoryStatus": "Authorised" },
        // AR in the network: normal, no issue.
        { "regulatoryNumber": "800002", "name": "Normal AR Ltd",
          "regulatoryStatus": "Appointed Representative",
          "network": { "name": "Conflict Net Ltd", "regulatoryNumber": "800001" } },
        // Active DA linked to a network by FRN.
        { "regulatoryNumber": "800003", "name": "Linked DA Ltd",
          "regulatoryStatus": "Authorised",
          "network": { "name": "Conflict Net Ltd", "regulatoryNumber": "800001" } },
        // Closed DA naming a network that doesn't resolve: not loaded, so
        // no issue.
        { "regulatoryNumber": "800004", "name": "Closed DA Ltd",
          "regulatoryStatus": "No longer authorised",
          "network": { "name": "Nowhere Network" } },
        // DA with no network: no issue.
        { "regulatoryNumber": "800005", "name": "Plain DA Ltd",
          "regulatoryStatus": "Authorised" },
        // DA naming a real network by name only: no inferred link (ARs only).
        { "regulatoryNumber": "800006", "name": "Named DA Ltd",
          "regulatoryStatus": "Authorised",
          "network": { "name": "Conflict Net Ltd" } },
        // AR naming the same network by name only: inferred as usual.
        { "regulatoryNumber": "800007", "name": "Named AR Ltd",
          "regulatoryStatus": "Appointed Representative",
          "network": { "name": "Conflict Net Ltd" } }
    ]));
    let mut conn = Connection::open_in_memory().unwrap();
    let summary = load(&mut conn, firms).unwrap();

    let rows: Vec<(String, String)> = conn
        .prepare("SELECT frn, detail FROM data_issue WHERE issue = ?1 ORDER BY frn")
        .unwrap()
        .query_map([ISSUE_STATUS_NETWORK_CONFLICT], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        rows,
        vec![
            (
                "800003".into(),
                "status: Authorised; network: Conflict Net Ltd".into()
            ),
            (
                "800006".into(),
                "status: Authorised; network: Conflict Net Ltd".into()
            ),
        ]
    );
    assert_eq!(
        summary.status_network_conflict,
        vec![("Authorised".into(), 2)]
    );
    let stat: i64 = one(
        &conn,
        "SELECT value FROM build_stat WHERE key = 'status_network_conflict'",
    );
    assert_eq!(stat, 2);
    assert!(
        summary
            .to_string()
            .contains("Directly authorised firms with a network (status_network_conflict): 2")
    );

    // Name inference is for Appointed Representatives only.
    let links: Vec<(String, String)> = conn
        .prepare("SELECT member_frn, link_source FROM network_member ORDER BY member_frn")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        links,
        vec![
            ("800002".into(), LINK_SEED_FRN.into()),
            ("800003".into(), LINK_SEED_FRN.into()),
            ("800007".into(), LINK_NAME_INFERRED.into()),
        ]
    );
    let kept: String = one(&conn, "SELECT network_name FROM firm WHERE frn = '800006'");
    assert_eq!(kept, "Conflict Net Ltd");
    // Not inferred is not "unlinked": DA firms get the conflict issue only.
    let unlinked: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM data_issue WHERE issue = 'network_name_unlinked'",
    );
    assert_eq!(unlinked, 0);
}

// ---------- advice focus ----------

/// Seed firms from JSON, each given the three scope services (added to any
/// it lists) so it is loaded.
fn firms_json(mut v: serde_json::Value) -> Vec<SeedFirm> {
    for firm in v.as_array_mut().unwrap() {
        let services = firm
            .as_object_mut()
            .unwrap()
            .entry("services")
            .or_insert_with(|| serde_json::json!([]));
        for s in SCOPE_SERVICES {
            services.as_array_mut().unwrap().push(s.into());
        }
    }
    serde_json::from_value(v).unwrap()
}

#[test]
fn advice_labels_in_plain_words() {
    use crate::build::advice_label;
    assert_eq!(advice_label::<&str>(&[]), "Pure advice");
    // Corporate advisory, insurance and mortgages don't count.
    assert_eq!(
        advice_label(&["ADVISORY", "CORPORATE_ADVISORY", "INSURANCE", "MORTGAGES"]),
        "Pure advice"
    );
    assert_eq!(advice_label(&["ACCOUNTANT"]), "Advice + accountancy");
    assert_eq!(advice_label(&["LEGAL"]), "Advice + legal");
    assert_eq!(advice_label(&["SOFTWARE"]), "Advice + software");
    // Always accountancy, legal, software, whatever the seed's order.
    assert_eq!(
        advice_label(&["LEGAL", "ACCOUNTANT"]),
        "Advice + accountancy and legal"
    );
    assert_eq!(
        advice_label(&["SOFTWARE", "LEGAL", "ACCOUNTANT"]),
        "Advice + accountancy, legal and software"
    );
}

#[test]
fn advice_focus_pure_or_not() {
    let firms = firms_json(serde_json::json!([
        { "regulatoryNumber": "1", "regulatoryStatus": "Authorised",
          "services": ["INSURANCE", "MORTGAGES", "OTHER"] },
        { "regulatoryNumber": "2", "regulatoryStatus": "Authorised",
          "services": ["LEGAL", "CORPORATE_ADVISORY"] },
        { "regulatoryNumber": "3", "regulatoryStatus": "Appointed Representative",
          "network": { "name": "Stub Net", "regulatoryNumber": "9" }, "services": ["SOFTWARE"] },
        { "regulatoryNumber": "4", "regulatoryStatus": "Authorised", "services": [] },
        { "regulatoryNumber": "5", "regulatoryStatus": "Authorised", "services": ["LEGAL", "ACCOUNTANT"] },
        // Corporate advisory alone doesn't make a firm non-pure.
        { "regulatoryNumber": "6", "regulatoryStatus": "Authorised",
          "services": ["CORPORATE_ADVISORY", "INSURANCE"] },
    ]));
    let mut conn = Connection::open_in_memory().unwrap();
    let summary = load(&mut conn, firms).unwrap();
    let focus = |frn: &str| -> (Option<String>, Option<String>) {
        conn.query_row(
            "SELECT advice_focus, advice_label FROM firm WHERE frn = ?1",
            [frn],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    };
    let pure = (Some("pure".to_string()), Some("Pure advice".to_string()));
    let mixed = |label: &str| (Some("mixed".to_string()), Some(label.to_string()));
    assert_eq!(focus("1"), pure);
    assert_eq!(focus("2"), mixed("Advice + legal"));
    assert_eq!(focus("3"), mixed("Advice + software"));
    assert_eq!(focus("4"), pure);
    assert_eq!(focus("5"), mixed("Advice + accountancy and legal"));
    assert_eq!(focus("6"), pure);
    // Network stub: no services in the seed, so no advice focus.
    assert_eq!(focus("9"), (None, None));
    // No other_services column comes back.
    let other: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('firm') WHERE name = 'other_services'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(other, 0);
    assert_eq!((summary.pure_advice, summary.non_pure_advice), (3, 3));
    assert_eq!(
        summary.pure_advice + summary.non_pure_advice,
        summary.firms_loaded
    );
    let text = summary.to_string();
    assert!(
        text.contains("Advice focus (seed firms; non-pure: services include any of ACCOUNTANT, LEGAL, SOFTWARE):\n        3  pure\n        3  non-pure"),
        "{text}"
    );
}

// ---------- people, snapshots, movements ----------

/// An empty database with the schema, firms F1-F4, and people P1-P9.
fn people_db() -> Connection {
    let firms = firms_json(serde_json::json!(["F1", "F2", "F3", "F4"].map(
        |f| serde_json::json!({
            "regulatoryNumber": f, "regulatoryStatus": "Authorised", "employeeCount": 40
        })
    )));
    let mut conn = Connection::open_in_memory().unwrap();
    load(&mut conn, firms).unwrap();
    for i in 1..=9 {
        conn.execute(
            "INSERT INTO person (irn, name, status) VALUES (?1, ?2, 'Active')",
            [format!("P{i}"), format!("Person {i}")],
        )
        .unwrap();
    }
    conn
}

fn add_role(
    conn: &Connection,
    irn: &str,
    frn: &str,
    cf: bool,
    from: Option<&str>,
    to: Option<&str>,
) {
    conn.execute(
        "INSERT INTO person_role (irn, frn, role, is_client_facing, status, effective_from, effective_to)
         VALUES (?1, ?2, ?3, ?4, 'Active', ?5, ?6)",
        rusqlite::params![irn, frn, if cf { "CF30 Customer" } else { "SMF16 Compliance Oversight" }, cf, from, to],
    )
    .unwrap();
}

fn snap(irn: &str, frn: &str, cf: bool) -> people::SnapshotRole {
    people::SnapshotRole {
        irn: irn.into(),
        frn: frn.into(),
        role: Some(
            if cf {
                "CF30 Customer"
            } else {
                "SMF16 Compliance Oversight"
            }
            .into(),
        ),
        is_client_facing: cf,
        status: Some("Active".into()),
    }
}

/// irn, type, from_frn, to_frn, effective_date
type MovementRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn movements(conn: &Connection) -> Vec<MovementRow> {
    conn.prepare(
        "SELECT irn, type, from_frn, to_frn, effective_date FROM movement ORDER BY irn, type, movement_id",
    )
    .unwrap()
    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

#[test]
fn movements_between_two_snapshots() {
    let conn = people_db();
    let s = |v: &str| Some(v.to_string());
    // Previous snapshot (2026-01-01), as an earlier build stored it.
    people::insert_snapshot(
        &conn,
        "2026-01-01",
        "test",
        &[
            snap("P1", "F1", true),  // moves F1 -> F2 within 90 days (role dates)
            snap("P2", "F1", true),  // leaves F1, joins F3 131 days later: left + joined
            snap("P4", "F2", true),  // leaves (gone from the latest)
            snap("P5", "F3", false), // not client-facing either time: no movement
            snap("P6", "F3", true),  // stays
            snap("P7", "F1", true),  // moves F1 -> F4, no role dates: snapshot gap (31 days)
            snap("P8", "F4", true),  // stops being client-facing at F4: left
        ],
    )
    .unwrap();
    add_role(
        &conn,
        "P1",
        "F1",
        true,
        Some("2019-01-01"),
        Some("2026-01-05"),
    );
    add_role(&conn, "P1", "F2", true, Some("2026-01-20"), None);
    add_role(
        &conn,
        "P2",
        "F1",
        true,
        Some("2018-01-01"),
        Some("2025-09-01"),
    );
    add_role(&conn, "P2", "F3", true, Some("2026-01-10"), None);
    add_role(&conn, "P3", "F2", true, Some("2026-01-15"), None); // joins
    add_role(
        &conn,
        "P4",
        "F2",
        true,
        Some("2015-01-01"),
        Some("2026-01-25"),
    );
    add_role(&conn, "P5", "F4", false, Some("2020-01-01"), None);
    add_role(&conn, "P6", "F3", true, Some("2016-01-01"), None);
    add_role(&conn, "P6", "F3", false, Some("2016-01-01"), None); // two roles, one person
    add_role(&conn, "P7", "F4", true, None, None);
    add_role(&conn, "P8", "F4", false, Some("2020-01-01"), None);
    add_role(&conn, "P9", "F3", true, Some("2026-01-31"), None); // joins

    let summary = people::process(&conn, "2026-02-01", "test", Ok(())).unwrap();
    assert_eq!(
        summary.outcome,
        Some(people::SnapshotOutcome::Appended(2, "2026-02-01".into()))
    );
    assert_eq!(
        summary.period,
        Some(("2026-01-01".into(), "2026-02-01".into()))
    );
    assert_eq!(
        movements(&conn),
        vec![
            (
                "P1".into(),
                "moved".into(),
                s("F1"),
                s("F2"),
                s("2026-01-20")
            ),
            ("P2".into(), "joined".into(), None, s("F3"), s("2026-01-10")),
            ("P2".into(), "left".into(), s("F1"), None, s("2025-09-01")),
            ("P3".into(), "joined".into(), None, s("F2"), s("2026-01-15")),
            ("P4".into(), "left".into(), s("F2"), None, s("2026-01-25")),
            (
                "P7".into(),
                "moved".into(),
                s("F1"),
                s("F4"),
                s("2026-02-01")
            ),
            ("P8".into(), "left".into(), s("F4"), None, s("2026-02-01")),
            ("P9".into(), "joined".into(), None, s("F3"), s("2026-01-31")),
        ]
    );
    assert_eq!(
        summary.period_movements,
        vec![
            ("moved".to_string(), 2),
            ("joined".to_string(), 3),
            ("left".to_string(), 3)
        ]
    );
    let name: String = one(&conn, "SELECT name FROM movement WHERE irn = 'P1'");
    assert_eq!(name, "Person 1");

    // Per firm: (joined, left, moved_in, moved_out), moves included.
    let per_firm = |frn: &str| -> (i64, i64, i64, i64) {
        conn.query_row(
            "SELECT joined, left_firm, moved_in, moved_out FROM firm_movement WHERE frn = ?1",
            [frn],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap()
    };
    assert_eq!(per_firm("F1"), (0, 3, 0, 2));
    assert_eq!(per_firm("F2"), (2, 1, 1, 0));
    assert_eq!(per_firm("F3"), (2, 0, 0, 0));
    assert_eq!(per_firm("F4"), (1, 1, 1, 0));
    let period: (String, String) = conn
        .query_row(
            "SELECT period_start, period_end FROM firm_movement LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(period, ("2026-01-01".into(), "2026-02-01".into()));

    // Client-facing counts: distinct current client-facing people; firms
    // with role data only (F1's roles have all ended: 0).
    let cf = |frn: &str| -> (Option<i64>, String) {
        conn.query_row(
            "SELECT client_facing_count, client_facing_source FROM firm WHERE frn = ?1",
            [frn],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    };
    assert_eq!(cf("F1"), (Some(0), "counted_from_roles".into()));
    assert_eq!(cf("F2"), (Some(2), "counted_from_roles".into()));
    assert_eq!(cf("F3"), (Some(3), "counted_from_roles".into()));
    assert_eq!(cf("F4"), (Some(1), "counted_from_roles".into()));
    assert_eq!((summary.firms_counted, summary.client_facing_total), (4, 6));

    // The last collection run had errors: no snapshot (so nobody reads as
    // leaving), and the movements found already aren't found twice.
    let again = people::process(
        &conn,
        "2026-02-02",
        "test",
        Err("last collection run (#3) had 2 errors".into()),
    )
    .unwrap();
    assert_eq!(
        again.outcome,
        Some(people::SnapshotOutcome::Skipped(
            "last collection run (#3) had 2 errors".into()
        ))
    );
    assert_eq!(again.snapshots, 2);
    assert!(
        again
            .to_string()
            .contains("this build: skipped (last collection run (#3) had 2 errors)")
    );
    assert_eq!(movements(&conn).len(), 8);
    assert_eq!(per_firm("F1"), (0, 3, 0, 2));
}

#[test]
fn no_roles_no_snapshot_and_no_counts() {
    let (conn, _) = sample_db();
    let summary = people::process(&conn, "2026-02-01", "test", Ok(())).unwrap();
    assert_eq!(
        summary.outcome,
        Some(people::SnapshotOutcome::Skipped("no role data".into()))
    );
    assert_eq!(summary.period, None);
    let n: i64 = one(&conn, "SELECT COUNT(*) FROM snapshot");
    assert_eq!(n, 0);
    // Headcount (seed employeeCount) is never used as a client-facing count.
    let n: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm WHERE client_facing_count IS NOT NULL OR client_facing_source <> 'none'",
    );
    assert_eq!(n, 0);
    assert!(
        summary
            .to_string()
            .contains("this build: skipped (no role data)")
    );
}

#[test]
fn snapshots_and_movements_carry_over_between_builds() {
    let dir = temp_dir("carry");
    let previous = dir.join("market.sqlite");
    {
        let conn = Connection::open(&previous).unwrap();
        conn.execute_batch(schema::SCHEMA).unwrap();
        people::insert_snapshot(&conn, "2026-01-01", "test", &[snap("P1", "F1", true)]).unwrap();
        conn.execute(
            "INSERT INTO movement (detected_at, irn, name, type, from_frn, to_frn, effective_date)
             VALUES ('2026-01-01', 'P0', 'Old Mover', 'left', 'F3', NULL, '2025-12-20')",
            [],
        )
        .unwrap();
    }
    let conn = people_db();
    people::carry_over(&conn, &previous).unwrap();
    add_role(&conn, "P1", "F2", true, Some("2026-01-10"), None);
    add_role(
        &conn,
        "P1",
        "F1",
        true,
        Some("2020-01-10"),
        Some("2026-01-09"),
    );
    let summary = people::process(&conn, "2026-02-01", "test", Ok(())).unwrap();
    assert_eq!(summary.snapshots, 2);
    assert_eq!(
        movements(&conn)
            .into_iter()
            .map(|m| (m.0, m.1))
            .collect::<Vec<_>>(),
        vec![
            ("P0".to_string(), "left".to_string()),
            ("P1".to_string(), "moved".to_string())
        ]
    );
    // A missing previous database is fine (first build).
    people::carry_over(&conn, &dir.join("missing.sqlite")).unwrap();
    let _ = fs::remove_dir_all(&dir);
}

// ---------- demo database ----------

const DEMO_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/demo");

#[test]
fn demo_database_from_fixture() {
    let (firms, demo_people) = demo::read(Path::new(DEMO_DIR)).unwrap();
    let mut conn = Connection::open_in_memory().unwrap();
    let summary = demo::load_demo(&mut conn, firms, &demo_people).unwrap();

    let is_demo: i64 = one(&conn, "SELECT value FROM build_stat WHERE key = 'is_demo'");
    assert_eq!(is_demo, 1);
    // Invented only: firm IDs DEMO-F... / DEMO-N... (never numeric, so never
    // a real FRN), IRNs start DEMO, no postcodes.
    let n: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm WHERE frn NOT GLOB 'DEMO-[FN][0-9][0-9][0-9]'
            OR postcode IS NOT NULL",
    );
    assert_eq!(n, 0);
    let n: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM person WHERE irn NOT LIKE 'DEMO%'",
    );
    assert_eq!(n, 0);
    let (firms, networks, people): (i64, i64, i64) = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM firm WHERE is_network = 0),
                    (SELECT COUNT(*) FROM firm WHERE is_network = 1),
                    (SELECT COUNT(*) FROM person)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!((firms, networks), (40, 2));
    assert!((190..=210).contains(&people), "{people} people");
    // Every firm placed at its invented coordinates, with a region.
    let n: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm WHERE has_location = 1 AND region IS NOT NULL
           AND location_source = 'demo_invented' AND latitude BETWEEN 49.8 AND 60.9
           AND longitude BETWEEN -8.7 AND 1.8",
    );
    assert_eq!(n, 42);

    // Two snapshots a month apart: 15 moves, 5 joiners, 5 leavers, plus
    // one adviser who left and joined 116 days apart (left + joined).
    let p = summary.people.as_ref().unwrap();
    assert_eq!(p.snapshots, 2);
    assert_eq!(p.period, Some(("2026-10-15".into(), "2026-11-15".into())));
    assert_eq!(
        p.period_movements,
        vec![
            ("moved".to_string(), 15),
            ("joined".to_string(), 6),
            ("left".to_string(), 5 + 1)
        ]
    );
    let gap: Vec<(String, Option<String>, Option<String>, String)> = conn
        .prepare(
            "SELECT type, from_frn, to_frn, effective_date FROM movement
             WHERE irn = (SELECT irn FROM person_role WHERE effective_to = '2026-07-10')
             ORDER BY type",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        gap,
        vec![
            (
                "joined".into(),
                None,
                Some("DEMO-F020".into()),
                "2026-11-03".into()
            ),
            (
                "left".into(),
                Some("DEMO-F010".into()),
                None,
                "2026-07-10".into()
            ),
        ]
    );

    // The accountancy with 90 staff (seed, kept for reference) and one adviser.
    let (advisers, staff, label): (i64, i64, String) = conn
        .query_row(
            "SELECT f.client_facing_count, e.employee_count_estimate, f.advice_label
             FROM firm f JOIN seed_extra e ON e.frn = f.frn WHERE f.frn = 'DEMO-F007'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (advisers, staff, label.as_str()),
        (1, 90, "Advice + accountancy")
    );
    // Every size band has a firm: 1, 2-5, 6-10, 11-50, 50+ (and some 0).
    for (lo, hi) in [(0, 0), (1, 1), (2, 5), (6, 10), (11, 50), (51, 10_000)] {
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM firm WHERE client_facing_count BETWEEN ?1 AND ?2",
                [lo, hi],
                |r| r.get(0),
            )
            .unwrap();
        assert!(n > 0, "no firm with {lo}-{hi} advisers");
    }
    // A firm with no role data keeps no count (never the headcount).
    let n: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm WHERE client_facing_count IS NULL AND client_facing_source = 'none'",
    );
    assert!(n >= 1);
    let search: usize = summary.search_indexed.unwrap();
    assert_eq!(search, 42);
}

#[test]
fn last_collection_run_must_finish_without_errors() {
    let dir = temp_dir("collection");
    let raw = dir.join("raw.sqlite");
    assert_eq!(
        people::last_collection(&raw),
        Err("no collection run recorded".into())
    );
    let conn = Connection::open(&raw).unwrap();
    conn.execute_batch(
        "CREATE TABLE collection_run (run_id INTEGER PRIMARY KEY AUTOINCREMENT, started_at TEXT NOT NULL,
                                      finished_at TEXT, requests_made INTEGER, errors INTEGER);",
    )
    .unwrap();
    assert_eq!(
        people::last_collection(&raw),
        Err("no collection run recorded".into())
    );
    let run = |finished: Option<&str>, errors: Option<i64>| {
        conn.execute(
            "INSERT INTO collection_run (started_at, finished_at, errors) VALUES ('t', ?1, ?2)",
            rusqlite::params![finished, errors],
        )
        .unwrap();
    };
    run(Some("t"), Some(0));
    assert_eq!(people::last_collection(&raw), Ok(()));
    run(None, None);
    assert_eq!(
        people::last_collection(&raw),
        Err("last collection run (#2) did not finish".into())
    );
    run(Some("t"), Some(3));
    assert_eq!(
        people::last_collection(&raw),
        Err("last collection run (#3) had 3 errors".into())
    );
    drop(conn);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn out_of_scope_seed_firms_are_not_loaded_but_stubs_stay() {
    let mut v = serde_json::json!([
        // In scope, linked to a stub.
        { "regulatoryNumber": "1", "regulatoryStatus": "Appointed Representative",
          "network": { "name": "Shared Net", "regulatoryNumber": "91" },
          "services": ["ADVISORY", "RETIREMENT_PLANNING", "INVESTMENT"] },
        // Out of scope: the only firm naming network 92; also a seed network
        // (firm 4 names it) that is itself out of scope.
        { "regulatoryNumber": "2", "regulatoryStatus": "Appointed Representative",
          "postcode": "ZZ1 1AA, ZZ1 1AB",
          "network": { "name": "Lonely Net", "regulatoryNumber": "92" },
          "services": ["MORTGAGES", "INSURANCE"] },
        { "regulatoryNumber": "3", "regulatoryStatus": "Authorised", "services": [] },
        { "regulatoryNumber": "4", "regulatoryStatus": "Appointed Representative",
          "network": { "name": "Firm Three", "regulatoryNumber": "3" },
          "services": ["ADVISORY", "RETIREMENT_PLANNING", "INVESTMENT"] },
    ]);
    let firms: Vec<SeedFirm> = serde_json::from_value(v.take()).unwrap();
    let mut conn = Connection::open_in_memory().unwrap();
    let summary = load(&mut conn, firms).unwrap();
    let list = |sql: &str| -> Vec<String> {
        conn.prepare(sql)
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    // Firms 2 and 3 aren't loaded at all; both stubs (91, 92) are.
    assert_eq!(
        list("SELECT frn FROM firm ORDER BY frn"),
        ["1", "4", "91", "92"]
    );
    for table in ["firm_contact", "firm_service", "seed_extra", "data_issue"] {
        let n: i64 = one(
            &conn,
            &format!("SELECT COUNT(*) FROM {table} WHERE frn IN ('2', '3')"),
        );
        assert_eq!(n, 0, "{table}");
    }
    // Links: only loaded firms, to loaded networks (firm 4's network, 3,
    // wasn't loaded).
    assert_eq!(
        list("SELECT member_frn || '>' || network_frn FROM network_member ORDER BY 1"),
        ["1>91"]
    );
    assert_eq!(summary.firms_loaded, 2);
    assert_eq!(summary.network_stubs, 2);
    assert_eq!(summary.multi_postcode, 0);
    // Nothing about excluded firms is recorded or printed.
    let text = summary.to_string();
    assert!(!text.to_lowercase().contains("scope"), "{text}");
    assert!(
        list("SELECT name FROM pragma_table_info('firm')")
            .iter()
            .all(|c| c != "in_scope")
    );
}

/// member, effective_from, effective_to, member_name, link_source
type LinkRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

/// Register replies on top of the sample seed, as `build --fca` loads them.
#[test]
fn register_replies_fill_the_data_model() {
    use crate::collect::store::RawStore;
    use register::{CLIENT_FACING_WORKPLACE, LINK_FCA_AR};
    let dir = temp_dir("register");
    let raw = dir.join("raw-mock.sqlite");
    let store = RawStore::open(&raw).unwrap();
    let base = "http://127.0.0.1:4010/services/V0.1/";
    let save = |path: &str, body: serde_json::Value| {
        store
            .save(&format!("{base}{path}"), 200, &body.to_string())
            .unwrap()
    };
    let reply = |data: serde_json::Value| {
        serde_json::json!({ "Status": "FSR-API-02-01-00", "ResultInfo": { "page": "1" },
                            "Message": "Ok", "Data": data })
    };
    let fixture = |name: &str| -> serde_json::Value {
        serde_json::from_str(
            &fs::read_to_string(format!(
                "{}/tests/fixtures/fca/{name}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        )
        .unwrap()
    };
    let details = |name: &str, status: &str, since: &str, ch: &str| {
        reply(
            serde_json::json!([{ "Organisation Name": name, "Status": status,
            "Status Effective Date": since, "Companies House Number": ch,
            "Client Money Permission": "" }]),
        )
    };
    save(
        "Firm/900002",
        details(
            "Example Network Ltd",
            "Authorised",
            "01/02/2010",
            "01234567",
        ),
    );
    save(
        "Firm/900003",
        details(
            "Example AR Ltd",
            "Appointed Representative",
            "03/04/2015",
            "",
        ),
    );
    // Unknown to the register.
    save(
        "Firm/900001",
        serde_json::json!({ "Status": "FSR-API-02-01-11", "ResultInfo": null,
                            "Message": "No data found", "Data": null }),
    );
    let address = |kind: &str, line: &str, phone: &str| {
        serde_json::json!({ "Address Type": kind, "Address Line 1": line, "Address Line 2": "",
            "Address Line 3": "", "Address Line 4": "", "Town": "Leeds", "County": "",
            "Postcode": "ls1 1aa; LS2 2BB", "Country": "United Kingdom", "Phone Number": phone,
            "Website Address": "www.example-ar.co.uk" })
    };
    save(
        "Firm/900003/Address",
        reply(serde_json::json!([
            address("Complaints Contact", "Unit 2", "0113 496 0001"),
            address("Principal Place of Business", "1 High St", "0113 496 0000"),
        ])),
    );
    save(
        "Firm/900003/Names",
        reply(
            serde_json::json!([{ "Current Names": [{ "Effective From": "01/01/2016",
            "Status": "Trading", "Name": "Example Advice" }], "Previous Names": [] }]),
        ),
    );
    save(
        "Firm/900003/Permissions",
        fixture("firm-permissions-06.json"),
    );
    let ar = |frn: &str, name: &str, term: Option<&str>| {
        let mut r = serde_json::json!({ "FRN": frn, "Name": name, "Effective Date": "05/06/2007",
            "Principal FRN": "900002", "URL": "" });
        if let Some(t) = term {
            r["Termination Date"] = t.into();
        }
        r
    };
    save(
        "Firm/900002/AR?pgnp=1",
        serde_json::json!({ "Data": {
            "CurrentAppointedRepresentatives": [ar("900003", "Example AR Ltd", None)],
            "PreviousAppointedRepresentatives": [ar("900099", "Old Member Ltd", Some("16/09/2008"))] },
            "Message": "Ok", "ResultInfo": { "page": "1", "per_page": "10", "total_count": "1" },
            "Status": "FSR-API-05-04-00" }),
    );
    let listed = |irns: &[&str]| {
        reply(serde_json::Value::Array(
            irns.iter()
                .map(|i| serde_json::json!({ "IRN": i, "Name": "N", "Status": "Approved by regulator" }))
                .collect(),
        ))
    };
    save(
        "Firm/900003/Individuals?pgnp=1",
        listed(&["EXM00001", "EXM00002"]),
    );
    save("Firm/900002/Individuals?pgnp=1", listed(&["EXM00002"]));
    let person = |irn: &str, name: &str, firm: &str| {
        reply(
            serde_json::json!([{ "Details": { "Status": "Approved by regulator",
            "Disciplinary History": "", "Roles & Activities": "", "IRN": irn,
            "Commonly Used Name": "", "Full Name": name },
            "Workplace Location 1": { "Firm Name": firm, "Location 1": "Leeds" } }]),
        )
    };
    // Matched however the name is written.
    save(
        "Individuals/EXM00001",
        person("EXM00001", "Ann Example", "EXAMPLE AR LTD."),
    );
    save(
        "Individuals/EXM00002",
        person("EXM00002", "Bob Example", "Example Network Ltd"),
    );
    // Disciplinary history (collect --extras): one record for 900003, an
    // empty list for 900002.
    save(
        "Firm/900003/DisciplinaryHistory",
        reply(serde_json::json!([{ "Action": "Final Notice", "Date": "01/02/2020" }])),
    );
    save(
        "Firm/900002/DisciplinaryHistory",
        reply(serde_json::Value::Null),
    );
    drop(store);

    let (mut conn, _) = sample_db();
    let mut s = register::apply(&mut conn, &raw).unwrap();
    assert_eq!(s.disciplinary, 1);
    assert_eq!(
        one::<String>(&conn, "SELECT frn || ':' || detail FROM firm_disciplinary"),
        r#"900003:{"Action":"Final Notice","Date":"01/02/2020"}"#
    );
    assert_eq!(
        one::<i64>(
            &conn,
            "SELECT value FROM build_stat WHERE key = 'disciplinary_collected'"
        ),
        2
    );
    people::process(&conn, "2026-12-10", people::SNAPSHOT_FROM_ROLES, Ok(())).unwrap();
    register::finish(&conn, &mut s).unwrap();

    assert!(s.is_mock);
    assert_eq!(
        one::<i64>(&conn, "SELECT value FROM build_stat WHERE key = 'is_mock'"),
        1
    );
    assert_eq!((s.firms_updated, s.not_on_register), (2, 1));
    assert_eq!(
        issues(&conn, register::ISSUE_NOT_ON_REGISTER)
            .into_iter()
            .map(|(f, _)| f)
            .collect::<Vec<_>>(),
        vec!["900001"]
    );

    // Firm details.
    let firm: (String, String, String, Option<String>) = conn
        .query_row(
            "SELECT name, status, authorised_since, companies_house_number FROM firm WHERE frn = '900003'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        firm,
        (
            "Example AR Ltd".into(),
            "Appointed Representative".into(),
            "2015-04-03".into(),
            None
        )
    );
    assert_eq!(
        one::<String>(
            &conn,
            "SELECT companies_house_number FROM firm WHERE frn = '900002'"
        ),
        "01234567"
    );

    // Every address with its type, the Principal Place of Business first;
    // its postcode places the firm.
    let contacts: Vec<(String, String, String)> = conn
        .prepare("SELECT address_type, address_lines, phone FROM firm_contact WHERE frn = '900003' ORDER BY rowid")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        contacts,
        vec![
            (
                "Principal Place of Business".into(),
                "1 High St".into(),
                "0113 496 0000".into()
            ),
            (
                "Complaints Contact".into(),
                "Unit 2".into(),
                "0113 496 0001".into()
            ),
        ]
    );
    assert_eq!(
        one::<String>(&conn, "SELECT postcode FROM firm WHERE frn = '900003'"),
        "LS1 1AA"
    );

    // Names and permissions.
    assert_eq!(
        one::<String>(
            &conn,
            "SELECT group_concat(name_type || ':' || name, '|') FROM firm_name WHERE frn = '900003'"
        ),
        "Registered:Example AR Ltd|Trading:Example Advice"
    );
    assert_eq!(
        one::<i64>(
            &conn,
            "SELECT COUNT(*) FROM firm_permission WHERE frn = '900003'"
        ),
        2
    );

    // Network links: current and previous from the AR list; the seed's
    // name-inferred link to 900006 is replaced; only current links count.
    let links: Vec<LinkRow> = conn
        .prepare(
            "SELECT member_frn, effective_from, effective_to, member_name, link_source
             FROM network_member WHERE network_frn = '900002' ORDER BY member_frn",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        links,
        vec![
            (
                "900003".into(),
                Some("2007-06-05".into()),
                None,
                Some("Example AR Ltd".into()),
                LINK_FCA_AR.into()
            ),
            (
                "900099".into(),
                Some("2007-06-05".into()),
                Some("2008-09-16".into()),
                Some("Old Member Ltd".into()),
                LINK_FCA_AR.into()
            ),
        ]
    );
    assert_eq!(
        one::<String>(
            &conn,
            "SELECT group_concat(member_frn) FROM current_network_member WHERE network_frn = '900002'"
        ),
        "900003"
    );

    // People, their firms, and Workplace Location 1 as client-facing.
    assert_eq!(
        (s.people, s.people_two_plus_firms, s.person_links),
        (2, 1, 3)
    );
    let roles: Vec<(String, String, bool, String)> = conn
        .prepare("SELECT irn, frn, is_client_facing, status FROM person_role ORDER BY irn, frn")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let ok = "Approved by regulator".to_string();
    assert_eq!(
        roles,
        vec![
            ("EXM00001".into(), "900003".into(), true, ok.clone()),
            ("EXM00002".into(), "900002".into(), true, ok.clone()),
            ("EXM00002".into(), "900003".into(), false, ok),
        ]
    );
    let counts: Vec<(String, i64, String)> = conn
        .prepare(
            "SELECT frn, client_facing_count, client_facing_source FROM firm
             WHERE client_facing_count IS NOT NULL ORDER BY frn",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        counts,
        vec![
            ("900002".into(), 1, CLIENT_FACING_WORKPLACE.into()),
            ("900003".into(), 1, CLIENT_FACING_WORKPLACE.into()),
        ]
    );
    assert_eq!(s.firms_with_client_facing_count, 2);
    assert_eq!(
        one::<String>(&conn, "SELECT name FROM person WHERE irn = 'EXM00001'"),
        "Ann Example"
    );
    // Two addresses, still one search entry per firm.
    let firms: i64 = one(&conn, "SELECT COUNT(*) FROM firm");
    assert_eq!(crate::search::build_index(&conn).unwrap() as i64, firms);
    let _ = fs::remove_dir_all(&dir);
}

const ONBOARDED: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/onboarded/onboarded-firms"
);

async fn build_with_onboarded(tag: &str, ext: &str) -> (PathBuf, Summary) {
    let dir = temp_dir(tag);
    let mut opts = offline_opts(Path::new(SAMPLE), &dir);
    opts.onboarded = Some(crate::onboarded::Source::File {
        path: PathBuf::from(format!("{ONBOARDED}.{ext}")),
    });
    let summary = run(&opts).await.unwrap();
    (dir, summary)
}

fn statuses(conn: &Connection) -> Vec<(String, String, i64, i64, Option<String>)> {
    conn.prepare(
        "SELECT frn, status, firm_count, active_adviser_count, first_signed_up
         FROM obsidian_status ORDER BY frn",
    )
    .unwrap()
    .query_map([], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
    })
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

#[tokio::test]
async fn onboarded_list_joins_by_trimmed_frn() {
    let (dir, summary) = build_with_onboarded("onboarded", "json").await;
    let report = summary.to_string();
    assert!(
        report.contains("FRNs matching no firm: 1\n    9800001  CUSTOMER"),
        "{report}"
    );
    let o = summary.obsidian.unwrap().unwrap();
    assert_eq!(o.rows, 6);
    assert_eq!(o.matched, 4);
    assert_eq!(o.duplicate_frns, vec!["900001".to_string()]);
    assert_eq!(o.unmatched, vec![("9800001".into(), "CUSTOMER".into())]);
    assert_eq!(o.unexpected_status, 0);
    // 900002 is a network (" 900002 " in the list): its members 900003
    // (a customer itself) and 900006 (FORMER).
    let nets: Vec<(&str, &str)> = o
        .network_frns
        .iter()
        .map(|(f, _, s)| (f.as_str(), s.as_str()))
        .collect();
    assert_eq!(nets, [("900002", "CUSTOMER")]);
    assert_eq!(o.ars_network_customer, 2);
    assert_eq!(o.ars_network_customer_not_self, 1);

    let conn = Connection::open(dir.join("market.sqlite")).unwrap();
    let rows = statuses(&conn);
    // Every firm has a row; firms not in the list are NONE.
    assert_eq!(
        rows.len() as i64,
        one::<i64>(&conn, "SELECT COUNT(*) FROM firm")
    );
    let get = |frn: &str| rows.iter().find(|r| r.0 == frn).unwrap().clone();
    assert_eq!(
        get("900002"),
        (
            "900002".into(),
            "CUSTOMER".into(),
            2,
            4,
            Some("2026-03-14".into())
        )
    );
    // The first row for a repeated FRN wins.
    assert_eq!(get("900001").1, "SIGNING_UP");
    assert_eq!(get("900006").1, "FORMER");
    assert_eq!(get("900003").1, "CUSTOMER");
    assert_eq!(get("900009"), ("900009".into(), "NONE".into(), 0, 0, None));
    assert_eq!(
        one::<i64>(
            &conn,
            "SELECT COUNT(*) FROM obsidian_status WHERE status = 'NONE'"
        ),
        rows.len() as i64 - 4
    );
    assert_eq!(
        one::<String>(&conn, "SELECT frn FROM obsidian_unmatched"),
        "9800001"
    );
    let stat = |k: &str| {
        conn.query_row("SELECT value FROM build_stat WHERE key = ?1", [k], |r| {
            r.get::<_, rusqlite::types::Value>(0)
        })
        .unwrap()
    };
    use rusqlite::types::Value as V;
    assert!(
        matches!(stat("onboarded_source"), V::Text(s) if s.starts_with("file (") && s.ends_with("onboarded-firms.json)"))
    );
    assert!(
        matches!(stat("onboarded_fetched_at"), V::Text(s) if s.len() == 20 && s.ends_with('Z'))
    );
    assert_eq!(stat("onboarded_is_mock"), V::Integer(0));
    assert_eq!(stat("onboarded_matched"), V::Integer(4));
    assert_eq!(stat("onboarded_unmatched"), V::Integer(1));
    assert_eq!(stat("onboarded_network_frns"), V::Integer(1));
    assert_eq!(stat("onboarded_ars_network_customer"), V::Integer(2));
    assert_eq!(
        stat("onboarded_ars_network_customer_not_self"),
        V::Integer(1)
    );
    drop(conn);
    fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn csv_file_gives_the_same_table_as_json() {
    let (a, _) = build_with_onboarded("onboarded-json", "json").await;
    let (b, _) = build_with_onboarded("onboarded-csv", "csv").await;
    let ca = Connection::open(a.join("market.sqlite")).unwrap();
    let cb = Connection::open(b.join("market.sqlite")).unwrap();
    assert_eq!(statuses(&ca), statuses(&cb));
    drop((ca, cb));
    fs::remove_dir_all(&a).unwrap();
    fs::remove_dir_all(&b).unwrap();
}

#[tokio::test]
async fn first_build_with_unreadable_list_sets_every_firm_unknown() {
    let dir = temp_dir("onboarded-missing");
    let mut opts = offline_opts(Path::new(SAMPLE), &dir);
    opts.onboarded = Some(crate::onboarded::Source::File {
        path: dir.join("nope.json"),
    });
    let summary = run(&opts).await.unwrap();
    let report = summary.to_string();
    assert!(report.contains("every firm UNKNOWN"), "{report}");
    let err = summary.obsidian.as_ref().unwrap().as_ref().unwrap_err();
    assert!(err.starts_with("couldn't load the onboarded list"), "{err}");
    let conn = Connection::open(&opts.out).unwrap();
    // Every firm UNKNOWN (not NONE), nothing unmatched.
    assert_eq!(
        one::<i64>(
            &conn,
            "SELECT COUNT(*) FROM obsidian_status WHERE status = 'UNKNOWN'"
        ),
        one::<i64>(&conn, "SELECT COUNT(*) FROM firm")
    );
    assert_eq!(
        one::<i64>(
            &conn,
            "SELECT COUNT(*) FROM obsidian_status WHERE status <> 'UNKNOWN'"
        ),
        0
    );
    assert_eq!(
        one::<i64>(&conn, "SELECT COUNT(*) FROM obsidian_unmatched"),
        0
    );
    assert_eq!(
        one::<String>(
            &conn,
            "SELECT value FROM build_stat WHERE key = 'onboarded_state'"
        ),
        "unknown"
    );
    assert_eq!(
        one::<i64>(
            &conn,
            "SELECT value FROM build_stat WHERE key = 'onboarded_stale'"
        ),
        0
    );
    assert_eq!(
        one::<i64>(
            &conn,
            "SELECT COUNT(*) FROM build_stat WHERE key = 'onboarded_fetched_at'"
        ),
        0
    );
    assert!(
        one::<String>(
            &conn,
            "SELECT value FROM build_stat WHERE key = 'onboarded_error'"
        )
        .contains("nope.json")
    );
    assert!(one::<i64>(&conn, "SELECT COUNT(*) FROM firm") > 0);
    drop(conn);
    fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn no_onboarded_source_leaves_the_table_empty() {
    let dir = temp_dir("onboarded-none");
    let opts = offline_opts(Path::new(SAMPLE), &dir);
    let summary = run(&opts).await.unwrap();
    assert!(
        summary
            .to_string()
            .contains("Obsidian status: not loaded: ONBOARDED_SOURCE not set")
    );
    let conn = Connection::open(&opts.out).unwrap();
    assert_eq!(one::<i64>(&conn, "SELECT COUNT(*) FROM obsidian_status"), 0);
    assert_eq!(
        one::<String>(
            &conn,
            "SELECT value FROM build_stat WHERE key = 'onboarded_source'"
        ),
        "none"
    );
    assert_eq!(
        one::<String>(
            &conn,
            "SELECT value FROM build_stat WHERE key = 'onboarded_state'"
        ),
        "off"
    );
    drop(conn);
    fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn failed_fetch_keeps_the_previous_status_table() {
    let (dir, _) = build_with_onboarded("onboarded-keep", "json").await;
    let out = dir.join("market.sqlite");
    let conn = Connection::open(&out).unwrap();
    let before = statuses(&conn);
    let first_fetch: String = one(
        &conn,
        "SELECT value FROM build_stat WHERE key = 'onboarded_fetched_at'",
    );
    let first_source: String = one(
        &conn,
        "SELECT value FROM build_stat WHERE key = 'onboarded_source'",
    );
    drop(conn);

    // Twice: a stale list is kept again by the next failing build.
    for _ in 0..2 {
        let mut opts = offline_opts(Path::new(SAMPLE), &dir);
        opts.onboarded = Some(crate::onboarded::Source::File {
            path: dir.join("nope.json"),
        });
        let summary = run(&opts).await.unwrap();
        let report = summary.to_string();
        assert!(
            report.contains("Obsidian status: KEPT FROM THE PREVIOUS BUILD: couldn't load"),
            "{report}"
        );
        let o = summary.obsidian.unwrap().unwrap();
        assert!(o.stale_reason.unwrap().contains("nope.json"));
        assert_eq!((o.matched, o.unmatched.len()), (4, 1));

        let conn = Connection::open(&out).unwrap();
        assert_eq!(statuses(&conn), before);
        assert_eq!(
            one::<String>(&conn, "SELECT frn FROM obsidian_unmatched"),
            "9800001"
        );
        let stat = |k: &str| {
            one::<rusqlite::types::Value>(
                &conn,
                &format!("SELECT value FROM build_stat WHERE key = '{k}'"),
            )
        };
        use rusqlite::types::Value as V;
        assert_eq!(stat("onboarded_stale"), V::Integer(1));
        assert_eq!(stat("onboarded_state"), V::Text("stale".into()));
        assert_eq!(stat("onboarded_fetched_at"), V::Text(first_fetch.clone()));
        assert_eq!(stat("onboarded_source"), V::Text(first_source.clone()));
        assert!(matches!(stat("onboarded_error"), V::Text(e) if e.contains("nope.json")));
    }

    // A later good fetch clears the stale mark.
    let mut opts = offline_opts(Path::new(SAMPLE), &dir);
    opts.onboarded = Some(crate::onboarded::Source::File {
        path: PathBuf::from(format!("{ONBOARDED}.csv")),
    });
    run(&opts).await.unwrap();
    let conn = Connection::open(&out).unwrap();
    assert_eq!(
        one::<i64>(
            &conn,
            "SELECT value FROM build_stat WHERE key = 'onboarded_stale'"
        ),
        0
    );
    assert_eq!(
        one::<i64>(
            &conn,
            "SELECT COUNT(*) FROM build_stat WHERE key = 'onboarded_error'"
        ),
        0
    );
    drop(conn);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn in_scope_needs_any_one_of_advisory_retirement_planning_or_investment() {
    use crate::build::{in_scope, is_loaded};
    let firm = |services: &[&str], status: &str| -> SeedFirm {
        serde_json::from_value(serde_json::json!({
            "regulatoryNumber": "1", "regulatoryStatus": status, "services": services,
        }))
        .unwrap()
    };
    for one in ["ADVISORY", "RETIREMENT_PLANNING", "INVESTMENT"] {
        assert!(in_scope(&firm(&[one], "Authorised")), "{one} alone");
        assert!(
            in_scope(&firm(&["MORTGAGES", one], "Authorised")),
            "{one} with others"
        );
    }
    assert!(in_scope(&firm(
        &["ADVISORY", "RETIREMENT_PLANNING", "INVESTMENT"],
        "Authorised"
    )));
    for out in [
        &[][..],
        &["MORTGAGES", "INSURANCE"],
        &["CORPORATE_ADVISORY"],
        &["advisory"],
    ] {
        assert!(!in_scope(&firm(out, "Authorised")), "{out:?}");
    }
    // The status rule is unchanged: in scope but closed is not loaded.
    assert!(is_loaded(&firm(&["INVESTMENT"], "Authorised")));
    assert!(!is_loaded(&firm(&["INVESTMENT"], "No longer authorised")));
    assert!(!is_loaded(&firm(
        &["INVESTMENT"],
        "Authorised - applied to cancel"
    )));
    assert!(!is_loaded(&firm(&["INVESTMENT"], "")));
}
