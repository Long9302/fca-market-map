//! Network changes from the FCA Register's AR lists: firms that joined a
//! network in the last 6 months and firms that left one in the last 12.
//! Every date is the AR list's effective from / to date. "Last N months"
//! runs back from the latest such date in the data (for joins and leaves
//! apart), so it tracks the data's own date, not the day it's viewed.
//! Without AR lists (the seed version) there is nothing to show.

use rusqlite::Connection;
use serde_json::{Value, json};

use super::people::Rows;
use crate::build::register::LINK_FCA_AR;

pub const JOINED: &str = "joined_6m";
pub const LEFT: &str = "left_12m";
pub const JOINED_MONTHS: i64 = 6;
pub const LEFT_MONTHS: i64 = 12;

/// (filter value, date column, months back)
fn rule(value: &str) -> Option<(&'static str, i64)> {
    match value {
        JOINED => Some(("effective_from", JOINED_MONTHS)),
        LEFT => Some(("effective_to", LEFT_MONTHS)),
        _ => None,
    }
}

pub fn is_value(value: &str) -> bool {
    rule(value).is_some()
}

/// Start of the window (exclusive) for a date column, as SQL.
fn since_sql(col: &str, months: i64) -> String {
    format!(
        "date((SELECT MAX({col}) FROM network_member WHERE link_source = '{LINK_FCA_AR}'),
              '-{months} months')"
    )
}

/// The AR-list rows of `f` inside the window, for a filter value.
fn window(col: &str, months: i64) -> String {
    format!(
        "m.link_source = '{LINK_FCA_AR}' AND m.{col} IS NOT NULL AND m.{col} > {}",
        since_sql(col, months)
    )
}

/// The filter condition on `firm f` for `network_change=<value>`.
pub fn filter_sql(value: &str) -> Option<String> {
    let (col, months) = rule(value)?;
    Some(format!(
        "EXISTS (SELECT 1 FROM network_member m WHERE m.member_frn = f.frn AND {})",
        window(col, months)
    ))
}

/// The overview's `network_changes` over `sel` (the filtered firms): each
/// count is what `network_change=<value>` with the same filters lists.
pub fn network_changes(conn: &Connection, rows: Rows) -> rusqlite::Result<Value> {
    let has_ar: bool = conn.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM network_member WHERE link_source = '{LINK_FCA_AR}')"
        ),
        [],
        |r| r.get(0),
    )?;
    if !has_ar {
        return Ok(json!({ "available": false }));
    }
    let block = |value: &str| -> rusqlite::Result<Value> {
        let (col, months) = rule(value).expect("known value");
        let (since, until): (Option<String>, Option<String>) = conn.query_row(
            &format!(
                "SELECT {}, (SELECT MAX({col}) FROM network_member WHERE link_source = '{LINK_FCA_AR}')",
                since_sql(col, months)
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let count = rows(&format!(
            "SELECT COUNT(*) FROM sel f WHERE {}",
            filter_sql(value).expect("known value")
        ))?[0][0]
            .as_i64()
            .unwrap_or(0);
        let examples: Vec<Value> = rows(&format!(
            "SELECT f.frn, f.name, m.network_frn, COALESCE(n.name, m.network_frn), m.{col}
             FROM sel f JOIN network_member m ON m.member_frn = f.frn AND {}
             LEFT JOIN firm n ON n.frn = m.network_frn
             ORDER BY m.{col} DESC, f.name, f.frn LIMIT 5",
            window(col, months)
        ))?
        .into_iter()
        .map(|r| {
            json!({ "frn": r[0], "name": r[1], "network_frn": r[2], "network_name": r[3],
                    "date": r[4] })
        })
        .collect();
        // On the AR lists but outside the map's scope (not loaded): not in
        // the count or the filter, counted apart.
        let not_loaded: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(DISTINCT m.member_frn) FROM network_member m
                 WHERE {} AND m.member_frn NOT IN (SELECT frn FROM firm)",
                window(col, months)
            ),
            [],
            |r| r.get(0),
        )?;
        Ok(json!({
            "count": count, "months": months, "since": since, "until": until,
            "examples": examples, "not_loaded": not_loaded,
            "filter": { "network_change": value },
        }))
    };
    Ok(json!({ "available": true, "joined": block(JOINED)?, "left": block(LEFT)? }))
}
