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
fn loads_firms_with_types_and_stub_network() {
    let (conn, s) = sample_db();
    assert_eq!(s.firms_loaded, 11);
    // 900002 (seed firm) plus stubs 999001, 999002, 999999.
    assert_eq!(s.networks_found, 4);
    assert_eq!(s.network_stubs, 3);
    assert_eq!(s.no_postcode, 1);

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
                "900005",
                TYPE_DA,
                false,
                Some(true),
                Some(false),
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
    let (conn, _) = sample_db();
    let contact: Vec<Option<String>> = conn
        .query_row(
            "SELECT address_lines, town, postcode, phone, website FROM firm_contact
             WHERE frn = '900005'",
            [],
            |r| (0..5).map(|i| r.get(i)).collect(),
        )
        .unwrap();
    assert_eq!(contact, vec![None; 5]);
    let fca_url: Option<String> = one(&conn, "SELECT fca_url FROM firm WHERE frn = '900005'");
    assert_eq!(fca_url, None);
}

#[test]
fn contacts_and_services() {
    let (conn, _) = sample_db();
    let contacts: i64 = one(
        &conn,
        "SELECT COUNT(*) FROM firm_contact WHERE address_type = 'seed_unspecified'",
    );
    assert_eq!(contacts, 11);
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
    }
}

#[tokio::test]
async fn run_writes_via_tmp_and_replaces_existing() {
    let dir = temp_dir("build-test");
    let opts = offline_opts(Path::new(SAMPLE), &dir);
    fs::write(&opts.out, b"old file").unwrap();

    let summary = run(&opts).await.unwrap();
    assert_eq!(summary.firms_loaded, 11);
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
    assert_eq!(s.no_postcode, 1);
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
    let firms: Vec<SeedFirm> = serde_json::from_value(serde_json::json!([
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
        // Closed DA naming a network that doesn't resolve (name only).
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
    ]))
    .unwrap();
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
                "800004".into(),
                "status: No longer authorised; network: Nowhere Network".into()
            ),
            (
                "800006".into(),
                "status: Authorised; network: Conflict Net Ltd".into()
            ),
        ]
    );
    assert_eq!(
        summary.status_network_conflict,
        vec![("Authorised".into(), 2), ("No longer authorised".into(), 1)]
    );
    let stat: i64 = one(
        &conn,
        "SELECT value FROM build_stat WHERE key = 'status_network_conflict'",
    );
    assert_eq!(stat, 3);
    assert!(
        summary
            .to_string()
            .contains("Directly authorised firms with a network (status_network_conflict): 3")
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
