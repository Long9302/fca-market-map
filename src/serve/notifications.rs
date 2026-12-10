//! `GET /api/notifications`: the notification feed the build found (see
//! `build::notify`), newest first, with counts by type and why some are
//! missing. Filtering, read and muted state are the page's.
//!
//! Person-level types (adviser moves, team moves) are only served when
//! adviser moves are enabled: ADVISER_MOVES_ENABLED from .env, else on for
//! a mock database and off for the real one.

use axum::Json;
use axum::extract::State;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use super::people::is_mock;
use super::{ApiError, AppState, with_db};
use crate::build::notify::{self, PERSON_TYPES, TYPES};

pub const REASON_NO_SNAPSHOTS: &str = "Notifications need two FCA Register snapshots: \
    collect a snapshot each month (collect --snapshot) and rebuild. Until then only stalled \
    sign-ups and nearby events are shown.";
pub const REASON_MOVES_OFF: &str = "Adviser moves are off: they name individual advisers, so \
    they are only shown with ADVISER_MOVES_ENABLED=true in .env, once the team has agreed how \
    person-level register data is used. They are on by default only for mock data.";
pub const REASON_NOT_BUILT: &str = "This database was built before notifications: run make build.";

/// ADVISER_MOVES_ENABLED from the environment: Some(true/false) when set.
pub fn adviser_moves_from_env() -> Option<bool> {
    let v = std::env::var("ADVISER_MOVES_ENABLED").ok()?;
    let v = v.trim();
    if v.eq_ignore_ascii_case("true") {
        Some(true)
    } else if v.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// Whether person-level notifications are shown: the setting, else on for
/// a mock database only.
pub fn adviser_moves_enabled(conn: &Connection, setting: Option<bool>) -> rusqlite::Result<bool> {
    Ok(match setting {
        Some(on) => on,
        None => is_mock(conn)?,
    })
}

/// A readable label per type, for the page's groups and the digest.
pub fn label(kind: &str) -> &'static str {
    match kind {
        notify::ADVISER_LEFT_CUSTOMER => "Adviser left a customer",
        notify::ADVISER_JOINED_CUSTOMER => "Adviser joined a customer",
        notify::TEAM_MOVE => "Team move",
        notify::CUSTOMER_LOSING => "Customer losing advisers",
        notify::CUSTOMER_GAINING => "Customer gaining advisers",
        notify::FIRM_LEFT_NETWORK => "Firm left a network",
        notify::FIRM_JOINED_NETWORK => "Firm joined a network",
        notify::FIRM_SWITCHED_NETWORK => "Firm switched network",
        notify::NEW_FIRM => "New firm",
        notify::NEW_PERMISSION => "New permission",
        notify::SIGNUP_STALLED => "Sign-up stalled",
        notify::CUSTOMER_ANNIVERSARY => "Customer anniversary",
        notify::EVENT_NEARBY => "Event nearby",
        _ => "Other",
    }
}

fn has_table(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'notification')",
        [],
        |r| r.get(0),
    )
}

fn stat(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT CAST(value AS TEXT) FROM build_stat WHERE key = ?1",
        [key],
        |r| r.get(0),
    )
    .optional()
}

/// Stored JSON parts, or null.
fn parts(stored: Option<String>) -> Value {
    stored
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null)
}

pub fn feed(conn: &Connection, moves_setting: Option<bool>) -> rusqlite::Result<Value> {
    let moves = adviser_moves_enabled(conn, moves_setting)?;
    let types: Vec<Value> = TYPES
        .iter()
        .map(|t| {
            json!({
                "type": t,
                "label": label(t),
                "person_level": PERSON_TYPES.contains(t),
            })
        })
        .collect();
    if !has_table(conn)? {
        return Ok(json!({
            "snapshots": Value::Null,
            "reason": REASON_NOT_BUILT,
            "moves_enabled": moves,
            "moves_reason": (!moves).then_some(REASON_MOVES_OFF),
            "types": types,
            "items": [],
            "hidden": 0,
        }));
    }
    let snapshots = match (
        stat(conn, notify::STAT_PREVIOUS)?,
        stat(conn, notify::STAT_LATEST)?,
    ) {
        (Some(p), Some(l)) => json!({ "previous": p, "latest": l }),
        _ => Value::Null,
    };
    let mut stmt = conn.prepare(
        "SELECT n.id, n.type, n.date, n.firm_frn, ff.name, n.other_frn, fo.name, n.irn,
                n.title, n.detail, n.region, n.network_frn, fn.name, n.source,
                e.event_id, e.name, e.date, e.town, e.postcode, e.latitude, e.longitude, e.url,
                n.title_parts, n.detail_parts
         FROM notification n
         LEFT JOIN firm ff ON ff.frn = n.firm_frn
         LEFT JOIN firm fo ON fo.frn = n.other_frn
         LEFT JOIN firm fn ON fn.frn = n.network_frn
         LEFT JOIN event e ON e.event_id = n.event_id
         ORDER BY n.date DESC, n.id",
    )?;
    let mut hidden = 0;
    let mut items = Vec::new();
    let rows = stmt.query_map([], |r| {
        let kind: String = r.get(1)?;
        let event = match r.get::<_, Option<i64>>(14)? {
            Some(id) => json!({
                "id": id, "name": r.get::<_, String>(15)?, "date": r.get::<_, String>(16)?,
                "town": r.get::<_, Option<String>>(17)?, "postcode": r.get::<_, Option<String>>(18)?,
                "latitude": r.get::<_, Option<f64>>(19)?, "longitude": r.get::<_, Option<f64>>(20)?,
                "url": r.get::<_, Option<String>>(21)?,
            }),
            None => Value::Null,
        };
        Ok((
            kind.clone(),
            json!({
                "id": r.get::<_, i64>(0)?,
                "type": kind,
                "date": r.get::<_, String>(2)?,
                "firm_frn": r.get::<_, Option<String>>(3)?,
                "firm_name": r.get::<_, Option<String>>(4)?,
                "other_frn": r.get::<_, Option<String>>(5)?,
                "other_name": r.get::<_, Option<String>>(6)?,
                "irn": r.get::<_, Option<String>>(7)?,
                "title": r.get::<_, String>(8)?,
                "detail": r.get::<_, Option<String>>(9)?,
                "region": r.get::<_, Option<String>>(10)?,
                "network_frn": r.get::<_, Option<String>>(11)?,
                "network_name": r.get::<_, Option<String>>(12)?,
                "source": r.get::<_, String>(13)?,
                "event": event,
                "title_parts": parts(r.get::<_, Option<String>>(22)?),
                "detail_parts": parts(r.get::<_, Option<String>>(23)?),
            }),
        ))
    })?;
    for row in rows {
        let (kind, item) = row?;
        if !moves && PERSON_TYPES.contains(&kind.as_str()) {
            hidden += 1;
            continue;
        }
        items.push(item);
    }
    Ok(json!({
        "snapshots": snapshots,
        "reason": snapshots.is_null().then_some(REASON_NO_SNAPSHOTS),
        "moves_enabled": moves,
        "moves_reason": (!moves).then_some(REASON_MOVES_OFF),
        "types": types,
        "items": items,
        "hidden": hidden,
    }))
}

pub async fn notifications(State(st): State<AppState>) -> Result<Json<Value>, ApiError> {
    let setting = st.adviser_moves;
    with_db(&st, move |conn| Ok(Json(feed(conn, setting)?))).await
}
