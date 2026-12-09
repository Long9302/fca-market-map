//! API handlers. Every list endpoint applies [`Filters`] through the same SQL
//! condition, so the same filters select the same firms everywhere.

use std::collections::{BTreeMap, HashMap, HashSet};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, params_from_iter};
use serde::Serialize;
use serde_json::{Value, json};

use super::filters::{self, ApiQuery, Facet, Filters, status_label_sql};
use super::{ApiError, AppState, with_db};
use crate::build::{ISSUE_SELF_REFERENCE, LINK_NAME_INFERRED, LINK_SEED_FRN};
use crate::search::{self, MatchKind, counts_as_active};

/// Results per page of /api/search, by default and at most.
pub const PAGE_SIZE: usize = 50;
pub const MAX_PAGE_SIZE: usize = 200;
pub const NETWORK_UNKNOWN: &str = "Network unknown (data issue)";
pub const NETWORK_UNLINKED: &str = "Named in seed but not linked to a network FRN (data issue)";
pub const SEED_NOTE: &str =
    "Seed estimates from third-party data, not from the FCA Register. Not a client-facing count.";

type Pairs = Query<Vec<(String, String)>>;

fn parse(pairs: &[(String, String)]) -> Result<ApiQuery, ApiError> {
    filters::parse(pairs).map_err(ApiError::BadRequest)
}

/// "active", "closed" or "unknown" (unknown still counts as active).
pub fn active_state(is_active: Option<bool>) -> &'static str {
    match is_active {
        Some(true) => "active",
        Some(false) => "closed",
        None => "unknown",
    }
}

fn link_label(link_source: &str) -> &'static str {
    match link_source {
        LINK_SEED_FRN => "network FRN given in the seed",
        LINK_NAME_INFERRED => "inferred from name, unconfirmed",
        _ => "unknown link source",
    }
}

/// Joins `m` (the firm's primary network link: seed FRN links first) and `n`
/// (the network firm).
fn link_join() -> String {
    format!(
        "LEFT JOIN network_member m ON m.member_frn = f.frn AND m.network_frn = (
             SELECT x.network_frn FROM network_member x WHERE x.member_frn = f.frn
             ORDER BY x.link_source = '{LINK_SEED_FRN}' DESC, x.network_frn LIMIT 1)
         LEFT JOIN firm n ON n.frn = m.network_frn"
    )
}

/// Joins `c`, the firm's first contact row.
const CONTACT_JOIN: &str = "LEFT JOIN firm_contact c
    ON c.rowid = (SELECT MIN(rowid) FROM firm_contact WHERE frn = f.frn)";

fn json_value(v: Sql) -> Value {
    match v {
        Sql::Null | Sql::Blob(_) => Value::Null,
        Sql::Integer(i) => i.into(),
        Sql::Real(r) => json!(r),
        Sql::Text(s) => s.into(),
    }
}

/// Spreadsheet formula injection guard for a text cell: a value starting
/// with `=`, `+`, `-`, `@`, a tab or a carriage return gets a leading `'`, so
/// Excel and similar tools show it as text instead of running it.
pub fn formula_safe(s: String) -> String {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s
    }
}

/// Export columns written exactly as stored (never given the formula guard).
pub const NUMERIC_EXPORT_COLUMNS: [&str; 4] = [
    "latitude",
    "longitude",
    "client_facing_count",
    "employee_count_estimate_seed",
];

fn csv_cell(v: Sql) -> String {
    match v {
        Sql::Null | Sql::Blob(_) => String::new(),
        Sql::Integer(i) => i.to_string(),
        Sql::Real(r) => r.to_string(),
        Sql::Text(s) => s,
    }
}

// ---------- /api/search ----------

/// One row of the results list: every field the list's columns show (the
/// Columns menu included), read by one query ([`RESULT_SELECT`]).
#[derive(Debug, Serialize)]
pub struct SearchResult {
    frn: String,
    name: Option<String>,
    town: Option<String>,
    postcode: Option<String>,
    #[serde(rename = "type")]
    firm_type: Option<String>,
    status: Option<String>,
    is_active: Option<bool>,
    active: bool,
    active_state: &'static str,
    /// Why it matched; null when browsing by filters with no query.
    #[serde(rename = "match")]
    match_kind: Option<&'static str>,
    /// The linked network (seed FRN before inferred), as on the firm page.
    network_name: Option<String>,
    network_frn: Option<String>,
    /// How the link was made: "seed_frn" (the seed gives the network's FRN)
    /// or "seed_name_inferred" (matched by name, unconfirmed); null if none.
    network_link_source: Option<String>,
    region: Option<String>,
    district: Option<String>,
    phone: Option<String>,
}

/// The select list and joins for [`SearchResult`] rows; read with
/// [`result_row`]. Callers add WHERE / ORDER BY / LIMIT.
fn result_select() -> String {
    format!(
        "SELECT f.frn, f.name, c.town, f.postcode, f.type, {status}, f.is_active,
                n.name, m.network_frn, m.link_source, f.region, f.district, c.phone
         FROM firm f {CONTACT_JOIN} {links}",
        status = status_label_sql(),
        links = link_join()
    )
}

fn result_row(
    r: &rusqlite::Row,
    match_kind: Option<&'static str>,
) -> rusqlite::Result<SearchResult> {
    let is_active: Option<bool> = r.get(6)?;
    Ok(SearchResult {
        frn: r.get(0)?,
        name: r.get(1)?,
        town: r.get(2)?,
        postcode: r.get(3)?,
        firm_type: r.get(4)?,
        status: r.get(5)?,
        is_active,
        active: counts_as_active(is_active),
        active_state: active_state(is_active),
        match_kind,
        network_name: r.get(7)?,
        network_frn: r.get(8)?,
        network_link_source: r.get(9)?,
        region: r.get(10)?,
        district: r.get(11)?,
        phone: r.get(12)?,
    })
}

/// Columns the list can be sorted by (`sort=name`, `sort=-town`, ...).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SortKey {
    Name,
    Town,
    Network,
}

impl SortKey {
    fn parse(value: &str) -> Result<(SortKey, bool), String> {
        let (desc, key) = match value.strip_prefix('-') {
            Some(k) => (true, k),
            None => (false, value),
        };
        let key = match key {
            "name" => SortKey::Name,
            "town" => SortKey::Town,
            "network" => SortKey::Network,
            _ => {
                return Err(format!(
                    "sort must be name, town or network (optionally with a leading -), got {value:?}"
                ));
            }
        };
        Ok((key, desc))
    }

    /// SQL for the sort value: blank counts as missing.
    fn sql(self) -> &'static str {
        match self {
            SortKey::Name => "NULLIF(TRIM(f.name), '')",
            SortKey::Town => "NULLIF(TRIM(c.town), '')",
            SortKey::Network => "n.name",
        }
    }
}

/// Every firm's linked network name, for sorting search hits by network.
fn network_names(conn: &Connection) -> rusqlite::Result<HashMap<String, Option<String>>> {
    let mut stmt = conn.prepare(&format!("SELECT f.frn, n.name FROM firm f {}", link_join()))?;
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

/// Lower-cased, trimmed, None when blank: how sort values compare.
fn sort_value(v: Option<&str>) -> Option<String> {
    v.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_lowercase)
}

fn match_name(kind: MatchKind) -> &'static str {
    match kind {
        MatchKind::ExactFrn => "frn",
        MatchKind::ExactName => "name",
        MatchKind::ExactPostcode => "postcode",
        MatchKind::ExactTown => "town",
        MatchKind::WordStart => "word",
        MatchKind::Text => "text",
    }
}

/// FRNs of every firm passing the filters.
fn filtered_frns(conn: &Connection, filters: &Filters) -> rusqlite::Result<HashSet<String>> {
    let (cond, params) = filters.sql();
    let mut stmt = conn.prepare(&format!("SELECT f.frn FROM firm f WHERE {cond}"))?;
    stmt.query_map(params_from_iter(params), |r| r.get(0))?
        .collect()
}

/// Paging for /api/search: 1-based `page` and `page_size`, and an optional
/// `sort` (key, descending).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paging {
    pub page: usize,
    pub size: usize,
    pub sort: Option<(SortKey, bool)>,
}

/// Take `page`, `page_size` and `sort` out of the query pairs (the rest are filters).
pub fn split_paging(pairs: &[(String, String)]) -> Result<(Paging, Vec<(String, String)>), String> {
    let mut paging = Paging {
        page: 1,
        size: PAGE_SIZE,
        sort: None,
    };
    let mut rest = Vec::new();
    for (key, value) in pairs {
        let num = || -> Result<usize, String> {
            match value.trim().parse::<usize>() {
                Ok(n) if n >= 1 => Ok(n),
                _ => Err(format!(
                    "{key} must be a whole number from 1, got {value:?}"
                )),
            }
        };
        match key.as_str() {
            "page" => paging.page = num()?,
            "sort" => paging.sort = Some(SortKey::parse(value.trim())?),
            "page_size" => {
                paging.size = num()?;
                if paging.size > MAX_PAGE_SIZE {
                    return Err(format!("page_size is at most {MAX_PAGE_SIZE}, got {value}"));
                }
            }
            _ => rest.push((key.clone(), value.clone())),
        }
    }
    Ok((paging, rest))
}

/// `GET /api/search?q=...&filters&page=1&page_size=50`: one page of the
/// firms passing the filters, ranked as by `fca-map search` when `q` is
/// given, else listed active first, then by name and FRN. Both orders are
/// total (FRN breaks ties), so pages never overlap or skip firms. `total`
/// counts every match; `page_count` is the number of pages (0 when none).
/// A page past the end is empty.
pub async fn search(
    State(st): State<AppState>,
    Query(pairs): Pairs,
) -> Result<Json<Value>, ApiError> {
    let (paging, pairs) = split_paging(&pairs).map_err(ApiError::BadRequest)?;
    let ApiQuery { q, filters } = parse(&pairs)?;
    let offset = (paging.page - 1).saturating_mul(paging.size);
    with_db(&st, move |conn| {
        let allowed = filtered_frns(conn, &filters)?;
        let (total, results): (usize, Vec<SearchResult>) = match &q {
            Some(q) => {
                let mut hits: Vec<_> = search::search(conn, q, usize::MAX)?
                    .into_iter()
                    .filter(|h| allowed.contains(&h.frn))
                    .collect();
                if let Some((key, desc)) = paging.sort {
                    // Sorted instead of ranked: missing values last, then
                    // name and FRN so the order is total.
                    let networks = match key {
                        SortKey::Network => network_names(conn)?,
                        _ => HashMap::new(),
                    };
                    let mut keyed: Vec<_> = hits
                        .into_iter()
                        .map(|h| {
                            let v = match key {
                                SortKey::Name => sort_value(h.name.as_deref()),
                                SortKey::Town => sort_value(h.town.as_deref()),
                                SortKey::Network => {
                                    sort_value(networks.get(&h.frn).and_then(|n| n.as_deref()))
                                }
                            };
                            (v, sort_value(h.name.as_deref()), h)
                        })
                        .collect();
                    keyed.sort_by(|(va, na, a), (vb, nb, b)| {
                        let by_value = if desc { vb.cmp(va) } else { va.cmp(vb) };
                        va.is_none()
                            .cmp(&vb.is_none())
                            .then(by_value)
                            .then_with(|| na.is_none().cmp(&nb.is_none()))
                            .then_with(|| na.cmp(nb))
                            .then_with(|| a.frn.cmp(&b.frn))
                    });
                    hits = keyed.into_iter().map(|(_, _, h)| h).collect();
                }
                let total = hits.len();
                let page: Vec<_> = hits.into_iter().skip(offset).take(paging.size).collect();
                let mut rows: HashMap<String, SearchResult> = HashMap::new();
                if !page.is_empty() {
                    let sql = format!(
                        "{select} WHERE f.frn IN ({marks})",
                        select = result_select(),
                        marks = vec!["?"; page.len()].join(",")
                    );
                    let mut stmt = conn.prepare(&sql)?;
                    for row in stmt
                        .query_map(params_from_iter(page.iter().map(|h| h.frn.as_str())), |r| {
                            result_row(r, None)
                        })?
                    {
                        let row = row?;
                        rows.insert(row.frn.clone(), row);
                    }
                }
                let results = page
                    .into_iter()
                    .filter_map(|h| {
                        let mut row = rows.remove(&h.frn)?;
                        row.match_kind = Some(match_name(h.kind));
                        Some(row)
                    })
                    .collect();
                (total, results)
            }
            None => {
                let (cond, mut params) = filters.sql();
                let order = match paging.sort {
                    None => "COALESCE(f.is_active, 1) DESC, f.name, f.frn".to_string(),
                    Some((key, desc)) => {
                        let v = key.sql();
                        let dir = if desc { "DESC" } else { "ASC" };
                        format!(
                            "{v} IS NULL, LOWER({v}) {dir},
                             NULLIF(TRIM(f.name), '') IS NULL, LOWER(TRIM(f.name)), f.frn"
                        )
                    }
                };
                let sql = format!(
                    "{select} WHERE {cond} ORDER BY {order} LIMIT ? OFFSET ?",
                    select = result_select()
                );
                params.push(Sql::Integer(paging.size as i64));
                params.push(Sql::Integer(i64::try_from(offset).unwrap_or(i64::MAX)));
                let mut stmt = conn.prepare(&sql)?;
                let results = stmt
                    .query_map(params_from_iter(params), |r| result_row(r, None))?
                    .collect::<rusqlite::Result<_>>()?;
                (allowed.len(), results)
            }
        };
        Ok(Json(json!({
            "query": q,
            "total": total,
            "page": paging.page,
            "page_size": paging.size,
            "page_count": total.div_ceil(paging.size),
            "results": results,
        })))
    })
    .await
}

// ---------- /api/firms/{frn} ----------

/// `GET /api/firms/{frn}`: everything held for one firm. 404 if unknown.
pub async fn firm(
    State(st): State<AppState>,
    Path(frn): Path<String>,
) -> Result<Json<Value>, ApiError> {
    // FRNs are digits, but the seed has a few other references (e.g. WGS01026).
    if frn.is_empty() || frn.len() > 20 || !frn.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(ApiError::NotFound(format!("no firm with FRN {frn:?}")));
    }
    with_db(&st, move |conn| firm_detail(conn, &frn).map(Json)).await
}

fn firm_detail(conn: &Connection, frn: &str) -> Result<Value, ApiError> {
    let sql = format!(
        "SELECT f.frn, f.name, f.status, {status}, f.type, f.network_name,
                f.companies_house_number, f.is_network, f.is_directly_authorised,
                f.is_active, f.client_facing_count, f.client_facing_source, f.postcode,
                f.latitude, f.longitude, f.region, f.has_location, f.location_source,
                f.fca_url, f.source, f.last_checked, f.district, f.district_code, f.in_scope
         FROM firm f WHERE f.frn = ?1",
        status = status_label_sql()
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([frn])?;
    let Some(r) = rows.next()? else {
        return Err(ApiError::NotFound(format!("no firm with FRN {frn}")));
    };
    let is_network: bool = r.get(7)?;
    let is_active: Option<bool> = r.get(9)?;
    let network_name: Option<String> = r.get(5)?;
    let in_scope: bool = r.get(23)?;
    let mut firm = json!({
        "frn": r.get::<_, String>(0)?,
        "name": r.get::<_, Option<String>>(1)?,
        "status": r.get::<_, Option<String>>(2)?,
        "status_label": r.get::<_, Option<String>>(3)?,
        "type": r.get::<_, Option<String>>(4)?,
        "seed_network_name": network_name,
        "companies_house_number": r.get::<_, Option<String>>(6)?,
        "is_network": is_network,
        "is_directly_authorised": r.get::<_, Option<bool>>(8)?,
        "is_active": is_active,
        "active": counts_as_active(is_active),
        "active_state": active_state(is_active),
        "client_facing_count": r.get::<_, Option<i64>>(10)?,
        "client_facing_source": r.get::<_, String>(11)?,
        "postcode": r.get::<_, Option<String>>(12)?,
        "latitude": r.get::<_, Option<f64>>(13)?,
        "longitude": r.get::<_, Option<f64>>(14)?,
        "region": r.get::<_, Option<String>>(15)?,
        "district": r.get::<_, Option<String>>(21)?,
        "district_code": r.get::<_, Option<String>>(22)?,
        // False: hidden by default (see build::SCOPE_SERVICES); the page
        // still opens when asked for directly.
        "in_scope": in_scope,
        "has_location": r.get::<_, bool>(16)?,
        "location_source": r.get::<_, Option<String>>(17)?,
        "fca_url": r.get::<_, Option<String>>(18)?,
        "source": r.get::<_, String>(19)?,
        "last_checked": r.get::<_, Option<String>>(20)?,
    });
    drop(rows);
    drop(stmt);

    let contacts = rows_json(
        conn,
        "SELECT address_type, address_lines, town, postcode, phone, email, website, contact_name
         FROM firm_contact WHERE frn = ?1 ORDER BY rowid",
        frn,
    )?;
    let services: Vec<String> = conn
        .prepare("SELECT service FROM firm_service WHERE frn = ?1 ORDER BY service")?
        .query_map([frn], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let issues = rows_json(
        conn,
        "SELECT issue, detail FROM data_issue WHERE frn = ?1 ORDER BY issue, rowid",
        frn,
    )?;
    let self_reference = issues.iter().any(|i| i["issue"] == ISSUE_SELF_REFERENCE);

    // The firm's network: linked rows first (seed FRN before inferred).
    let links: Vec<Value> = conn
        .prepare(&format!(
            "SELECT m.network_frn, n.name, m.link_source,
                    (SELECT COUNT(*) FROM network_member x JOIN firm xf ON xf.frn = x.member_frn
                     WHERE x.network_frn = m.network_frn AND xf.in_scope = 1)
             FROM network_member m
             LEFT JOIN firm n ON n.frn = m.network_frn
             WHERE m.member_frn = ?1
             ORDER BY m.link_source = '{LINK_SEED_FRN}' DESC, m.network_frn"
        ))?
        .query_map([frn], |r| {
            let source: String = r.get(2)?;
            Ok(json!({
                "frn": r.get::<_, String>(0)?,
                "name": r.get::<_, Option<String>>(1)?,
                "link_source": source,
                "confirmed": source == LINK_SEED_FRN,
                "label": link_label(&source),
                // Same count as the network's own members list (in scope).
                "member_count": r.get::<_, i64>(3)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let network = if let Some(link) = links.first() {
        link.clone()
    } else if self_reference {
        json!({ "frn": null, "name": null, "link_source": null, "confirmed": false,
                "label": NETWORK_UNKNOWN, "member_count": null })
    } else if network_name.is_some() {
        json!({ "frn": null, "name": null, "link_source": null, "confirmed": false,
                "label": NETWORK_UNLINKED, "member_count": null })
    } else {
        Value::Null
    };

    let members = if is_network {
        let list: Vec<Value> = conn
            .prepare(&format!(
                "SELECT f.frn, f.name, f.type, {status}, f.is_active, m.link_source
                 FROM network_member m JOIN firm f ON f.frn = m.member_frn
                 WHERE m.network_frn = ?1 AND f.in_scope = 1 ORDER BY f.name, f.frn",
                status = status_label_sql()
            ))?
            .query_map([frn], |r| {
                let is_active: Option<bool> = r.get(4)?;
                let source: String = r.get(5)?;
                Ok(json!({
                    "frn": r.get::<_, String>(0)?,
                    "name": r.get::<_, Option<String>>(1)?,
                    "type": r.get::<_, Option<String>>(2)?,
                    "status": r.get::<_, Option<String>>(3)?,
                    "active_state": active_state(is_active),
                    "link_source": source,
                    "link_label": link_label(&source),
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        // Out-of-scope members are left out of the list and the count, as
        // everywhere by default; say how many.
        let out_of_scope: i64 = conn.query_row(
            "SELECT COUNT(*) FROM network_member m JOIN firm f ON f.frn = m.member_frn
             WHERE m.network_frn = ?1 AND f.in_scope = 0",
            [frn],
            |r| r.get(0),
        )?;
        json!({ "count": list.len(), "list": list, "out_of_scope": out_of_scope })
    } else {
        Value::Null
    };

    let seed = rows_json(
        conn,
        "SELECT linkedin, year_founded, employee_count_estimate,
                seed_latitude, seed_longitude
         FROM seed_extra WHERE frn = ?1",
        frn,
    )?
    .into_iter()
    .next()
    .map(|mut s| {
        s["note"] = SEED_NOTE.into();
        s
    })
    .unwrap_or(Value::Null);

    let obj = firm.as_object_mut().expect("object");
    obj.insert("contacts".into(), contacts.into());
    // Scope services this firm doesn't list (empty when in scope).
    let missing: Vec<&str> = if in_scope {
        Vec::new()
    } else {
        crate::build::SCOPE_SERVICES
            .into_iter()
            .filter(|s| !services.iter().any(|x| x == s))
            .collect()
    };
    obj.insert("scope_missing".into(), missing.into());
    obj.insert("services".into(), services.into());
    obj.insert("network".into(), network);
    obj.insert("members".into(), members);
    obj.insert("data_issues".into(), issues.into());
    obj.insert("seed_estimates".into(), seed);
    Ok(firm)
}

/// Rows as JSON objects keyed by column name; one `?1` parameter.
fn rows_json(conn: &Connection, sql: &str, param: &str) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().map(String::from).collect();
    stmt.query_map([param], |r| {
        let mut obj = serde_json::Map::new();
        for (i, name) in names.iter().enumerate() {
            obj.insert(name.clone(), json_value(r.get(i)?));
        }
        Ok(Value::Object(obj))
    })?
    .collect()
}

// ---------- /api/map ----------

/// `GET /api/map?filters`: placed firms passing the filters, as GeoJSON
/// (properties: frn, name, town, type, active state, network FRN, seed
/// headcount estimate).
pub async fn map(State(st): State<AppState>, Query(pairs): Pairs) -> Result<Json<Value>, ApiError> {
    let ApiQuery { filters, .. } = parse(&pairs)?;
    with_db(&st, move |conn| {
        let (cond, params) = filters.sql();
        let sql = format!(
            "SELECT f.frn, f.name, f.type, f.is_active, m.network_frn,
                    e.employee_count_estimate, f.longitude, f.latitude, c.town,
                    f.region, f.district_code
             FROM firm f {links} LEFT JOIN seed_extra e ON e.frn = f.frn {CONTACT_JOIN}
             WHERE {cond} AND f.has_location = 1
               AND f.latitude IS NOT NULL AND f.longitude IS NOT NULL
             ORDER BY f.frn",
            links = link_join()
        );
        let mut stmt = conn.prepare(&sql)?;
        let features: Vec<Value> = stmt
            .query_map(params_from_iter(params), |r| {
                let is_active: Option<bool> = r.get(3)?;
                Ok(json!({
                    "type": "Feature",
                    "geometry": {
                        "type": "Point",
                        "coordinates": [r.get::<_, f64>(6)?, r.get::<_, f64>(7)?],
                    },
                    "properties": {
                        "frn": r.get::<_, String>(0)?,
                        "name": r.get::<_, Option<String>>(1)?,
                        "town": r.get::<_, Option<String>>(8)?,
                        "type": r.get::<_, Option<String>>(2)?,
                        "is_active": is_active,
                        "active": counts_as_active(is_active),
                        "active_state": active_state(is_active),
                        "network_frn": r.get::<_, Option<String>>(4)?,
                        "employee_count_estimate": json_value(r.get(5)?),
                        "region": r.get::<_, Option<String>>(9)?,
                        "district_code": r.get::<_, Option<String>>(10)?,
                    },
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Json(
            json!({ "type": "FeatureCollection", "features": features }),
        ))
    })
    .await
}

// ---------- /api/areas ----------

/// `GET /api/areas?filters`: placed firms passing the filters, counted by
/// region and by local authority district (keyed by ONS code), for the map's
/// boundary layers.
pub async fn areas(
    State(st): State<AppState>,
    Query(pairs): Pairs,
) -> Result<Json<Value>, ApiError> {
    let ApiQuery { filters, .. } = parse(&pairs)?;
    with_db(&st, move |conn| areas_json(conn, &filters).map(Json)).await
}

pub fn areas_json(conn: &Connection, filters: &Filters) -> Result<Value, ApiError> {
    let (cond, params) = filters.sql();
    let placed =
        format!("WITH sel AS (SELECT f.* FROM firm f WHERE {cond} AND f.has_location = 1)");
    let mut stmt = conn.prepare(&format!(
        "{placed} SELECT region, COUNT(*) FROM sel WHERE region IS NOT NULL
         GROUP BY 1 ORDER BY 2 DESC, 1"
    ))?;
    let regions: Vec<Value> = stmt
        .query_map(params_from_iter(params.iter()), |r| {
            Ok(json!({ "name": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)? }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    // A code can carry more than one spelling of its name across cached
    // responses: report the most common.
    let mut stmt = conn.prepare(&format!(
        "{placed} SELECT district_code, MAX(district), COUNT(*) FROM sel
         WHERE district_code IS NOT NULL GROUP BY 1 ORDER BY 3 DESC, 1"
    ))?;
    let districts: Vec<Value> = stmt
        .query_map(params_from_iter(params.iter()), |r| {
            Ok(json!({
                "code": r.get::<_, String>(0)?,
                "name": r.get::<_, Option<String>>(1)?,
                "count": r.get::<_, i64>(2)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({ "regions": regions, "districts": districts }))
}

// ---------- /api/overview ----------

/// `GET /api/overview?filters`: totals for the firms passing the filters.
pub async fn overview(
    State(st): State<AppState>,
    Query(pairs): Pairs,
) -> Result<Json<Value>, ApiError> {
    let ApiQuery { filters, .. } = parse(&pairs)?;
    with_db(&st, move |conn| overview_json(conn, &filters).map(Json)).await
}

fn overview_json(conn: &Connection, filters: &Filters) -> Result<Value, ApiError> {
    let (cond, params) = filters.sql();
    // The selection, with the seed's headcount estimate and year founded
    // (numbers only: a text estimate such as "11-50" counts as unknown).
    let cte = format!(
        "WITH sel AS (SELECT f.*,
              CASE WHEN typeof(e.employee_count_estimate) IN ('integer', 'real')
                        AND e.employee_count_estimate >= 0
                   THEN CAST(e.employee_count_estimate AS INTEGER) END AS headcount,
              CASE WHEN typeof(e.year_founded) = 'integer' THEN e.year_founded END AS founded
            FROM firm f LEFT JOIN seed_extra e ON e.frn = f.frn WHERE {cond})"
    );
    // Two-column (label, count) rows.
    let counts = |sql: &str| -> rusqlite::Result<Vec<(Option<String>, i64)>> {
        let mut stmt = conn.prepare(&format!("{cte} {sql}"))?;
        stmt.query_map(params_from_iter(params.iter()), |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect()
    };
    let labelled = |key: &str, rows: Vec<(Option<String>, i64)>| -> Vec<Value> {
        rows.into_iter()
            .map(|(label, n)| json!({ key: label, "count": n }))
            .collect()
    };

    let total: i64 = conn.query_row(
        &format!("{cte} SELECT COUNT(*) FROM sel"),
        params_from_iter(params.iter()),
        |r| r.get(0),
    )?;
    let by_type = counts("SELECT type, COUNT(*) FROM sel GROUP BY 1 ORDER BY 2 DESC, 1")?;
    let by_status = counts(&format!(
        "SELECT {}, COUNT(*) FROM sel f GROUP BY 1 ORDER BY 2 DESC, 1",
        status_label_sql()
    ))?;
    let mut by_active = json!({ "active": 0, "closed": 0, "unknown": 0 });
    for (state, n) in counts(
        "SELECT CASE is_active WHEN 1 THEN 'active' WHEN 0 THEN 'closed' ELSE 'unknown' END,
                COUNT(*) FROM sel GROUP BY 1",
    )? {
        by_active[state.unwrap_or_default()] = n.into();
    }
    let by_region = counts("SELECT region, COUNT(*) FROM sel GROUP BY 1 ORDER BY 2 DESC, 1")?;

    let mut stmt = conn.prepare(&format!(
        "{cte} SELECT m.network_frn, n.name, COUNT(DISTINCT f.frn)
         FROM sel f JOIN network_member m ON m.member_frn = f.frn
         LEFT JOIN firm n ON n.frn = m.network_frn
         GROUP BY m.network_frn ORDER BY 3 DESC, n.name, m.network_frn LIMIT 10"
    ))?;
    let top_networks: Vec<Value> = stmt
        .query_map(params_from_iter(params.iter()), |r| {
            Ok(json!({
                "network_frn": r.get::<_, String>(0)?,
                "name": r.get::<_, Option<String>>(1)?,
                "members": r.get::<_, i64>(2)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;

    let (placed, phone, email, website, postcode): (i64, i64, i64, i64, i64) = conn.query_row(
        &format!(
            "{cte} SELECT
               COALESCE(SUM(f.has_location = 1), 0),
               COALESCE(SUM(EXISTS (SELECT 1 FROM firm_contact c WHERE c.frn = f.frn AND c.phone IS NOT NULL)), 0),
               COALESCE(SUM(EXISTS (SELECT 1 FROM firm_contact c WHERE c.frn = f.frn AND c.email IS NOT NULL)), 0),
               COALESCE(SUM(EXISTS (SELECT 1 FROM firm_contact c WHERE c.frn = f.frn AND c.website IS NOT NULL)), 0),
               COALESCE(SUM(f.postcode IS NOT NULL), 0)
             FROM sel f"
        ),
        params_from_iter(params.iter()),
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    let fill = |n: i64| {
        let share = if total == 0 {
            0.0
        } else {
            (n as f64 / total as f64 * 1000.0).round() / 1000.0
        };
        json!({ "filled": n, "share": share })
    };

    // Rows of any shape, as JSON arrays.
    let rows = |sql: &str| -> rusqlite::Result<Vec<Vec<Value>>> {
        let mut stmt = conn.prepare(&format!("{cte} {sql}"))?;
        let n = stmt.column_count();
        stmt.query_map(params_from_iter(params.iter()), |r| {
            (0..n).map(|i| Ok(json_value(r.get(i)?))).collect()
        })?
        .collect()
    };
    let int = |v: &Value| v.as_i64().unwrap_or(0);

    // Network concentration: appointed representatives per network (top 10)
    // and each one's running share of all linked ARs in the selection.
    let linked_ars = int(&rows(
        "SELECT COUNT(DISTINCT f.frn) FROM sel f JOIN network_member m ON m.member_frn = f.frn
         WHERE f.type = 'Appointed Representative'",
    )?[0][0]);
    let mut running = 0;
    let concentration: Vec<Value> = rows(
        "SELECT m.network_frn, n.name, COUNT(DISTINCT f.frn)
         FROM sel f JOIN network_member m ON m.member_frn = f.frn
         LEFT JOIN firm n ON n.frn = m.network_frn
         WHERE f.type = 'Appointed Representative'
         GROUP BY m.network_frn ORDER BY 3 DESC, n.name, m.network_frn LIMIT 10",
    )?
    .into_iter()
    .map(|r| {
        running += int(&r[2]);
        json!({
            "network_frn": r[0], "name": r[1], "ars": r[2],
            "cumulative_share": share(running, linked_ars),
        })
    })
    .collect();

    // Region by type, largest (DA + AR) first; firms with no region last.
    let region_by_type: Vec<Value> = rows(&format!(
        "SELECT region,
                SUM(type = '{DA}'), SUM(type = '{AR}'), SUM(type = 'Network'), COUNT(*)
         FROM sel GROUP BY region
         ORDER BY region IS NULL, SUM(type IN ('{DA}', '{AR}')) DESC, COUNT(*) DESC, region"
    ))?
    .into_iter()
    .map(|r| json!({ "region": r[0], "da": r[1], "ar": r[2], "network": r[3], "total": r[4] }))
    .collect();

    // Year founded by decade, with how many firms have one.
    let founded_known = int(&rows("SELECT COUNT(founded) FROM sel")?[0][0]);
    let by_decade: Vec<Value> = rows(
        "SELECT founded / 10 * 10, COUNT(*) FROM sel WHERE founded IS NOT NULL GROUP BY 1 ORDER BY 1",
    )?
    .into_iter()
    .map(|r| json!({ "decade": r[0], "count": r[1] }))
    .collect();

    let client_facing_known = int(&rows("SELECT COUNT(client_facing_count) FROM sel")?[0][0]);

    Ok(json!({
        "total": total,
        "by_type": labelled("type", by_type),
        "network_concentration": { "linked_ars": linked_ars, "top": concentration },
        "region_by_type": region_by_type,
        "founded": { "known": founded_known, "by_decade": by_decade },
        "size": {
            "bands": SIZE_BANDS.iter().map(|b| b.0).collect::<Vec<_>>(),
            "client_facing_available": client_facing_known > 0,
            "headcount": size_measure(&rows, "headcount")?,
            "client_facing": size_measure(&rows, "client_facing_count")?,
        },
        "by_status": labelled("status", by_status),
        "by_active": by_active,
        "top_networks": top_networks,
        "by_region": labelled("region", by_region),
        "placement": { "placed": placed, "not_placed": total - placed },
        "contact_fill": {
            "phone": fill(phone),
            "email": fill(email),
            "website": fill(website),
            "postcode": fill(postcode),
        },
    }))
}

const DA: &str = "Directly authorised";
const AR: &str = "Appointed Representative";

/// Size bands (label, low, high), inclusive; a firm with no value is in
/// "Unknown", so the bands always add up to the firm count.
const SIZE_BANDS: [(&str, i64, i64); 7] = [
    ("0", 0, 0),
    ("1", 1, 1),
    ("2–5", 2, 5),
    ("6–10", 6, 10),
    ("11–50", 11, 50),
    ("50+", 51, i64::MAX),
    ("Unknown", -1, -1),
];

fn share(n: i64, of: i64) -> f64 {
    if of == 0 {
        0.0
    } else {
        (n as f64 / of as f64 * 1000.0).round() / 1000.0
    }
}

/// SQL giving a firm's size band label from `col` (NULL or negative → "Unknown").
fn band_sql(col: &str) -> String {
    let arms: String = SIZE_BANDS
        .iter()
        .filter(|b| b.1 >= 0)
        .map(|(label, lo, hi)| format!(" WHEN {col} BETWEEN {lo} AND {hi} THEN '{label}'"))
        .collect();
    format!("CASE{arms} ELSE 'Unknown' END")
}

/// The size aggregates for one measure: `headcount` (seed estimate) or
/// `client_facing_count` (FCA Register). The two are never combined.
/// `known` counts firms with a value; sums and averages use those firms only.
fn size_measure(
    rows: &dyn Fn(&str) -> rusqlite::Result<Vec<Vec<Value>>>,
    col: &str,
) -> rusqlite::Result<Value> {
    let int = |v: &Value| v.as_i64().unwrap_or(0);
    let band = band_sql(col);
    let known = int(&rows(&format!("SELECT COUNT({col}) FROM sel"))?[0][0]);
    let band_counts: std::collections::HashMap<String, i64> =
        rows(&format!("SELECT {band}, COUNT(*) FROM sel GROUP BY 1"))?
            .into_iter()
            .map(|r| (r[0].as_str().unwrap_or_default().to_string(), int(&r[1])))
            .collect();
    let bands: Vec<Value> = SIZE_BANDS
        .iter()
        .map(|b| json!({ "band": b.0, "count": band_counts.get(b.0).copied().unwrap_or(0) }))
        .collect();
    let by_region: Vec<Value> = rows(&format!(
        "SELECT region, COUNT(*), COUNT({col}), COALESCE(SUM({col}), 0)
         FROM sel GROUP BY region ORDER BY region IS NULL, 4 DESC, 2 DESC, region"
    ))?
    .into_iter()
    .map(|r| json!({ "region": r[0], "firms": r[1], "known": r[2], "sum": r[3] }))
    .collect();
    let by_network: Vec<Value> = rows(&format!(
        "SELECT m.network_frn, n.name, COUNT(DISTINCT f.frn), COUNT(f.{col}), COALESCE(SUM(f.{col}), 0)
         FROM sel f JOIN network_member m ON m.member_frn = f.frn
         LEFT JOIN firm n ON n.frn = m.network_frn
         GROUP BY m.network_frn HAVING COUNT(f.{col}) > 0
         ORDER BY 5 DESC, n.name, m.network_frn LIMIT 10"
    ))?
    .into_iter()
    .map(|r| json!({ "network_frn": r[0], "name": r[1], "firms": r[2], "known": r[3], "sum": r[4] }))
    .collect();
    let by_type: Vec<Value> = rows(&format!(
        "SELECT type, COUNT(*), COUNT({col}), COALESCE(SUM({col}), 0)
         FROM sel GROUP BY type ORDER BY 2 DESC, type"
    ))?
    .into_iter()
    .map(|r| {
        let (known, sum) = (int(&r[2]), int(&r[3]));
        let average = if known == 0 {
            Value::Null
        } else {
            json!((sum as f64 / known as f64 * 10.0).round() / 10.0)
        };
        json!({ "type": r[0], "firms": r[1], "known": r[2], "sum": r[3], "average": average })
    })
    .collect();
    // Bands per region: counts in SIZE_BANDS order.
    let mut per_region: Vec<(Value, Vec<i64>, i64)> = Vec::new();
    for r in rows(&format!(
        "SELECT region, {band}, COUNT(*) FROM sel GROUP BY 1, 2"
    ))? {
        let i = SIZE_BANDS
            .iter()
            .position(|b| Some(b.0) == r[1].as_str())
            .unwrap_or(SIZE_BANDS.len() - 1);
        let row = match per_region.iter_mut().find(|p| p.0 == r[0]) {
            Some(row) => row,
            None => {
                per_region.push((r[0].clone(), vec![0; SIZE_BANDS.len()], 0));
                per_region.last_mut().expect("just pushed")
            }
        };
        row.1[i] += int(&r[2]);
        row.2 += int(&r[2]);
    }
    per_region.sort_by(|a, b| {
        a.0.is_null()
            .cmp(&b.0.is_null())
            .then(b.2.cmp(&a.2))
            .then_with(|| a.0.as_str().cmp(&b.0.as_str()))
    });
    let bands_by_region: Vec<Value> = per_region
        .into_iter()
        .map(
            |(region, counts, total)| json!({ "region": region, "counts": counts, "total": total }),
        )
        .collect();
    Ok(json!({
        "known": known,
        "bands": bands,
        "by_region": by_region,
        "by_network": by_network,
        "by_type": by_type,
        "bands_by_region": bands_by_region,
    }))
}

// ---------- /api/filters ----------

/// `GET /api/filters?q=...&filters`: every option for each filter, plus live
/// counts. Each facet is counted with all the current filters except its own
/// (and `q`, as search applies it), so an option's count is exactly the
/// `total` /api/search returns when that option alone is selected in its
/// facet. `counts.total` is the result count for the filters as given.
pub async fn filter_options(
    State(st): State<AppState>,
    Query(pairs): Pairs,
) -> Result<Json<Value>, ApiError> {
    let ApiQuery { q, filters } = parse(&pairs)?;
    with_db(&st, move |conn| {
        // Member counts: in-scope members only, unless out-of-scope firms
        // are included.
        let scope = if filters.include_out_of_scope { "1 = 1" } else { "x.in_scope = 1" };
        let networks: Vec<Value> = conn
            .prepare(&format!(
                "SELECT f.frn, f.name,
                        (SELECT COUNT(*) FROM network_member m JOIN firm x ON x.frn = m.member_frn
                         WHERE m.network_frn = f.frn AND {scope})
                 FROM firm f WHERE f.is_network = 1 ORDER BY f.name, f.frn"
            ))?
            .query_map([], |r| {
                Ok(json!({
                    "frn": r.get::<_, String>(0)?,
                    "name": r.get::<_, Option<String>>(1)?,
                    "members": r.get::<_, i64>(2)?,
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let distinct = |sql: &str| -> rusqlite::Result<Vec<String>> {
            conn.prepare(sql)?.query_map([], |r| r.get(0))?.collect()
        };
        let counts = facet_counts(conn, q.as_deref(), &filters)?;
        Ok(Json(json!({
            "query": q,
            "network": networks,
            "region": distinct("SELECT DISTINCT region FROM firm WHERE region IS NOT NULL ORDER BY 1")?,
            "type": distinct("SELECT DISTINCT type FROM firm WHERE type IS NOT NULL ORDER BY 1")?,
            "status": distinct(&format!(
                "SELECT DISTINCT {} AS s FROM firm f WHERE s IS NOT NULL ORDER BY 1",
                status_label_sql()
            ))?,
            "service": distinct("SELECT DISTINCT service FROM firm_service ORDER BY 1")?,
            "active_only": { "default": true },
            "has_location": { "values": [true, false], "default": null },
            "counts": counts,
        })))
    })
    .await
}

/// Live counts for /api/filters: `total`, and per facet an object of
/// option -> number of firms (options with no firms are left out).
pub fn facet_counts(
    conn: &Connection,
    q: Option<&str>,
    filters: &Filters,
) -> rusqlite::Result<Value> {
    // With a query, only firms search matches count (as in /api/search).
    let hits: Option<HashSet<String>> = match q {
        Some(q) => Some(
            search::search(conn, q, usize::MAX)?
                .into_iter()
                .map(|h| h.frn)
                .collect(),
        ),
        None => None,
    };
    let keep = |frn: &str| hits.as_ref().is_none_or(|h| h.contains(frn));

    let mut out = serde_json::Map::new();
    let total = filtered_frns(conn, filters)?
        .iter()
        .filter(|f| keep(f))
        .count();
    out.insert("total".into(), total.into());

    let status = status_label_sql();
    for facet in Facet::ALL {
        let (key, join) = match facet {
            Facet::Network => (
                "m.network_frn",
                "JOIN network_member m ON m.member_frn = f.frn",
            ),
            Facet::Region => ("f.region", ""),
            Facet::Type => ("f.type", ""),
            Facet::Status => (status.as_str(), ""),
            Facet::Service => ("s.service", "JOIN firm_service s ON s.frn = f.frn"),
        };
        let (cond, params) = filters.without(facet).sql();
        let sql = format!(
            "SELECT DISTINCT f.frn, {key} FROM firm f {join} WHERE {cond} AND {key} IS NOT NULL"
        );
        let mut counts: BTreeMap<String, i64> = BTreeMap::new();
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(params_from_iter(params))?;
        while let Some(r) = rows.next()? {
            let frn: String = r.get(0)?;
            if keep(&frn) {
                *counts.entry(r.get(1)?).or_default() += 1;
            }
        }
        out.insert(facet.key().into(), json!(counts));
    }
    Ok(Value::Object(out))
}

// ---------- /api/export.csv ----------

pub const EXPORT_COLUMNS: [&str; 22] = [
    "frn",
    "name",
    "status",
    "type",
    "active",
    "network_name",
    "network_frn",
    "link_source",
    "address",
    "town",
    "postcode",
    "region",
    "latitude",
    "longitude",
    "phone",
    "email",
    "website",
    "client_facing_count",
    "client_facing_source",
    "employee_count_estimate_seed",
    "source",
    "fca_url",
];

/// `GET /api/export.csv?filters`: one row per firm passing the filters. Text
/// cells get [`formula_safe`]; numeric columns are written as stored.
pub async fn export_csv(
    State(st): State<AppState>,
    Query(pairs): Pairs,
) -> Result<Response, ApiError> {
    let ApiQuery { filters, .. } = parse(&pairs)?;
    let body = with_db(&st, move |conn| {
        let (cond, params) = filters.sql();
        let sql = format!(
            "SELECT f.frn, f.name, {status},  f.type,
                    CASE f.is_active WHEN 1 THEN 'active' WHEN 0 THEN 'closed' ELSE 'unknown' END,
                    CASE WHEN m.network_frn IS NOT NULL THEN n.name
                         WHEN EXISTS (SELECT 1 FROM data_issue d WHERE d.frn = f.frn
                                      AND d.issue = '{ISSUE_SELF_REFERENCE}') THEN '{NETWORK_UNKNOWN}'
                         ELSE f.network_name END,
                    m.network_frn, m.link_source,
                    c.address_lines, c.town, f.postcode, f.region, f.latitude, f.longitude,
                    c.phone, c.email, c.website,
                    f.client_facing_count, f.client_facing_source,
                    e.employee_count_estimate, f.source, f.fca_url
             FROM firm f {links} {CONTACT_JOIN} LEFT JOIN seed_extra e ON e.frn = f.frn
             WHERE {cond}
             ORDER BY f.frn",
            status = status_label_sql(),
            links = link_join()
        );
        let mut out = csv::Writer::from_writer(Vec::new());
        out.write_record(EXPORT_COLUMNS)
            .map_err(|e| ApiError::Internal(e.to_string()))?;
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(params_from_iter(params))?;
        while let Some(r) = rows.next()? {
            let record = EXPORT_COLUMNS
                .iter()
                .enumerate()
                .map(|(i, col)| {
                    let cell = csv_cell(r.get(i)?);
                    Ok(if NUMERIC_EXPORT_COLUMNS.contains(col) {
                        cell
                    } else {
                        formula_safe(cell)
                    })
                })
                .collect::<rusqlite::Result<Vec<_>>>()?;
            out.write_record(&record)
                .map_err(|e| ApiError::Internal(e.to_string()))?;
        }
        out.into_inner()
            .map_err(|e| ApiError::Internal(e.to_string()))
    })
    .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"fca-market-map.csv\"",
            ),
        ],
        body,
    )
        .into_response())
}
