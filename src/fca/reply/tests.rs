//! Parser tests on the kit's sample replies (tests/fixtures/fca).

use super::*;

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/fca/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn reply(name: &str) -> Reply {
    parse(&fixture(name)).unwrap()
}

#[test]
fn values_from_strings() {
    use serde_json::json;
    assert_eq!(text(Some(&json!(""))), None);
    assert_eq!(text(Some(&json!("  "))), None);
    assert_eq!(text(Some(&json!(null))), None);
    assert_eq!(text(None), None);
    assert_eq!(text(Some(&json!(" Bristol "))), Some("Bristol".into()));
    assert_eq!(text(Some(&json!(12))), Some("12".into()));
    assert_eq!(number(Some(&json!("1544"))), Some(1544));
    assert_eq!(number(Some(&json!(7))), Some(7));
    assert_eq!(number(Some(&json!(""))), None);
    assert_eq!(flag(Some(&json!("true"))), Some(true));
    assert_eq!(flag(Some(&json!("False"))), Some(false));
    assert_eq!(flag(Some(&json!("Yes"))), Some(true));
    assert_eq!(flag(Some(&json!(""))), None);
    assert_eq!(date(Some(&json!("17/04/2019"))), Some("2019-04-17".into()));
    assert_eq!(date(Some(&json!("1/4/2013"))), Some("2013-04-01".into()));
    assert_eq!(
        date(Some(&json!("16/11/2026 09:12"))),
        Some("2026-11-16".into())
    );
    assert_eq!(date(Some(&json!(""))), None);
    assert_eq!(date(Some(&json!("2019-04-17"))), None);
    assert_eq!(date(Some(&json!("31/13/2019"))), None);
}

#[test]
fn wrapper_and_result_info() {
    let r = reply("firm-ar-07.json");
    assert_eq!(r.status.as_deref(), Some("FSR-API-05-04-00"));
    assert_eq!(
        r.info,
        ResultInfo {
            page: Some(1),
            per_page: Some(10),
            total_count: Some(1544),
            next: Some("https://register.fca.org.uk/services/V0.1/Firm/454811/AR?pgnp=2".into()),
        }
    );
    // Next is followed on whatever base is in use, not the register's host.
    assert_eq!(r.next_path().as_deref(), Some("Firm/454811/AR?pgnp=2"));
    assert!(parse("not json").is_none());
    assert!(parse("[]").is_none());
}

#[test]
fn data_array_object_or_null() {
    assert_eq!(reply("firm-details-03.json").records().len(), 1);
    assert!(reply("firm-permissions-06.json").object().is_some());
    let unknown = parse(
        r#"{"Status":"FSR-API-02-01-11","ResultInfo":null,"Message":"No data found","Data":null}"#,
    )
    .unwrap();
    assert!(unknown.is_empty());
    assert!(unknown.records().is_empty());
    assert_eq!(firm_details(&unknown), None);
    assert_eq!(individual(&unknown), None);
    assert_eq!(unknown.info, ResultInfo::default());
}

#[test]
fn an_ar_page_with_both_lists_null_is_an_empty_last_page() {
    // firm-ar-08.json: Data is an object, but both lists are null.
    let body = fixture("firm-ar-08.json");
    let r = parse(&body).unwrap();
    assert!(r.object().is_some());
    assert!(r.is_empty());
    assert!(appointed_reps(&r).is_empty());
    assert_eq!(next_page(200, &body), None);
    // Even with a Next, an empty page ends the paging.
    let with_next = body.replace(
        r#""page": "1","#,
        r#""page": "1", "Next": "https://register.fca.org.uk/services/V0.1/Firm/1/AR?pgnp=2","#,
    );
    assert_ne!(with_next, body);
    assert_eq!(next_page(200, &with_next), None);
}

#[test]
fn paging_follows_next() {
    assert_eq!(
        next_page(200, &fixture("firm-ar-07.json")).as_deref(),
        Some("Firm/454811/AR?pgnp=2")
    );
    // No Next: the last page.
    assert_eq!(next_page(200, &fixture("firm-individuals-05.json")), None);
    assert_eq!(next_page(404, &fixture("firm-ar-07.json")), None);
    assert_eq!(next_page(200, "oops"), None);
    assert_eq!(api_path("https://x/services/V0.1/"), None);
    assert_eq!(api_path("https://x/elsewhere?pgnp=2"), None);
}

#[test]
fn firm_details_from_both_samples() {
    let short = firm_details(&reply("firm-details-03.json")).unwrap();
    assert_eq!(short.name.as_deref(), Some("Acme Wealth Ltd"));
    assert_eq!(short.frn.as_deref(), Some("122702"));
    assert_eq!(short.status.as_deref(), Some("Authorised"));
    assert_eq!(short.companies_house_number.as_deref(), Some("01234567"));
    assert_eq!(short.status_effective_date, None);

    let full = firm_details(&reply("firm-details-captured.json")).unwrap();
    assert_eq!(full.companies_house_number.as_deref(), Some("14468762"));
    // "" is None, not an empty string.
    assert_eq!(full.client_money_permission, None);
}

#[test]
fn addresses_with_types() {
    let a = addresses(&reply("firm-address-04.json"));
    assert_eq!(a.len(), 2);
    assert_eq!(a[0].address_type.as_deref(), Some("Complaints Contact"));
    assert_eq!(a[0].website, None);
    assert_eq!(a[1].address_type.as_deref(), Some(PRINCIPAL_PLACE));
    assert_eq!(a[1].website.as_deref(), Some("www.acmewealth.co.uk"));
    assert_eq!(a[1].postcode.as_deref(), Some("EC1A 1AA"));
    // The sample has no address lines or phone; the spec's do.
    assert!(a[1].lines.is_empty());
    let spec = parse(
        r#"{"Data":[{"Address Type":"Principal Place of Business","Address Line 1":"1 High St",
            "Address Line 2":"","Address Line 3":"Floor 2","Address Line 4":"","Town":"Leeds",
            "County":"","Postcode":"LS1 1AA","Country":"United Kingdom","Phone Number":"0113 496 0000",
            "Website Address":""}]}"#,
    )
    .unwrap();
    let a = &addresses(&spec)[0];
    assert_eq!(a.lines, vec!["1 High St", "Floor 2"]);
    assert_eq!(a.county, None);
    assert_eq!(a.phone.as_deref(), Some("0113 496 0000"));
}

#[test]
fn permissions_with_limitations() {
    let p = permissions(&reply("firm-permissions-06.json"));
    let names: Vec<&str> = p.iter().map(|p| p.name.as_str()).collect();
    assert!(names.contains(&"Advising on regulated mortgage contracts"));
    let inv = p
        .iter()
        .find(|p| p.name.starts_with("Advising on investments"))
        .unwrap();
    assert_eq!(inv.customer_types, vec!["Retail", "Professional"]);
    assert!(inv.investment_types.contains(&"Units".to_string()));
    let mortgages = p
        .iter()
        .find(|p| p.name == "Advising on regulated mortgage contracts")
        .unwrap();
    assert_eq!(
        mortgages.other,
        vec!["Limitation Not Found: Valid limitation not present"]
    );
}

#[test]
fn names_current_and_previous() {
    let r = parse(
        r#"{"Data":[{"Current Names":[{"Effective From":"01/02/2015","Status":"Trading","Name":"Acme Advice"}],
            "Previous Names":[{"Effective To":"03/04/2012","Effective From":"05/06/2008","Status":"Trading","Name":"Acme Old"}]}]}"#,
    )
    .unwrap();
    assert_eq!(
        names(&r),
        vec![
            FirmName {
                name: "Acme Advice".into(),
                status: Some("Trading".into()),
                effective_from: Some("2015-02-01".into()),
                effective_to: None,
                current: true
            },
            FirmName {
                name: "Acme Old".into(),
                status: Some("Trading".into()),
                effective_from: Some("2008-06-05".into()),
                effective_to: Some("2012-04-03".into()),
                current: false
            },
        ]
    );
    assert!(names(&parse(r#"{"Data":[]}"#).unwrap()).is_empty());
}

#[test]
fn individuals_list() {
    let r = reply("firm-individuals-05.json");
    let people = individuals(&r);
    assert_eq!(people.len(), 2);
    assert_eq!(people[0].irn, "EXM00001");
    assert_eq!(people[0].status.as_deref(), Some("Approved by regulator"));
    assert_eq!(
        people[1].status.as_deref(),
        Some("Regulatory approval no longer required")
    );
    assert_eq!(r.info.per_page, Some(20));
    assert_eq!(r.info.total_count, Some(2));
}

#[test]
fn appointed_reps_current_and_previous() {
    let ars = appointed_reps(&reply("firm-ar-07.json"));
    let current: Vec<_> = ars.iter().filter(|a| a.current).collect();
    let previous: Vec<_> = ars.iter().filter(|a| !a.current).collect();
    assert!(!current.is_empty() && !previous.is_empty());
    assert_eq!(current[0].frn, "840396");
    assert_eq!(current[0].effective_from.as_deref(), Some("2019-04-17"));
    assert_eq!(current[0].effective_to, None);
    assert_eq!(current[0].principal_frn.as_deref(), Some("454811"));
    assert_eq!(current[0].insurance_distribution, Some(true));
    assert_eq!(current[0].tied_agent, Some(false));
    assert_eq!(previous[0].effective_to.as_deref(), Some("2008-09-16"));
}

#[test]
fn individual_with_workplace() {
    let r = parse(
        r#"{"Data":[{"Details":{"Status":"Approved by regulator","Disciplinary History":"","Roles & Activities":"",
            "IRN":"EXM00001","Commonly Used Name":"John","Full Name":"John Example"},
            "Workplace Location 1":{"Firm Name":"Acme Wealth Ltd","Location 1":"London"}}]}"#,
    )
    .unwrap();
    let p = individual(&r).unwrap();
    assert_eq!(p.irn.as_deref(), Some("EXM00001"));
    assert_eq!(p.full_name.as_deref(), Some("John Example"));
    assert_eq!(p.workplace_firm.as_deref(), Some("Acme Wealth Ltd"));
    assert_eq!(p.workplace_location.as_deref(), Some("London"));
}

/// Every sample in tests/fixtures/fca parses: the wrapper, string-only
/// values, and Data as an array or (AR, permissions) an object.
#[test]
fn every_fixture_parses() {
    let dir = format!("{}/tests/fixtures/fca", env!("CARGO_MANIFEST_DIR"));
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    assert_eq!(names.len(), 9);
    for name in &names {
        let r = reply(name);
        assert!(
            r.status
                .as_deref()
                .is_some_and(|s| s.starts_with("FSR-API-")),
            "{name}"
        );
        assert!(r.message.is_some(), "{name}");
        assert_eq!(r.info.page, Some(1), "{name}");
        let object = name.starts_with("firm-ar-") || name.starts_with("firm-permissions");
        assert_eq!(r.object().is_some(), object, "{name}");
        assert_eq!(r.data.is_array(), !object, "{name}");
    }
}

#[test]
fn search_samples() {
    for name in ["search-01.json", "search-02.json"] {
        let r = reply(name);
        assert_eq!(r.info.total_count, Some(1), "{name}");
        let rec = &r.records()[0];
        for key in [
            "URL",
            "Status",
            "Reference Number",
            "Type of business or Individual",
            "Name",
        ] {
            assert!(rec.get(key).is_some(), "{name}: {key}");
        }
        assert!(field(rec, "Reference Number").is_some(), "{name}");
        assert_eq!(r.next_path(), None, "{name}: one page");
    }
}
