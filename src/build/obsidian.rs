//! Join the onboarded list (which firms use Obsidian, see
//! [`crate::onboarded`]) into `obsidian_status`: one row per firm, joined
//! on the trimmed FRN; firms with no row get `NONE`. Rows whose FRN matches
//! no firm go to `obsidian_unmatched` and are counted, never dropped
//! silently. The source and fetch time go in build_stat.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use rusqlite::{Connection, params};

use crate::onboarded::{OnboardedRow, STATUS_CUSTOMER, STATUS_NONE, STATUS_UNKNOWN, STATUSES};

pub const STAT_SOURCE: &str = "onboarded_source";
pub const STAT_FETCHED_AT: &str = "onboarded_fetched_at";
pub const STAT_ERROR: &str = "onboarded_error";
pub const STAT_IS_MOCK: &str = "onboarded_is_mock";
/// 1 when this build couldn't fetch the list and kept the previous
/// build's statuses (source and fetch date are the previous ones).
pub const STAT_STALE: &str = "onboarded_stale";
/// What the app can rely on: `ok` (fetched this build), `stale` (kept from
/// the previous build), `unknown` (couldn't be loaded, every firm UNKNOWN)
/// or `off` (ONBOARDED_SOURCE not set).
pub const STAT_STATE: &str = "onboarded_state";
pub const STATE_OK: &str = "ok";
pub const STATE_STALE: &str = "stale";
pub const STATE_UNKNOWN: &str = "unknown";
pub const STATE_OFF: &str = "off";

#[derive(Debug, Default)]
pub struct ObsidianSummary {
    /// Set when the fetch failed and the previous build's list was kept:
    /// the fetch error.
    pub stale_reason: Option<String>,
    pub source: String,
    pub fetched_at: String,
    pub rows: usize,
    pub by_status: Vec<(String, i64)>,
    pub matched: i64,
    /// Rows whose status isn't CUSTOMER, SIGNING_UP or FORMER (kept as sent).
    pub unexpected_status: i64,
    /// Rows repeating an FRN already seen (after trimming): the first wins.
    pub duplicate_frns: Vec<String>,
    /// (trimmed FRN, status) of rows matching no firm.
    pub unmatched: Vec<(String, String)>,
    /// (FRN, name, status) of matched networks.
    pub network_frns: Vec<(String, Option<String>, String)>,
    /// Current members of a CUSTOMER network, and those of them that aren't
    /// customers themselves.
    pub ars_network_customer: i64,
    pub ars_network_customer_not_self: i64,
}

/// The fetch failed and there was no previous list: every firm UNKNOWN.
pub fn mark_unknown(conn: &Connection, source: &str, error: &str) -> rusqlite::Result<usize> {
    conn.execute_batch("DELETE FROM obsidian_status; DELETE FROM obsidian_unmatched;")?;
    let n = conn.execute(
        "INSERT INTO obsidian_status (frn, status, firm_count, active_adviser_count, first_signed_up)
         SELECT frn, ?1, 0, 0, NULL FROM firm",
        [STATUS_UNKNOWN],
    )?;
    record_missing(conn, source, Some(error))?;
    set(conn, STAT_STALE, false)?;
    set(conn, STAT_STATE, STATE_UNKNOWN)?;
    Ok(n)
}

/// No list this build: why, for the report and build_stat.
pub fn record_missing(
    conn: &Connection,
    source: &str,
    error: Option<&str>,
) -> rusqlite::Result<()> {
    set(conn, STAT_SOURCE, source)?;
    if let Some(e) = error {
        set(conn, STAT_ERROR, e)?;
    }
    Ok(())
}

fn set(conn: &Connection, key: &str, value: impl rusqlite::ToSql) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO build_stat (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}

/// The list as the previous build stored it, to keep when a fetch fails.
#[derive(Debug)]
pub struct Previous {
    pub rows: Vec<OnboardedRow>,
    pub source: String,
    pub fetched_at: String,
    pub is_mock: bool,
}

/// Reads the list back from the database this build replaces: matched rows
/// (not NONE) and unmatched rows, with the source and original fetch date.
/// None if there's no such file or it never loaded a list.
pub fn read_previous(path: &Path) -> rusqlite::Result<Option<Previous>> {
    if !path.exists() {
        return Ok(None);
    }
    let prev = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tables: i64 = prev.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'
         AND name IN ('obsidian_status', 'obsidian_unmatched', 'build_stat')",
        [],
        |r| r.get(0),
    )?;
    if tables < 3 {
        return Ok(None);
    }
    let stat = |k: &str| -> rusqlite::Result<Option<rusqlite::types::Value>> {
        prev.query_row("SELECT value FROM build_stat WHERE key = ?1", [k], |r| {
            r.get(0)
        })
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e => Err(e),
        })
    };
    use rusqlite::types::Value as V;
    let (Some(V::Text(source)), Some(V::Text(fetched_at))) =
        (stat(STAT_SOURCE)?, stat(STAT_FETCHED_AT)?)
    else {
        return Ok(None);
    };
    let is_mock = matches!(stat(STAT_IS_MOCK)?, Some(V::Integer(1)));
    let rows = prev
        .prepare(&format!(
            "SELECT frn, status, firm_count, active_adviser_count, COALESCE(first_signed_up, '')
             FROM obsidian_status WHERE status <> '{STATUS_NONE}'
             UNION ALL
             SELECT frn, status, firm_count, active_adviser_count, COALESCE(first_signed_up, '')
             FROM obsidian_unmatched
             ORDER BY 1"
        ))?
        .query_map([], |r| {
            Ok(OnboardedRow {
                frn: r.get(0)?,
                obsidian_status: r.get(1)?,
                firm_count: r.get(2)?,
                active_adviser_count: r.get(3)?,
                first_signed_up: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some(Previous {
        rows,
        source,
        fetched_at,
        is_mock,
    }))
}

/// Join a freshly fetched list.
pub fn apply(
    conn: &Connection,
    rows: &[OnboardedRow],
    source: &str,
    is_mock: bool,
) -> rusqlite::Result<ObsidianSummary> {
    let now: String = conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')", [], |r| {
        r.get(0)
    })?;
    join(conn, rows, source, is_mock, &now, None)
}

/// The fetch failed: join the previous build's list again (against this
/// build's firms), keeping its source and fetch date, and mark it stale.
pub fn apply_previous(
    conn: &Connection,
    prev: &Previous,
    error: &str,
) -> rusqlite::Result<ObsidianSummary> {
    join(
        conn,
        &prev.rows,
        &prev.source,
        prev.is_mock,
        &prev.fetched_at,
        Some(error),
    )
}

fn join(
    conn: &Connection,
    rows: &[OnboardedRow],
    source: &str,
    is_mock: bool,
    fetched_at: &str,
    stale_reason: Option<&str>,
) -> rusqlite::Result<ObsidianSummary> {
    let fetched_at = fetched_at.to_string();
    let mut s = ObsidianSummary {
        stale_reason: stale_reason.map(str::to_string),
        source: source.to_string(),
        fetched_at,
        rows: rows.len(),
        ..Default::default()
    };

    conn.execute_batch(&format!(
        "DELETE FROM obsidian_status; DELETE FROM obsidian_unmatched;
         INSERT INTO obsidian_status (frn, status, firm_count, active_adviser_count, first_signed_up)
         SELECT frn, '{STATUS_NONE}', 0, 0, NULL FROM firm;"
    ))?;
    let mut seen = std::collections::HashSet::new();
    let mut update = conn.prepare(
        "UPDATE obsidian_status SET status = ?2, firm_count = ?3, active_adviser_count = ?4,
         first_signed_up = ?5 WHERE frn = ?1",
    )?;
    let mut unmatched = conn.prepare(
        "INSERT INTO obsidian_unmatched (frn, status, firm_count, active_adviser_count, first_signed_up)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    let mut by_status: BTreeMap<String, i64> = BTreeMap::new();
    for r in rows {
        let frn = r.frn.trim();
        if !seen.insert(frn.to_string()) {
            s.duplicate_frns.push(frn.to_string());
            continue;
        }
        let status = r.obsidian_status.trim();
        *by_status.entry(status.to_string()).or_default() += 1;
        if !STATUSES.contains(&status) {
            s.unexpected_status += 1;
        }
        let date = Some(r.first_signed_up.trim()).filter(|d| !d.is_empty());
        let vals = params![frn, status, r.firm_count, r.active_adviser_count, date];
        if update.execute(vals)? == 1 {
            s.matched += 1;
        } else {
            unmatched.execute(vals)?;
            s.unmatched.push((frn.to_string(), status.to_string()));
        }
    }
    s.by_status = by_status.into_iter().collect();

    s.network_frns = conn
        .prepare(
            "SELECT f.frn, f.name, o.status FROM obsidian_status o JOIN firm f ON f.frn = o.frn
             WHERE f.is_network = 1 AND o.status <> ?1 ORDER BY f.frn",
        )?
        .query_map([STATUS_NONE], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    (s.ars_network_customer, s.ars_network_customer_not_self) = conn.query_row(
        "SELECT COUNT(DISTINCT m.member_frn),
                COUNT(DISTINCT CASE WHEN own.status <> ?1 THEN m.member_frn END)
         FROM current_network_member m
         JOIN obsidian_status net ON net.frn = m.network_frn AND net.status = ?1
         JOIN obsidian_status own ON own.frn = m.member_frn
         JOIN firm f ON f.frn = m.member_frn AND f.is_network = 0",
        [STATUS_CUSTOMER],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    set(conn, STAT_SOURCE, &s.source)?;
    set(conn, STAT_FETCHED_AT, &s.fetched_at)?;
    set(conn, STAT_IS_MOCK, is_mock)?;
    set(conn, STAT_STALE, stale_reason.is_some())?;
    set(
        conn,
        STAT_STATE,
        if stale_reason.is_some() {
            STATE_STALE
        } else {
            STATE_OK
        },
    )?;
    if let Some(e) = stale_reason {
        set(conn, STAT_ERROR, e)?;
    }
    set(conn, "onboarded_rows", s.rows as i64)?;
    set(conn, "onboarded_matched", s.matched)?;
    set(conn, "onboarded_unmatched", s.unmatched.len() as i64)?;
    set(conn, "onboarded_unexpected_status", s.unexpected_status)?;
    set(
        conn,
        "onboarded_duplicate_frns",
        s.duplicate_frns.len() as i64,
    )?;
    set(conn, "onboarded_network_frns", s.network_frns.len() as i64)?;
    set(
        conn,
        "onboarded_ars_network_customer",
        s.ars_network_customer,
    )?;
    set(
        conn,
        "onboarded_ars_network_customer_not_self",
        s.ars_network_customer_not_self,
    )?;
    Ok(s)
}

impl fmt::Display for ObsidianSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(e) = &self.stale_reason {
            writeln!(f, "Obsidian status: KEPT FROM THE PREVIOUS BUILD: {e}")?;
        }
        writeln!(
            f,
            "Obsidian status: {} rows from {} (fetched {})",
            self.rows, self.source, self.fetched_at
        )?;
        for (status, n) in &self.by_status {
            writeln!(f, "  {n:>7}  {status}")?;
        }
        if self.unexpected_status > 0 {
            writeln!(
                f,
                "  rows with an unexpected status (not {}): {}",
                STATUSES.join(", "),
                self.unexpected_status
            )?;
        }
        writeln!(f, "  matched to a firm: {}", self.matched)?;
        if !self.duplicate_frns.is_empty() {
            writeln!(
                f,
                "  duplicate FRNs (first row kept): {}",
                self.duplicate_frns.join(", ")
            )?;
        }
        writeln!(f, "  FRNs matching no firm: {}", self.unmatched.len())?;
        for (frn, status) in &self.unmatched {
            writeln!(f, "    {frn}  {status}")?;
        }
        writeln!(f, "  networks in the list: {}", self.network_frns.len())?;
        for (frn, name, status) in &self.network_frns {
            writeln!(f, "    {frn}  {status}  {}", name.as_deref().unwrap_or("-"))?;
        }
        writeln!(
            f,
            "  appointed representatives whose network is a customer: {} ({} not customers themselves)",
            self.ars_network_customer, self.ars_network_customer_not_self
        )
    }
}
