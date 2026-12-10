//! Raw FCA replies in data/raw.sqlite.
//!
//! Every final reply is saved as returned. 200 and 404 are real answers
//! (404 = no such firm), so those URLs are never fetched again. Anything else
//! that was saved (e.g. 401) is fetched again on the next run. 429 and 5xx
//! are never saved, so they're retried next run too.
//!
//! Snapshots (`collect --snapshot <date>`): each snapshot's replies are kept
//! apart in `snapshot_response`, so a new snapshot fetches everything again
//! rather than skipping what an earlier one saved, and builds can compare
//! the latest two. The snapshot tables are only created when a snapshot is
//! collected, so a store collected without one is never changed.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS raw_response (
    url         TEXT PRIMARY KEY,
    fetched_at  TEXT NOT NULL,
    status_code INTEGER NOT NULL,
    body        TEXT
);
CREATE TABLE IF NOT EXISTS collection_run (
    run_id        INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at    TEXT NOT NULL,
    finished_at   TEXT,
    requests_made INTEGER,
    errors        INTEGER
);
";

/// Created by the first `collect --snapshot`.
const SNAPSHOT_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS snapshot_response (
    snapshot    TEXT NOT NULL,
    url         TEXT NOT NULL,
    fetched_at  TEXT NOT NULL,
    status_code INTEGER NOT NULL,
    body        TEXT,
    PRIMARY KEY (snapshot, url)
);
CREATE TABLE IF NOT EXISTS snapshot_run (
    run_id   INTEGER PRIMARY KEY REFERENCES collection_run(run_id),
    snapshot TEXT NOT NULL
);
";

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%SZ', 'now')";

pub struct RawStore {
    conn: Connection,
    /// Replies go to this snapshot (YYYY-MM-DD) rather than raw_response.
    snapshot: Option<String>,
}

/// A valid snapshot name: an ISO date.
pub fn is_snapshot_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// The snapshots saved in `path` (oldest first); none if it has no
/// snapshot table. Read-only.
pub fn snapshots(path: &Path) -> rusqlite::Result<Vec<String>> {
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let has: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'snapshot_response')",
        [],
        |r| r.get(0),
    )?;
    if !has {
        return Ok(Vec::new());
    }
    conn.prepare("SELECT DISTINCT snapshot FROM snapshot_response ORDER BY 1")?
        .query_map([], |r| r.get(0))?
        .collect()
}

impl RawStore {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self {
            conn,
            snapshot: None,
        })
    }

    /// Open for collecting snapshot `date` (YYYY-MM-DD).
    pub fn open_snapshot(path: &Path, date: &str) -> rusqlite::Result<Self> {
        if !is_snapshot_date(date) {
            return Err(rusqlite::Error::InvalidParameterName(format!(
                "snapshot must be a date (YYYY-MM-DD), got {date:?}"
            )));
        }
        let mut store = Self::open(path)?;
        store.conn.execute_batch(SNAPSHOT_SCHEMA)?;
        store.snapshot = Some(date.to_string());
        Ok(store)
    }

    /// The saved reply for `url` if it is final (200 or 404), in this
    /// store's snapshot (or raw_response without one).
    pub fn final_reply(&self, url: &str) -> rusqlite::Result<Option<(u16, String)>> {
        match &self.snapshot {
            Some(snap) => self
                .conn
                .query_row(
                    "SELECT status_code, COALESCE(body, '') FROM snapshot_response
                     WHERE snapshot = ?1 AND url = ?2 AND status_code IN (200, 404)",
                    [snap, url],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional(),
            None => self
                .conn
                .query_row(
                    "SELECT status_code, COALESCE(body, '') FROM raw_response
                     WHERE url = ?1 AND status_code IN (200, 404)",
                    [url],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional(),
        }
    }

    /// The bodies of `network`'s AR list pages in the snapshot before this
    /// store's (empty without one).
    pub fn previous_ar_pages(&self, network: &str) -> rusqlite::Result<Vec<String>> {
        let Some(snap) = &self.snapshot else {
            return Ok(Vec::new());
        };
        self.conn
            .prepare(
                "SELECT COALESCE(body, '') FROM snapshot_response
                 WHERE snapshot = (SELECT MAX(snapshot) FROM snapshot_response WHERE snapshot < ?1)
                   AND status_code = 200
                   AND (url LIKE '%/Firm/' || ?2 || '/AR' OR url LIKE '%/Firm/' || ?2 || '/AR?%')",
            )?
            .query_map(params![snap, network], |r| r.get(0))?
            .collect()
    }

    /// A saved URL that isn't under `base`: the store holds replies from
    /// another source (the real register vs the mock), which mustn't mix.
    pub fn foreign_url(&self, base: &str) -> rusqlite::Result<Option<String>> {
        let table = if self.snapshot.is_some() {
            "(SELECT url FROM raw_response UNION ALL SELECT url FROM snapshot_response)"
        } else {
            "raw_response"
        };
        self.conn
            .query_row(
                &format!("SELECT url FROM {table} WHERE substr(url, 1, length(?1)) <> ?1 LIMIT 1"),
                [base],
                |r| r.get(0),
            )
            .optional()
    }

    pub fn save(&self, url: &str, status: u16, body: &str) -> rusqlite::Result<()> {
        match &self.snapshot {
            Some(snap) => self.conn.execute(
                &format!(
                    "INSERT OR REPLACE INTO snapshot_response
                         (snapshot, url, fetched_at, status_code, body)
                     VALUES (?1, ?2, {NOW}, ?3, ?4)"
                ),
                params![snap, url, status, body],
            )?,
            None => self.conn.execute(
                &format!(
                    "INSERT OR REPLACE INTO raw_response (url, fetched_at, status_code, body)
                     VALUES (?1, {NOW}, ?2, ?3)"
                ),
                params![url, status, body],
            )?,
        };
        Ok(())
    }

    pub fn start_run(&self) -> rusqlite::Result<i64> {
        self.conn.execute(
            &format!("INSERT INTO collection_run (started_at) VALUES ({NOW})"),
            [],
        )?;
        let id = self.conn.last_insert_rowid();
        if let Some(snap) = &self.snapshot {
            self.conn.execute(
                "INSERT INTO snapshot_run (run_id, snapshot) VALUES (?1, ?2)",
                params![id, snap],
            )?;
        }
        Ok(id)
    }

    pub fn finish_run(&self, run_id: i64, requests: usize, errors: usize) -> rusqlite::Result<()> {
        self.conn.execute(
            &format!(
                "UPDATE collection_run SET finished_at = {NOW}, requests_made = ?2, errors = ?3
                 WHERE run_id = ?1"
            ),
            params![run_id, requests as i64, errors as i64],
        )?;
        Ok(())
    }

    #[cfg(test)]
    pub fn conn(&self) -> &Connection {
        &self.conn
    }
}
