//! People from the FCA Register: the person page, people in search, and
//! the people export. Without register data (the seed version) there are
//! no people: search returns none and the export only its header.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use rusqlite::{Connection, params_from_iter};
use serde_json::{Value, json};

use super::api::{Pairs, formula_safe};
use super::filters;
use super::{ApiError, AppState, with_db};

/// People listed with a search (the firms list is separate).
pub const PEOPLE_LISTED: usize = 10;

/// An IRN: letters and digits (the register's are like "ABC01234").
fn is_irn(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.chars().all(|c| c.is_ascii_alphanumeric())
}

/// `GET /api/people/{irn}`: the person and every firm they are listed at.
pub async fn person(
    State(st): State<AppState>,
    Path(irn): Path<String>,
) -> Result<Json<Value>, ApiError> {
    if !is_irn(&irn) {
        return Err(ApiError::NotFound(format!("no person with IRN {irn:?}")));
    }
    with_db(&st, move |conn| person_json(conn, &irn).map(Json)).await
}

pub fn person_json(conn: &Connection, irn: &str) -> Result<Value, ApiError> {
    let found = conn.query_row(
        "SELECT irn, name, status, workplace_firm, workplace_location FROM person
         WHERE irn = ?1 COLLATE NOCASE",
        [irn],
        |r| {
            Ok(json!({
                "irn": r.get::<_, String>(0)?,
                "name": r.get::<_, Option<String>>(1)?,
                "status": r.get::<_, Option<String>>(2)?,
                "workplace_firm": r.get::<_, Option<String>>(3)?,
                "workplace_location": r.get::<_, Option<String>>(4)?,
            }))
        },
    );
    let mut person = match found {
        Ok(p) => p,
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            return Err(ApiError::NotFound(format!("no person with IRN {irn}")));
        }
        Err(e) => return Err(e.into()),
    };
    let irn = person["irn"].as_str().unwrap_or(irn).to_string();
    let firms: Vec<Value> = conn
        .prepare(
            "SELECT r.frn, f.name, f.type, r.status, r.is_client_facing, r.effective_from,
                    r.effective_to, f.frn IS NOT NULL
             FROM person_role r LEFT JOIN firm f ON f.frn = r.frn
             WHERE r.irn = ?1
             ORDER BY r.effective_to IS NOT NULL, r.is_client_facing DESC, f.name, r.frn",
        )?
        .query_map([&irn], |r| {
            let to: Option<String> = r.get(6)?;
            Ok(json!({
                "frn": r.get::<_, String>(0)?,
                "name": r.get::<_, Option<String>>(1)?,
                "type": r.get::<_, Option<String>>(2)?,
                "status": r.get::<_, Option<String>>(3)?,
                "customer_facing": r.get::<_, bool>(4)?,
                "effective_from": r.get::<_, Option<String>>(5)?,
                "effective_to": to,
                "current": to.is_none(),
                // False: the firm is outside the map's scope, so no page.
                "loaded": r.get::<_, bool>(7)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    person["firms"] = firms.into();
    Ok(person)
}

/// People matching a search: an IRN first (exact, any case), then names
/// containing every word, at most [`PEOPLE_LISTED`]. Each with their firms.
pub fn search_people(conn: &Connection, q: &str) -> rusqlite::Result<(usize, Vec<Value>)> {
    let q = q.trim();
    let words: Vec<String> = q
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .collect();
    if words.is_empty() {
        return Ok((0, Vec::new()));
    }
    let mut cond = vec!["p.irn = ?1 COLLATE NOCASE".to_string()];
    let names: Vec<String> = (0..words.len())
        .map(|i| format!("LOWER(p.name) LIKE '%' || ?{} || '%' ESCAPE '\\'", i + 2))
        .collect();
    cond.push(format!("({})", names.join(" AND ")));
    let mut params: Vec<String> = vec![q.to_string()];
    params.extend(words.iter().map(|w| {
        w.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    }));
    let first = words[0].clone();
    let starts = params.len() + 1;
    params.push(first);
    let where_ = cond.join(" OR ");
    let total: usize = conn.query_row(
        &format!("SELECT COUNT(*) FROM person p WHERE {where_}"),
        params_from_iter(params.iter().take(starts - 1)),
        |r| r.get::<_, i64>(0),
    )? as usize;
    let rows: Vec<(String, Option<String>, Option<String>)> = conn
        .prepare(&format!(
            "SELECT p.irn, p.name, p.status FROM person p WHERE {where_}
             ORDER BY p.irn = ?1 COLLATE NOCASE DESC,
                      (' ' || LOWER(p.name)) LIKE '% ' || ?{starts} || '%' DESC,
                      p.name, p.irn
             LIMIT {PEOPLE_LISTED}"
        ))?
        .query_map(params_from_iter(params.iter()), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut firms = conn.prepare(
        "SELECT r.frn, f.name, r.effective_to IS NULL FROM person_role r
         LEFT JOIN firm f ON f.frn = r.frn WHERE r.irn = ?1
         ORDER BY r.effective_to IS NOT NULL, r.is_client_facing DESC, f.name, r.frn",
    )?;
    let mut out = Vec::new();
    for (irn, name, status) in rows {
        let list: Vec<Value> = firms
            .query_map([&irn], |r| {
                Ok(
                    json!({ "frn": r.get::<_, String>(0)?, "name": r.get::<_, Option<String>>(1)?,
                           "current": r.get::<_, bool>(2)? }),
                )
            })?
            .collect::<rusqlite::Result<_>>()?;
        out.push(json!({ "irn": irn, "name": name, "status": status, "firms": list }));
    }
    Ok((total, out))
}

/// The people export's columns.
pub const PEOPLE_EXPORT_COLUMNS: [&str; 6] = [
    "irn",
    "name",
    "status",
    "firm_frn",
    "firm_name",
    "customer_facing",
];

/// `GET /api/people.csv?filters`: one row per person-to-firm link, for the
/// firms passing the filters (all links without filters). Every cell is
/// text, so all get [`formula_safe`]. Only the header without register data.
pub async fn people_csv(
    State(st): State<AppState>,
    Query(pairs): Pairs,
) -> Result<Response, ApiError> {
    let pairs: Vec<(String, String)> = pairs.into_iter().filter(|(k, _)| k != "sort").collect();
    let query = filters::parse(&pairs).map_err(ApiError::BadRequest)?;
    let body = with_db(&st, move |conn| {
        let (cond, params) = query.filters.sql();
        let sql = format!(
            "SELECT r.irn, p.name, r.status, r.frn, f.name,
                    CASE WHEN r.is_client_facing = 1 THEN 'yes' ELSE 'no' END
             FROM person_role r JOIN firm f ON f.frn = r.frn
             LEFT JOIN person p ON p.irn = r.irn
             WHERE {cond}
             ORDER BY p.name, r.irn, f.name, r.frn"
        );
        let mut out = csv::Writer::from_writer(Vec::new());
        let err = |e: csv::Error| ApiError::Internal(e.to_string());
        out.write_record(PEOPLE_EXPORT_COLUMNS).map_err(err)?;
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(params_from_iter(params))?;
        while let Some(r) = rows.next()? {
            let record = (0..PEOPLE_EXPORT_COLUMNS.len())
                .map(|i| {
                    Ok(formula_safe(
                        r.get::<_, Option<String>>(i)?.unwrap_or_default(),
                    ))
                })
                .collect::<rusqlite::Result<Vec<_>>>()?;
            out.write_record(&record).map_err(err)?;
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
                "attachment; filename=\"fca-market-map-people.csv\"",
            ),
        ],
        body,
    )
        .into_response())
}
