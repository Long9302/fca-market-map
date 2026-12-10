//! Advisers and movement: /api/movements, /api/meta, and the adviser parts
//! of /api/overview and /api/firms/{frn}.
//!
//! Adviser counts come only from people's client-facing roles
//! (`firm.client_facing_count`). The seed's headcount estimate and year
//! founded are unreliable and never read.

use axum::Json;
use axum::extract::{Query, State};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde_json::{Value, json};

use super::api::{parse, split_paging};
use super::filters::ProspectKind;
use super::obsidian::ProspectType;
use super::{ApiError, AppState, with_db};
use crate::build::LINK_SEED_FRN;
use crate::build::STAT_IS_DEMO;
use crate::build::people::{JOINED, LEFT, MOVED};
use crate::build::register::LINK_FCA_AR;

type Pairs = Query<Vec<(String, String)>>;

/// Movement types /api/movements accepts.
pub const MOVEMENT_TYPES: [&str; 3] = [MOVED, JOINED, LEFT];
/// Most recent movements in and out shown on a firm page.
pub const FIRM_MOVEMENTS: usize = 20;

/// True for the demo database (invented firms and people).
pub fn is_demo(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(conn
        .query_row(
            "SELECT value FROM build_stat WHERE key = ?1",
            [STAT_IS_DEMO],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
        .unwrap_or(0)
        == 1)
}

/// True when the database was built from the local mock FCA Register
/// (invented people and phone numbers).
pub fn is_mock(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(conn
        .query_row(
            "SELECT value FROM build_stat WHERE key = ?1",
            [crate::build::register::STAT_IS_MOCK],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
        .unwrap_or(0)
        == 1)
}

/// The onboarded list's state for the front end: `state` is ok, stale,
/// unknown or off (also for databases built before it existed); `as_of`
/// is when the list in use was fetched; `error` why the latest fetch failed.
fn obsidian_meta(conn: &Connection) -> rusqlite::Result<Value> {
    use crate::build::obsidian as o;
    let text = |k: &str| -> rusqlite::Result<Option<String>> {
        conn.query_row(
            "SELECT CAST(value AS TEXT) FROM build_stat WHERE key = ?1",
            [k],
            |r| r.get(0),
        )
        .optional()
    };
    let state = text(o::STAT_STATE)?.unwrap_or_else(|| o::STATE_OFF.to_string());
    let error = text(o::STAT_ERROR)?.map(|e| {
        e.strip_prefix("couldn't load the onboarded list: ")
            .unwrap_or(&e)
            .to_string()
    });
    // The kind only ("mock", "file", "metabase"): never the path or URL.
    let source = text(o::STAT_SOURCE)?
        .and_then(|s| s.split_whitespace().next().map(str::to_string))
        .filter(|s| s != "none");
    Ok(json!({
        "state": state,
        "source": source,
        "as_of": text(o::STAT_FETCHED_AT)?,
        "error": error,
        "is_mock": text(o::STAT_IS_MOCK)?.as_deref() == Some("1"),
    }))
}

/// The latest snapshot comparison: firm_movement's period, if any.
fn latest_period(conn: &Connection) -> rusqlite::Result<Option<(String, String)>> {
    conn.query_row(
        "SELECT period_start, period_end FROM firm_movement LIMIT 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

fn latest_snapshot(conn: &Connection) -> rusqlite::Result<Option<(i64, String)>> {
    conn.query_row(
        "SELECT snapshot_id, snapshot_date FROM snapshot
         ORDER BY snapshot_date DESC, snapshot_id DESC LIMIT 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

/// `GET /api/meta`: what the database holds (is it the demo, people and
/// snapshot dates), for labelling the front end.
pub async fn meta(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    let env_enabled = st.movement_enabled;
    with_db(&st, move |conn| {
        let (movements_enabled, movements_reason) = movement_status(conn, env_enabled)?;
        let count = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0));
        let period = latest_period(conn)?;
        Ok(Json(json!({
            "is_demo": is_demo(conn)?,
            "is_mock": is_mock(conn)?,
            "obsidian": obsidian_meta(conn)?,
            "movements_enabled": movements_enabled,
            "movements_reason": movements_reason,
            "people": count("SELECT COUNT(*) FROM person")?,
            "snapshots": count("SELECT COUNT(*) FROM snapshot")?,
            "latest_snapshot": latest_snapshot(conn)?.map(|s| s.1),
            "movement_period": period.map(|(start, end)| json!({ "start": start, "end": end })),
            "firms_with_advisers_counted": count(
                "SELECT COUNT(*) FROM firm WHERE client_facing_count IS NOT NULL",
            )?,
        })))
    })
    .await
}

fn side(frn: Option<String>, name: Option<String>) -> Value {
    match frn {
        Some(frn) => json!({ "frn": frn, "name": name }),
        None => Value::Null,
    }
}

/// Columns read by [`movement_json`], for `movement m` joined to its firms
/// as `ff` (from) and `tf` (to).
const MOVEMENT_COLUMNS: &str = "m.movement_id, m.detected_at, m.irn, m.name, m.type,
     m.from_frn, ff.name, m.to_frn, tf.name, m.effective_date";
const MOVEMENT_JOINS: &str = "FROM movement m
     LEFT JOIN firm ff ON ff.frn = m.from_frn
     LEFT JOIN firm tf ON tf.frn = m.to_frn";

fn movement_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "movement_id": r.get::<_, i64>(0)?,
        "detected_at": r.get::<_, String>(1)?,
        "irn": r.get::<_, String>(2)?,
        "name": r.get::<_, Option<String>>(3)?,
        "type": r.get::<_, String>(4)?,
        "from": side(r.get(5)?, r.get(6)?),
        "to": side(r.get(7)?, r.get(8)?),
        "effective_date": r.get::<_, Option<String>>(9)?,
    }))
}

pub const REASON_NO_PEOPLE: &str = "no people data yet";
pub const REASON_NOT_ENABLED: &str = "not enabled for this database";

/// Whether movements are served, and if not, why: the demo database always
/// is; the real one only with MOVEMENT_ENABLED=true and people data.
pub fn movement_status(
    conn: &Connection,
    env_enabled: bool,
) -> rusqlite::Result<(bool, Option<&'static str>)> {
    if is_demo(conn)? {
        return Ok((true, None));
    }
    let has_people: bool =
        conn.query_row("SELECT EXISTS (SELECT 1 FROM person_role)", [], |r| {
            r.get(0)
        })?;
    Ok(if !has_people {
        (false, Some(REASON_NO_PEOPLE))
    } else if !env_enabled {
        (false, Some(REASON_NOT_ENABLED))
    } else {
        (true, None)
    })
}

/// `since`, `type` and the shared filters, as both movement endpoints take them.
struct MovementQuery {
    since: Option<String>,
    types: Vec<String>,
    filters: super::filters::Filters,
}

impl MovementQuery {
    /// Parse the query; `paging` says whether page/page_size are allowed.
    fn parse(
        pairs: Vec<(String, String)>,
        paging: bool,
    ) -> Result<(Self, Option<super::api::Paging>), ApiError> {
        let mut since: Option<String> = None;
        let mut types: Vec<String> = Vec::new();
        let mut rest = Vec::new();
        for (key, value) in pairs {
            let v = value.trim();
            match key.as_str() {
                "since" if !v.is_empty() => {
                    if !is_date(v) {
                        return Err(ApiError::BadRequest(format!(
                            "since must be a date like 2026-10-01, got {v:?}"
                        )));
                    }
                    since = Some(v.to_string());
                }
                "since" => {}
                "type" => {
                    for t in v.split(',').map(str::trim).filter(|t| !t.is_empty()) {
                        if !MOVEMENT_TYPES.contains(&t) {
                            return Err(ApiError::BadRequest(format!(
                                "type must be one of {}, got {t:?}",
                                MOVEMENT_TYPES.join(", ")
                            )));
                        }
                        if !types.iter().any(|x| x == t) {
                            types.push(t.to_string());
                        }
                    }
                }
                "page" | "page_size" if !paging => {
                    return Err(ApiError::BadRequest(format!(
                        "{key} isn't supported by /api/movements/summary"
                    )));
                }
                "sort" | "q" => {
                    return Err(ApiError::BadRequest(format!(
                        "{key} isn't supported by the movement endpoints"
                    )));
                }
                _ => rest.push((key, value)),
            }
        }
        let (pages, rest) = if paging {
            let (p, rest) = split_paging(&rest).map_err(ApiError::BadRequest)?;
            (Some(p), rest)
        } else {
            (None, rest)
        };
        let filters = parse(&rest)?.filters;
        Ok((
            Self {
                since,
                types,
                filters,
            },
            pages,
        ))
    }

    /// WHERE clause over `movement m` and its parameters: a movement matches
    /// when the firm it left or joined passes the filters.
    fn sql(&self) -> (String, Vec<Sql>) {
        let (cond, mut params) = self.filters.sql();
        let mut wheres = vec![format!(
            "(m.from_frn IN (SELECT f.frn FROM firm f WHERE {cond})
              OR m.to_frn IN (SELECT f.frn FROM firm f WHERE {cond}))"
        )];
        params.extend(params.clone());
        if let Some(since) = &self.since {
            wheres.push("m.effective_date >= ?".into());
            params.push(Sql::Text(since.clone()));
        }
        if !self.types.is_empty() {
            wheres.push(format!(
                "m.type IN ({})",
                vec!["?"; self.types.len()].join(", ")
            ));
            params.extend(self.types.iter().cloned().map(Sql::Text));
        }
        (wheres.join(" AND "), params)
    }

    fn types_json(&self) -> Value {
        if self.types.is_empty() {
            json!(MOVEMENT_TYPES)
        } else {
            json!(self.types)
        }
    }
}

fn period_json(conn: &Connection) -> rusqlite::Result<Value> {
    Ok(latest_period(conn)?
        .map(|(start, end)| json!({ "start": start, "end": end }))
        .unwrap_or(Value::Null))
}

/// `GET /api/movements?since=YYYY-MM-DD&type=moved|joined|left&filters&page=&page_size=`:
/// adviser movements, newest first (effective date, then id). The shared
/// filters (network, region, ...) select firms; a movement is listed when
/// the firm it left or joined passes them. `type` may repeat or be
/// comma-separated. `total` counts every match. `enabled: false` (with a
/// `reason`) and no results unless movements are served for this database
/// (see [`movement_status`]).
pub async fn movements(
    State(st): State<AppState>,
    Query(pairs): Pairs,
) -> Result<Json<Value>, ApiError> {
    let (query, paging) = MovementQuery::parse(pairs, true)?;
    let paging = paging.expect("paging allowed");
    let env_enabled = st.movement_enabled;
    with_db(&st, move |conn| {
        let (enabled, reason) = movement_status(conn, env_enabled)?;
        let (mut total, mut results) = (0usize, Vec::new());
        if enabled {
            let (wheres, mut params) = query.sql();
            let n: i64 = conn.query_row(
                &format!("SELECT COUNT(*) {MOVEMENT_JOINS} WHERE {wheres}"),
                params_from_iter(params.iter()),
                |r| r.get(0),
            )?;
            total = usize::try_from(n).unwrap_or(0);
            let offset = (paging.page - 1).saturating_mul(paging.size);
            params.push(Sql::Integer(paging.size as i64));
            params.push(Sql::Integer(i64::try_from(offset).unwrap_or(i64::MAX)));
            results = conn
                .prepare(&format!(
                    "SELECT {MOVEMENT_COLUMNS} {MOVEMENT_JOINS} WHERE {wheres}
                     ORDER BY m.effective_date IS NULL, m.effective_date DESC, m.movement_id DESC
                     LIMIT ? OFFSET ?"
                ))?
                .query_map(params_from_iter(params.iter()), movement_json)?
                .collect::<rusqlite::Result<_>>()?;
        }
        Ok(Json(json!({
            "enabled": enabled,
            "reason": reason,
            "is_demo": is_demo(conn)?,
            "since": query.since,
            "types": query.types_json(),
            "period": period_json(conn)?,
            "total": total,
            "page": paging.page,
            "page_size": paging.size,
            "page_count": total.div_ceil(paging.size),
            "results": results,
        })))
    })
    .await
}

/// Firms listed in /api/movements/summary, busiest first.
pub const SUMMARY_FIRMS: usize = 10;

/// `GET /api/movements/summary?since=&type=&filters`: counts of the
/// movements /api/movements would list (by type), and the firms with the
/// most advisers joining plus leaving (moves both ways included). Same
/// `enabled` / `reason` as /api/movements.
pub async fn movements_summary(
    State(st): State<AppState>,
    Query(pairs): Pairs,
) -> Result<Json<Value>, ApiError> {
    let (query, _) = MovementQuery::parse(pairs, false)?;
    let env_enabled = st.movement_enabled;
    with_db(&st, move |conn| {
        let (enabled, reason) = movement_status(conn, env_enabled)?;
        let mut by_type = json!({ MOVED: 0, JOINED: 0, LEFT: 0 });
        let mut firms: Vec<Value> = Vec::new();
        let mut total = 0;
        if enabled {
            let (wheres, params) = query.sql();
            let mut stmt =
                conn.prepare(&format!("SELECT m.type, COUNT(*) {MOVEMENT_JOINS} WHERE {wheres} GROUP BY 1"))?;
            for row in stmt.query_map(params_from_iter(params.iter()), |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })? {
                let (t, n) = row?;
                by_type[t] = n.into();
                total += n;
            }
            // Each matching movement counts at the firm it joined (in) and
            // the firm it left (out), for firms passing the filters.
            let (cond, fparams) = query.filters.sql();
            let mut all = params.clone();
            all.extend(fparams.iter().cloned());
            all.extend(params.iter().cloned());
            all.extend(fparams.iter().cloned());
            firms = conn
                .prepare(&format!(
                    "SELECT x.frn, fm.name, SUM(x.dir = 'in'), SUM(x.dir = 'out'),
                            SUM(x.dir = 'in' AND x.type = 'moved'), SUM(x.dir = 'out' AND x.type = 'moved')
                     FROM (SELECT m.to_frn AS frn, 'in' AS dir, m.type {MOVEMENT_JOINS}
                           WHERE {wheres} AND m.to_frn IN (SELECT f.frn FROM firm f WHERE {cond})
                           UNION ALL
                           SELECT m.from_frn, 'out', m.type {MOVEMENT_JOINS}
                           WHERE {wheres} AND m.from_frn IN (SELECT f.frn FROM firm f WHERE {cond})) x
                     LEFT JOIN firm fm ON fm.frn = x.frn
                     GROUP BY x.frn ORDER BY COUNT(*) DESC, fm.name, x.frn LIMIT {SUMMARY_FIRMS}"
                ))?
                .query_map(params_from_iter(all.iter()), |r| {
                    let (joined, left): (i64, i64) = (r.get(2)?, r.get(3)?);
                    Ok(json!({
                        "frn": r.get::<_, String>(0)?,
                        "name": r.get::<_, Option<String>>(1)?,
                        "joined": joined, "left": left, "net": joined - left,
                        "moved_in": r.get::<_, i64>(4)?, "moved_out": r.get::<_, i64>(5)?,
                    }))
                })?
                .collect::<rusqlite::Result<_>>()?;
        }
        Ok(Json(json!({
            "enabled": enabled,
            "reason": reason,
            "is_demo": is_demo(conn)?,
            "since": query.since,
            "types": query.types_json(),
            "period": period_json(conn)?,
            "total": total,
            "by_type": by_type,
            "firms": firms,
        })))
    })
    .await
}

/// YYYY-MM-DD with plausible month and day.
fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && [0, 1, 2, 3, 5, 6, 8, 9]
            .iter()
            .all(|&i| b[i].is_ascii_digit())
        && matches!(s[5..7].parse::<u8>(), Ok(1..=12))
        && matches!(s[8..10].parse::<u8>(), Ok(1..=31))
}

/// Firm page additions: advice focus and its label, advisers (from the latest snapshot of
/// current roles) and recent movements in and out.
pub fn firm_people(conn: &Connection, frn: &str) -> rusqlite::Result<Vec<(&'static str, Value)>> {
    let (count, source, focus, label): (Option<i64>, String, Option<String>, Option<String>) = conn
        .query_row(
            "SELECT client_facing_count, client_facing_source, advice_focus, advice_label
             FROM firm WHERE frn = ?1",
            [frn],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;

    // Each adviser once, with every current role they hold at the firm.
    let list: Vec<Value> = match latest_snapshot(conn)? {
        None => Vec::new(),
        Some((id, _)) => conn
            .prepare(
                "SELECT s.irn, p.name, json_group_array(s.role)
                 FROM (SELECT irn, role FROM role_snapshot
                       WHERE snapshot_id = ?1 AND frn = ?2
                         AND irn IN (SELECT irn FROM role_snapshot
                                     WHERE snapshot_id = ?1 AND frn = ?2 AND is_client_facing = 1)
                       ORDER BY irn, is_client_facing DESC, role) s
                 LEFT JOIN person p ON p.irn = s.irn
                 GROUP BY s.irn ORDER BY p.name IS NULL, p.name, s.irn",
            )?
            .query_map(rusqlite::params![id, frn], |r| {
                let roles: String = r.get(2)?;
                Ok(json!({
                    "irn": r.get::<_, String>(0)?,
                    "name": r.get::<_, Option<String>>(1)?,
                    "roles": serde_json::from_str::<Value>(&roles).unwrap_or(Value::Null),
                }))
            })?
            .collect::<rusqlite::Result<_>>()?,
    };
    let advisers = json!({
        // NULL when the firm has no role data: never the seed headcount.
        "count": count,
        "source": source,
        "list": list,
    });

    let recent = |col: &str| -> rusqlite::Result<Vec<Value>> {
        conn.prepare(&format!(
            "SELECT {MOVEMENT_COLUMNS} {MOVEMENT_JOINS} WHERE m.{col} = ?1
             ORDER BY m.effective_date IS NULL, m.effective_date DESC, m.movement_id DESC
             LIMIT {FIRM_MOVEMENTS}"
        ))?
        .query_map([frn], movement_json)?
        .collect()
    };
    let summary = conn
        .query_row(
            "SELECT period_start, period_end, joined, left_firm, moved_in, moved_out
             FROM firm_movement WHERE frn = ?1",
            [frn],
            |r| {
                Ok(json!({
                    "period": { "start": r.get::<_, String>(0)?, "end": r.get::<_, String>(1)? },
                    "joined": r.get::<_, i64>(2)?, "left": r.get::<_, i64>(3)?,
                    "moved_in": r.get::<_, i64>(4)?, "moved_out": r.get::<_, i64>(5)?,
                }))
            },
        )
        .optional()?
        .or(latest_period(conn)?.map(|(start, end)| {
            json!({ "period": { "start": start, "end": end },
                    "joined": 0, "left": 0, "moved_in": 0, "moved_out": 0 })
        }))
        .unwrap_or(Value::Null);
    let movements = json!({
        "latest_period": summary,
        "in": recent("to_frn")?,
        "out": recent("from_frn")?,
    });
    Ok(vec![
        ("advice_focus", focus.into()),
        ("advice_label", label.into()),
        ("advisers", advisers),
        ("movements", movements),
        ("is_demo", is_demo(conn)?.into()),
    ])
}

/// Adviser size bands (label, low, high), inclusive. Firms with 0 and with
/// no value are counted apart (`zero`, `unknown`).
pub const ADVISER_BANDS: [(&str, i64, i64); 5] = [
    ("1", 1, 1),
    ("2–5", 2, 5),
    ("6–10", 6, 10),
    ("11–50", 11, 50),
    ("50+", 51, i64::MAX),
];

/// Best prospects per page in the overview's table (all are in the export).
pub const PROSPECTS_LISTED: usize = 20;

pub type Rows<'a> = &'a dyn Fn(&str) -> rusqlite::Result<Vec<Vec<Value>>>;

/// True once any firm has an FCA adviser count.
pub fn has_adviser_data(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM firm WHERE client_facing_count IS NOT NULL)",
        [],
        |r| r.get(0),
    )
}

/// The overview's `firm_size` block: advisers (FCA client-facing counts)
/// over `sel`, the filtered firms. Without adviser counts in the selection:
/// `available: false` and nothing else.
pub fn firm_size(rows: Rows) -> rusqlite::Result<Value> {
    let int = |v: &Value| v.as_i64().unwrap_or(0);
    let col = "client_facing_count";
    let known = int(&rows(&format!("SELECT COUNT({col}) FROM sel"))?[0][0]);
    if known == 0 {
        return Ok(json!({ "available": false, "known": 0 }));
    }
    let band_arms: String = ADVISER_BANDS
        .iter()
        .map(|(label, lo, hi)| format!(" WHEN {col} BETWEEN {lo} AND {hi} THEN '{label}'"))
        .collect();
    let counted: std::collections::HashMap<String, i64> = rows(&format!(
        "SELECT CASE WHEN {col} IS NULL THEN 'unknown' WHEN {col} <= 0 THEN 'zero'{band_arms} END,
                COUNT(*) FROM sel GROUP BY 1"
    ))?
    .into_iter()
    .map(|r| (r[0].as_str().unwrap_or_default().to_string(), int(&r[1])))
    .collect();
    let get = |k: &str| counted.get(k).copied().unwrap_or(0);
    let bands: Vec<Value> = ADVISER_BANDS
        .iter()
        .map(|b| json!({ "band": b.0, "count": get(b.0) }))
        .collect();
    let by_region: Vec<Value> = rows(&format!(
        "SELECT region, COUNT(*), COUNT({col}), COALESCE(SUM({col}), 0)
         FROM sel GROUP BY region ORDER BY region IS NULL, 4 DESC, 2 DESC, region"
    ))?
    .into_iter()
    .map(|r| json!({ "region": r[0], "firms": r[1], "known": r[2], "sum": r[3] }))
    .collect();
    let by_network: Vec<Value> = rows(&format!(
        "SELECT m.network_frn, n.name, COUNT(DISTINCT f.frn), COUNT(f.{col}),
                COALESCE(SUM(f.{col}), 0)
         FROM sel f JOIN current_network_member m ON m.member_frn = f.frn
         LEFT JOIN firm n ON n.frn = m.network_frn
         GROUP BY m.network_frn HAVING COUNT(f.{col}) > 0
         ORDER BY 5 DESC, n.name, m.network_frn LIMIT 10"
    ))?
    .into_iter()
    .map(
        |r| json!({ "network_frn": r[0], "name": r[1], "firms": r[2], "known": r[3], "sum": r[4] }),
    )
    .collect();
    Ok(json!({
        "available": true,
        "known": known,
        "bands": bands,
        "zero": get("zero"),
        "unknown": get("unknown"),
        "by_region": by_region,
        "by_network": by_network,
    }))
}

/// One prospect list among `sel` (the `prospects` filter's rule for
/// `kind`): the count, the rules in words and one page (1-based) of
/// PROSPECTS_LISTED. Best: most advisers first once adviser data exists,
/// else by name; win back: by size; expand: biggest gap (register advisers
/// minus active on Obsidian) first. FRN breaks ties, so pages never overlap
/// or skip firms; a page past the end is empty.
pub fn prospect_list(
    rows: Rows,
    kind: ProspectKind,
    only: Option<ProspectType>,
    advisers: bool,
    customers_known: bool,
    page: usize,
) -> rusqlite::Result<Value> {
    let all = kind.sql();
    // DA and AR counts for the All / DA / AR switch (whichever is chosen).
    let by_type = rows(&format!(
        "SELECT COALESCE(SUM(f.type = '{da}'), 0), COALESCE(SUM(f.type = '{ar}'), 0)
         FROM sel f WHERE {all}",
        da = ProspectType::Da.firm_type(),
        ar = ProspectType::Ar.firm_type()
    ))?;
    let cond = match only {
        Some(t) => format!("{all} AND f.type = '{}'", t.firm_type()),
        None => all,
    };
    let count = rows(&format!("SELECT COUNT(*) FROM sel f WHERE {cond}"))?[0][0]
        .as_i64()
        .unwrap_or(0);
    let order = super::obsidian::prospect_order(kind, advisers);
    let offset = (page.max(1) - 1).saturating_mul(PROSPECTS_LISTED);
    let top: Vec<Value> = rows(&format!(
        "SELECT f.frn, f.name, c.town, f.region, f.client_facing_count,
                (SELECT pc.phone FROM firm_contact pc
                 WHERE pc.frn = f.frn AND TRIM(COALESCE(pc.phone, '')) <> '' ORDER BY pc.rowid LIMIT 1),
                {size}, os.status, os.active_adviser_count, os.first_signed_up,
                f.type, n.frn, n.name
         FROM sel f LEFT JOIN firm_contact c
           ON c.rowid = (SELECT MIN(rowid) FROM firm_contact WHERE frn = f.frn)
         LEFT JOIN obsidian_status os ON os.frn = f.frn
         LEFT JOIN firm n ON f.type = '{ar}' AND n.frn = (
           SELECT m.network_frn FROM current_network_member m WHERE m.member_frn = f.frn
           ORDER BY m.link_source = '{LINK_FCA_AR}' DESC, m.link_source = '{LINK_SEED_FRN}' DESC, m.network_frn LIMIT 1)
         WHERE {cond} ORDER BY {order} LIMIT {PROSPECTS_LISTED} OFFSET {offset}",
        size = super::size::size_columns(),
        ar = ProspectType::Ar.firm_type()
    ))?
    .into_iter()
    .map(|r| {
        let size = super::size::Size::new(
            r[6].as_i64().is_some_and(|v| v != 0),
            r[7].as_i64().unwrap_or(0),
            r[8].as_i64(),
            r[9].as_i64(),
            r[10].as_str().map(String::from),
        );
        let mut v = json!({ "frn": r[0], "name": r[1], "town": r[2], "region": r[3],
                            "advisers": r[4], "phone": r[5], "size": size.json(),
                            "type": match r[14].as_str() {
                                Some(t) if t == ProspectType::Da.firm_type() => json!("DA"),
                                Some(t) if t == ProspectType::Ar.firm_type() => json!("AR"),
                                _ => Value::Null,
                            },
                            "network": if r[15].is_null() { Value::Null } else { json!({ "frn": r[15], "name": r[16] }) } });
        match kind {
            ProspectKind::Expand => {
                let (reg, active) = (r[4].as_i64().unwrap_or(0), r[12].as_i64().unwrap_or(0));
                v["obsidian_advisers"] = active.into();
                v["gap"] = (reg - active).into();
            }
            ProspectKind::WinBack => v["first_signed_up"] = r[13].clone(),
            ProspectKind::Best => {}
        }
        v
    })
    .collect();
    let rules = kind.rules(advisers, customers_known);
    Ok(
        json!({ "kind": kind.value(), "count": count, "rules": rules, "listed": top.len(), "top": top,
               "page": page.max(1), "page_size": PROSPECTS_LISTED, "offset": offset,
               "page_count": (count.max(0) as usize).div_ceil(PROSPECTS_LISTED),
               "by_advisers": advisers, "customers_excluded": kind == ProspectKind::Best && customers_known,
               "prospect_type": only.map(|t| t.value()),
               "by_type": { "da": by_type[0][0], "ar": by_type[0][1] },
               "filter": { "prospects": if kind == ProspectKind::Best { json!(true) } else { json!(kind.value()) } } }),
    )
}
