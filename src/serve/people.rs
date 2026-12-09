//! Advisers and movement: /api/movements, /api/meta, and the adviser parts
//! of /api/overview and /api/firms/{frn}.
//!
//! Adviser counts come only from people's client-facing roles
//! (`firm.client_facing_count`); the seed's headcount estimate is a separate
//! measure and is never used in their place.

use axum::Json;
use axum::extract::{Query, State};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde_json::{Value, json};

use super::api::{parse, split_paging};
use super::filters::{PROSPECT_MIN, prospect_sql};
use super::{ApiError, AppState, with_db};
use crate::build::STAT_IS_DEMO;
use crate::build::people::{JOINED, LEFT, MOVED};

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

/// Firm page additions: advice focus, advisers (from the latest snapshot of
/// current roles) and recent movements in and out.
pub fn firm_people(conn: &Connection, frn: &str) -> rusqlite::Result<Vec<(&'static str, Value)>> {
    let (focus, other, count, source): (Option<String>, Option<String>, Option<i64>, String) = conn
        .query_row(
            "SELECT advice_focus, other_services, client_facing_count, client_facing_source
             FROM firm WHERE frn = ?1",
            [frn],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
    let other_services: Value = other
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);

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
        ("other_services", other_services),
        ("advisers", advisers),
        ("movements", movements),
        ("is_demo", is_demo(conn)?.into()),
    ])
}

/// The size measures /api/overview's `measure` parameter takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Measure {
    /// The seed's headcount estimate (third-party; not client-facing).
    Headcount,
    /// Advisers: current client-facing people from the FCA Register.
    Advisers,
}

impl Measure {
    pub fn parse(v: &str) -> Result<Self, String> {
        match v.trim() {
            "" | "headcount" => Ok(Self::Headcount),
            "advisers" => Ok(Self::Advisers),
            other => Err(format!(
                "measure must be headcount or advisers, got {other:?}"
            )),
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Headcount => "headcount",
            Self::Advisers => "advisers",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Headcount => "Headcount (seed estimate, not client-facing)",
            Self::Advisers => "Advisers (client-facing, FCA Register)",
        }
    }
    /// The `sel` column holding this measure.
    fn col(self) -> &'static str {
        match self {
            Self::Headcount => "headcount",
            Self::Advisers => "client_facing_count",
        }
    }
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

/// Best prospects listed in the overview (the rest are in the export).
pub const PROSPECTS_LISTED: usize = 20;

/// Advisers at most this share of staff: likely a mixed firm.
pub const STAFF_HEAVY_SHARE: f64 = 0.1;
/// Most firms listed in `advisers_vs_staff.points`.
pub const MAX_POINTS: usize = 5000;

type Rows<'a> = &'a dyn Fn(&str) -> rusqlite::Result<Vec<Vec<Value>>>;

/// The overview's `firm_size` block for one measure, over `sel` (the
/// filtered firms with `headcount` and `client_facing_count`). For advisers
/// with no counts in the selection: `available: false` and nothing else.
pub fn firm_size(rows: Rows, measure: Measure) -> rusqlite::Result<Value> {
    let int = |v: &Value| v.as_i64().unwrap_or(0);
    let col = measure.col();
    let known = int(&rows(&format!("SELECT COUNT({col}) FROM sel"))?[0][0]);
    let head = json!({ "measure": measure.key(), "label": measure.label() });
    if measure == Measure::Advisers && known == 0 {
        return Ok(json!({ "measure": measure.key(), "label": measure.label(),
                          "available": false, "known": 0 }));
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
         FROM sel f JOIN network_member m ON m.member_frn = f.frn
         LEFT JOIN firm n ON n.frn = m.network_frn
         GROUP BY m.network_frn HAVING COUNT(f.{col}) > 0
         ORDER BY 5 DESC, n.name, m.network_frn LIMIT 10"
    ))?
    .into_iter()
    .map(
        |r| json!({ "network_frn": r[0], "name": r[1], "firms": r[2], "known": r[3], "sum": r[4] }),
    )
    .collect();
    let focus: Vec<Value> = rows(&format!(
        "SELECT advice_focus, COUNT(*), COUNT({col}), COALESCE(SUM({col}), 0)
         FROM sel GROUP BY 1 ORDER BY advice_focus IS NULL, advice_focus = 'mixed', advice_focus"
    ))?
    .into_iter()
    .map(|r| json!({ "focus": r[0], "firms": r[1], "known": r[2], "sum": r[3] }))
    .collect();
    // Best prospects (the `prospects` filter's rule), biggest first.
    let prospect = prospect_sql(&format!("f.{col}"));
    let prospects = int(&rows(&format!("SELECT COUNT(*) FROM sel f WHERE {prospect}"))?[0][0]);
    let top: Vec<Value> = rows(&format!(
        "SELECT f.frn, f.name, c.town, f.region, f.{col},
                (SELECT pc.phone FROM firm_contact pc
                 WHERE pc.frn = f.frn AND TRIM(COALESCE(pc.phone, '')) <> '' ORDER BY pc.rowid LIMIT 1)
         FROM sel f LEFT JOIN firm_contact c
           ON c.rowid = (SELECT MIN(rowid) FROM firm_contact WHERE frn = f.frn)
         WHERE {prospect} ORDER BY f.{col} DESC, f.name, f.frn LIMIT {PROSPECTS_LISTED}"
    ))?
    .into_iter()
    .map(|r| {
        json!({ "frn": r[0], "name": r[1], "town": r[2], "region": r[3],
                "value": r[4], "phone": r[5] })
    })
    .collect();
    let size_rule = match measure {
        Measure::Headcount => {
            format!("{PROSPECT_MIN} or more staff (seed estimate; may include non-advisers)")
        }
        Measure::Advisers => format!("{PROSPECT_MIN} or more advisers (FCA Register)"),
    };
    let rules = [
        "Directly authorised: decides for itself, not through a network".to_string(),
        "Pure advice: no accountancy, legal or software services".to_string(),
        size_rule,
        "Has a phone number".to_string(),
    ];
    let mut out = head;
    let obj = out.as_object_mut().expect("object");
    for (k, v) in [
        ("available", json!(known > 0)),
        ("known", json!(known)),
        ("bands", json!(bands)),
        ("zero", json!(get("zero"))),
        ("unknown", json!(get("unknown"))),
        ("by_region", json!(by_region)),
        ("by_network", json!(by_network)),
        ("focus", json!(focus)),
        (
            "best_prospects",
            json!({ "count": prospects, "rules": rules, "listed": top.len(),
                    "top": top, "filter": { "prospects": measure.key() } }),
        ),
    ] {
        obj.insert(k.into(), v);
    }
    Ok(out)
}

/// Advisers beside staff (seed headcount) for each firm that has both, to
/// spot mixed firms: many staff, few advisers. The two are shown side by
/// side, never combined into one count.
pub fn advisers_vs_staff(rows: Rows) -> rusqlite::Result<Value> {
    let points: Vec<Value> = rows(&format!(
        "SELECT frn, name, advice_focus, client_facing_count, headcount FROM sel
         WHERE client_facing_count IS NOT NULL AND headcount IS NOT NULL
         ORDER BY headcount DESC, frn LIMIT {MAX_POINTS}"
    ))?
    .into_iter()
    .map(|r| {
        json!({ "frn": r[0], "name": r[1], "advice_focus": r[2],
                "advisers": r[3], "staff": r[4] })
    })
    .collect();
    let staff_heavy = points
        .iter()
        .filter(|p| {
            let (a, s) = (p["advisers"].as_f64(), p["staff"].as_f64());
            matches!((a, s), (Some(a), Some(s)) if s > 0.0 && a / s <= STAFF_HEAVY_SHARE)
        })
        .count();
    Ok(json!({
        "available": !points.is_empty(),
        "staff_heavy_share": STAFF_HEAVY_SHARE,
        "staff_heavy": staff_heavy,
        "points": points,
    }))
}
