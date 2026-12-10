//! People: roles, snapshots of current roles, client-facing counts and
//! adviser movements.
//!
//! `person` and `person_role` are filled from the FCA Register later (and
//! from the demo fixture now). Each build snapshots the current roles; when
//! two snapshots exist, the latest is compared with the one before to find
//! advisers (client-facing people) who moved, joined or left.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::Path;

use rusqlite::{Connection, params};

/// Left one firm and joined another within this many days: a move.
pub const MOVE_WINDOW_DAYS: f64 = 90.0;
pub const MOVED: &str = "moved";
pub const JOINED: &str = "joined";
pub const LEFT: &str = "left";
/// `firm.client_facing_source` when counted from person_role.
pub const COUNTED_FROM_ROLES: &str = "counted_from_roles";
/// `snapshot.source` for a snapshot a build takes of person_role.
pub const SNAPSHOT_FROM_ROLES: &str = "person_role";
/// `snapshot.source` for an FCA Register snapshot (collect --snapshot).
pub const SNAPSHOT_FROM_REGISTER: &str = "fca_snapshot";

/// One role as stored in a snapshot.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SnapshotRole {
    pub irn: String,
    pub frn: String,
    pub role: Option<String>,
    pub is_client_facing: bool,
    pub status: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SnapshotOutcome {
    /// A new snapshot was appended (its id and date).
    Appended(i64, String),
    /// None appended, and why: no role data, or the last collection run
    /// didn't finish cleanly (so a failed collection never reads as
    /// advisers leaving).
    Skipped(String),
}

pub const SKIP_NO_ROLES: &str = "no role data";

/// Whether the latest collection run (in data/raw.sqlite) finished without
/// errors; if not, why not.
pub fn last_collection(raw: &Path) -> std::result::Result<(), String> {
    let none = || Err("no collection run recorded".to_string());
    if !raw.exists() {
        return none();
    }
    let conn = Connection::open_with_flags(raw, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("can't read {}: {e}", raw.display()))?;
    let run: rusqlite::Result<(i64, Option<String>, Option<i64>)> = conn.query_row(
        "SELECT run_id, finished_at, errors FROM collection_run ORDER BY run_id DESC LIMIT 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    );
    match run {
        Err(rusqlite::Error::QueryReturnedNoRows) => none(),
        // No collection_run table yet: never collected.
        Err(rusqlite::Error::SqliteFailure(..)) => none(),
        Err(e) => Err(format!("can't read collection runs: {e}")),
        Ok((id, None, _)) => Err(format!("last collection run (#{id}) did not finish")),
        Ok((id, Some(_), Some(n))) if n > 0 => {
            Err(format!("last collection run (#{id}) had {n} errors"))
        }
        Ok(_) => Ok(()),
    }
}

#[derive(Debug, Default)]
pub struct PeopleSummary {
    pub people: i64,
    pub current_roles: i64,
    pub current_client_facing_roles: i64,
    /// Firms with client_facing_count set (from roles), and its total.
    pub firms_counted: i64,
    pub client_facing_total: i64,
    pub snapshots: i64,
    pub outcome: Option<SnapshotOutcome>,
    /// Latest comparison: (previous snapshot date, latest snapshot date).
    pub period: Option<(String, String)>,
    /// Movements found in that period, by type.
    pub period_movements: Vec<(String, i64)>,
    pub movements_total: i64,
}

impl fmt::Display for PeopleSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "People: {} ({} current roles, {} client-facing)",
            self.people, self.current_roles, self.current_client_facing_roles
        )?;
        writeln!(
            f,
            "Client-facing counts (from roles, never headcount): {} firms, {} advisers",
            self.firms_counted, self.client_facing_total
        )?;
        let taken = match &self.outcome {
            Some(SnapshotOutcome::Appended(id, date)) => format!("appended #{id} ({date})"),
            Some(SnapshotOutcome::Skipped(why)) => format!("skipped ({why})"),
            None => "not taken".into(),
        };
        write!(
            f,
            "Role snapshots: {} in all; this build: {taken}",
            self.snapshots
        )?;
        match &self.period {
            Some((from, to)) => {
                write!(f, "\nMovements {from} to {to}:")?;
                for (ty, n) in &self.period_movements {
                    write!(f, "\n  {n:>7}  {ty}")?;
                }
            }
            None => write!(f, "\nMovements: none (needs two snapshots)")?,
        }
        write!(f, "\nMovements recorded in all: {}", self.movements_total)
    }
}

/// SQL condition: role `a` is current on date `?{p}`.
fn current(a: &str, p: usize) -> String {
    format!("({a}.effective_to IS NULL OR {a}.effective_to > ?{p})")
}

/// Today's date (UTC) as YYYY-MM-DD.
pub fn today(conn: &Connection) -> rusqlite::Result<String> {
    conn.query_row("SELECT date('now')", [], |r| r.get(0))
}

/// Copy snapshots and movements from the previous database at `previous`
/// (if it exists and has them), so each build adds to the history.
pub fn carry_over(conn: &Connection, previous: &Path) -> rusqlite::Result<()> {
    if !previous.exists() {
        return Ok(());
    }
    conn.execute(
        "ATTACH DATABASE ?1 AS prev",
        [previous.to_string_lossy().as_ref()],
    )?;
    let result = (|| {
        let has = |t: &str| -> rusqlite::Result<bool> {
            conn.query_row(
                "SELECT COUNT(*) FROM prev.sqlite_master WHERE type = 'table' AND name = ?1",
                [t],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n > 0)
        };
        if has("snapshot")? && has("role_snapshot")? {
            conn.execute_batch(
                "INSERT INTO snapshot (snapshot_id, snapshot_date, source)
                     SELECT snapshot_id, snapshot_date, source FROM prev.snapshot;
                 INSERT INTO role_snapshot (snapshot_id, snapshot_date, irn, frn, role,
                                            is_client_facing, status)
                     SELECT snapshot_id, snapshot_date, irn, frn, role, is_client_facing, status
                     FROM prev.role_snapshot;",
            )?;
        }
        if has("movement")? {
            conn.execute_batch(
                "INSERT OR IGNORE INTO movement (movement_id, detected_at, irn, name, type,
                                                 from_frn, to_frn, effective_date)
                     SELECT movement_id, detected_at, irn, name, type, from_frn, to_frn,
                            effective_date
                     FROM prev.movement;",
            )?;
        }
        Ok(())
    })();
    conn.execute("DETACH DATABASE prev", [])?;
    result
}

/// Append a snapshot holding `roles`, dated `date`; returns its id.
pub fn insert_snapshot(
    conn: &Connection,
    date: &str,
    source: &str,
    roles: &[SnapshotRole],
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO snapshot (snapshot_date, source) VALUES (?1, ?2)",
        params![date, source],
    )?;
    let id = conn.last_insert_rowid();
    let mut ins = conn.prepare(
        "INSERT INTO role_snapshot (snapshot_id, snapshot_date, irn, frn, role,
                                    is_client_facing, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for r in roles {
        ins.execute(params![
            id,
            date,
            r.irn,
            r.frn,
            r.role,
            r.is_client_facing,
            r.status
        ])?;
    }
    Ok(id)
}

/// Snapshot the roles current on `date`. Appends only if there are current
/// roles and `collection` (the last collection run) finished without errors.
pub fn take_snapshot(
    conn: &Connection,
    date: &str,
    source: &str,
    collection: std::result::Result<(), String>,
) -> rusqlite::Result<SnapshotOutcome> {
    let mut stmt = conn.prepare(&format!(
        "SELECT DISTINCT irn, frn, role, is_client_facing, status FROM person_role r
         WHERE {}",
        current("r", 1)
    ))?;
    let mut roles: Vec<SnapshotRole> = stmt
        .query_map([date], |r| {
            Ok(SnapshotRole {
                irn: r.get(0)?,
                frn: r.get(1)?,
                role: r.get(2)?,
                is_client_facing: r.get(3)?,
                status: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    roles.sort();
    if roles.is_empty() {
        return Ok(SnapshotOutcome::Skipped(SKIP_NO_ROLES.into()));
    }
    if let Err(why) = collection {
        return Ok(SnapshotOutcome::Skipped(why));
    }
    let id = insert_snapshot(conn, date, source, &roles)?;
    Ok(SnapshotOutcome::Appended(id, date.to_string()))
}

type Snap = (i64, String);

/// The latest snapshot and the one before it (by date, then id).
fn latest_two(conn: &Connection) -> rusqlite::Result<(Option<Snap>, Option<Snap>)> {
    let mut stmt = conn.prepare(
        "SELECT snapshot_id, snapshot_date FROM snapshot
         ORDER BY snapshot_date DESC, snapshot_id DESC LIMIT 2",
    )?;
    let mut rows: Vec<Snap> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let previous = (rows.len() == 2).then(|| rows.remove(1));
    Ok((rows.pop(), previous))
}

/// Client-facing firms per person (IRN) in a snapshot.
fn advisers_at(conn: &Connection, id: i64) -> rusqlite::Result<BTreeMap<String, BTreeSet<String>>> {
    let mut map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT irn, frn FROM role_snapshot WHERE snapshot_id = ?1 AND is_client_facing = 1",
    )?;
    for row in stmt.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))? {
        let (irn, frn) = row?;
        map.entry(irn).or_default().insert(frn);
    }
    Ok(map)
}

/// Days from `a` to `b` (both YYYY-MM-DD), if both parse.
fn days_between(conn: &Connection, a: &str, b: &str) -> rusqlite::Result<Option<f64>> {
    conn.query_row("SELECT julianday(?2) - julianday(?1)", [a, b], |r| r.get(0))
}

/// One adviser movement, before it is stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Movement {
    pub irn: String,
    pub kind: &'static str,
    pub from_frn: Option<String>,
    pub to_frn: Option<String>,
    pub effective_date: String,
}

/// Compare the latest snapshot with the previous one and record each
/// adviser who left firms, joined firms, or moved (left one and joined
/// another within [`MOVE_WINDOW_DAYS`]). Role dates (person_role) give the
/// leaving and joining dates where known; otherwise the gap between the two
/// snapshots stands in, and the date is the latest snapshot's. Also rebuilds
/// `firm_movement` for that period. Returns the period, if there are two
/// snapshots.
pub fn detect_movements(conn: &Connection) -> rusqlite::Result<Option<(String, String)>> {
    conn.execute("DELETE FROM firm_movement", [])?;
    let (Some((latest, latest_date)), Some((previous, previous_date))) = latest_two(conn)? else {
        return Ok(None);
    };
    let before = advisers_at(conn, previous)?;
    let after = advisers_at(conn, latest)?;
    let snapshot_gap = days_between(conn, &previous_date, &latest_date)?.unwrap_or(f64::MAX);

    // Role dates: when each person left / joined each firm.
    let date_of = |col: &str, irn: &str, frn: &str| -> rusqlite::Result<Option<String>> {
        conn.query_row(
            &format!(
                "SELECT MAX({col}) FROM person_role
                 WHERE irn = ?1 AND frn = ?2 AND is_client_facing = 1"
            ),
            [irn, frn],
            |r| r.get(0),
        )
    };

    let empty = BTreeSet::new();
    let irns: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let mut found: Vec<Movement> = Vec::new();
    for irn in irns {
        let was = before.get(irn).unwrap_or(&empty);
        let is = after.get(irn).unwrap_or(&empty);
        let left: Vec<&String> = was.difference(is).collect();
        let joined: Vec<&String> = is.difference(was).collect();
        let pairs = left.len().min(joined.len());
        for (i, from) in left.iter().enumerate() {
            let left_on = date_of("effective_to", irn, from)?;
            if i < pairs {
                let to = joined[i];
                let joined_on = date_of("effective_from", irn, to)?;
                let gap = match (&left_on, &joined_on) {
                    (Some(l), Some(j)) => days_between(conn, l, j)?.unwrap_or(snapshot_gap),
                    _ => snapshot_gap,
                };
                if gap <= MOVE_WINDOW_DAYS {
                    found.push(Movement {
                        irn: irn.clone(),
                        kind: MOVED,
                        from_frn: Some((*from).clone()),
                        to_frn: Some(to.clone()),
                        effective_date: joined_on.or(left_on).unwrap_or(latest_date.clone()),
                    });
                    continue;
                }
                found.push(Movement {
                    irn: irn.clone(),
                    kind: JOINED,
                    from_frn: None,
                    to_frn: Some(to.clone()),
                    effective_date: joined_on.unwrap_or(latest_date.clone()),
                });
            }
            found.push(Movement {
                irn: irn.clone(),
                kind: LEFT,
                from_frn: Some((*from).clone()),
                to_frn: None,
                effective_date: left_on.unwrap_or(latest_date.clone()),
            });
        }
        for to in joined.iter().skip(pairs) {
            found.push(Movement {
                irn: irn.clone(),
                kind: JOINED,
                from_frn: None,
                to_frn: Some((*to).clone()),
                effective_date: date_of("effective_from", irn, to)?.unwrap_or(latest_date.clone()),
            });
        }
    }

    let names: HashMap<String, Option<String>> = conn
        .prepare("SELECT irn, name FROM person")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut ins = conn.prepare(
        "INSERT OR IGNORE INTO movement (detected_at, irn, name, type, from_frn, to_frn,
                                         effective_date)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for m in &found {
        ins.execute(params![
            latest_date,
            m.irn,
            names.get(&m.irn).cloned().flatten(),
            m.kind,
            m.from_frn,
            m.to_frn,
            m.effective_date
        ])?;
    }

    conn.execute(
        "INSERT INTO firm_movement (frn, period_start, period_end, joined, left_firm,
                                    moved_in, moved_out)
         SELECT frn, ?1, ?2, SUM(dir = 'in'), SUM(dir = 'out'),
                SUM(dir = 'in' AND type = 'moved'), SUM(dir = 'out' AND type = 'moved')
         FROM (SELECT to_frn AS frn, 'in' AS dir, type FROM movement
               WHERE detected_at = ?2 AND to_frn IS NOT NULL
               UNION ALL
               SELECT from_frn, 'out', type FROM movement
               WHERE detected_at = ?2 AND from_frn IS NOT NULL)
         GROUP BY frn",
        params![previous_date, latest_date],
    )?;
    Ok(Some((previous_date, latest_date)))
}

/// Set `client_facing_count` (distinct people in current client-facing
/// roles on `date`) for every firm with any role data. Firms without role
/// data keep NULL: the seed's headcount is never used instead.
pub fn count_client_facing(conn: &Connection, date: &str) -> rusqlite::Result<usize> {
    conn.execute(
        &format!(
            "UPDATE firm SET
                 client_facing_count = (SELECT COUNT(DISTINCT r.irn) FROM person_role r
                                        WHERE r.frn = firm.frn AND r.is_client_facing = 1
                                          AND {}),
                 client_facing_source = '{COUNTED_FROM_ROLES}'
             WHERE EXISTS (SELECT 1 FROM person_role r WHERE r.frn = firm.frn)",
            current("r", 1)
        ),
        [date],
    )
}

/// Snapshot (if allowed: see [`take_snapshot`]), count and detect for a
/// build dated `date`.
pub fn process(
    conn: &Connection,
    date: &str,
    source: &str,
    collection: std::result::Result<(), String>,
) -> rusqlite::Result<PeopleSummary> {
    let outcome = take_snapshot(conn, date, source, collection)?;
    count_client_facing(conn, date)?;
    let period = detect_movements(conn)?;
    let mut s = summary(conn, date, period)?;
    s.outcome = Some(outcome);
    Ok(s)
}

/// For a store with FCA Register snapshots: each snapshot's roles as a
/// role snapshot on its own date (instead of carrying earlier builds'
/// snapshots over and taking today's), then count and detect.
pub fn process_register_snapshots(
    conn: &Connection,
    date: &str,
    snapshots: &[(String, Vec<SnapshotRole>)],
) -> rusqlite::Result<PeopleSummary> {
    let mut outcome = SnapshotOutcome::Skipped(SKIP_NO_ROLES.into());
    for (day, roles) in snapshots {
        if !roles.is_empty() {
            let id = insert_snapshot(conn, day, SNAPSHOT_FROM_REGISTER, roles)?;
            outcome = SnapshotOutcome::Appended(id, day.clone());
        }
    }
    count_client_facing(conn, date)?;
    let period = detect_movements(conn)?;
    let mut s = summary(conn, date, period)?;
    s.outcome = Some(outcome);
    Ok(s)
}

pub fn summary(
    conn: &Connection,
    date: &str,
    period: Option<(String, String)>,
) -> rusqlite::Result<PeopleSummary> {
    let count = |sql: &str| -> rusqlite::Result<i64> { conn.query_row(sql, [], |r| r.get(0)) };
    let count_on =
        |sql: &str| -> rusqlite::Result<i64> { conn.query_row(sql, [date], |r| r.get(0)) };
    let period_movements = match &period {
        Some((_, to)) => conn
            .prepare(
                "SELECT type, COUNT(*) FROM movement WHERE detected_at = ?1
                 GROUP BY 1 ORDER BY CASE type WHEN 'moved' THEN 0 WHEN 'joined' THEN 1 ELSE 2 END",
            )?
            .query_map([to], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?,
        None => Vec::new(),
    };
    Ok(PeopleSummary {
        people: count("SELECT COUNT(*) FROM person")?,
        current_roles: count_on(&format!(
            "SELECT COUNT(*) FROM person_role r WHERE {}",
            current("r", 1)
        ))?,
        current_client_facing_roles: count_on(&format!(
            "SELECT COUNT(*) FROM person_role r WHERE r.is_client_facing = 1 AND {}",
            current("r", 1)
        ))?,
        firms_counted: count(&format!(
            "SELECT COUNT(*) FROM firm WHERE client_facing_source = '{COUNTED_FROM_ROLES}'"
        ))?,
        client_facing_total: count("SELECT COALESCE(SUM(client_facing_count), 0) FROM firm")?,
        snapshots: count("SELECT COUNT(*) FROM snapshot")?,
        outcome: None,
        period,
        period_movements,
        movements_total: count("SELECT COUNT(*) FROM movement")?,
    })
}
