//! Raw FCA replies in data/raw.sqlite.
//!
//! Every final reply is saved as returned. 200 and 404 are real answers
//! (404 = no such firm), so those URLs are never fetched again. Anything else
//! that was saved (e.g. 401) is fetched again on the next run. 429 and 5xx
//! are never saved, so they're retried next run too.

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

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%SZ', 'now')";

pub struct RawStore {
    conn: Connection,
}

impl RawStore {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    /// The saved reply for `url` if it is final (200 or 404).
    pub fn final_reply(&self, url: &str) -> rusqlite::Result<Option<(u16, String)>> {
        self.conn
            .query_row(
                "SELECT status_code, COALESCE(body, '') FROM raw_response
                 WHERE url = ?1 AND status_code IN (200, 404)",
                [url],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
    }

    /// A saved URL that isn't under `base`: the store holds replies from
    /// another source (the real register vs the mock), which mustn't mix.
    pub fn foreign_url(&self, base: &str) -> rusqlite::Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT url FROM raw_response WHERE substr(url, 1, length(?1)) <> ?1 LIMIT 1",
                [base],
                |r| r.get(0),
            )
            .optional()
    }

    pub fn save(&self, url: &str, status: u16, body: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            &format!(
                "INSERT OR REPLACE INTO raw_response (url, fetched_at, status_code, body)
                 VALUES (?1, {NOW}, ?2, ?3)"
            ),
            params![url, status, body],
        )?;
        Ok(())
    }

    pub fn start_run(&self) -> rusqlite::Result<i64> {
        self.conn.execute(
            &format!("INSERT INTO collection_run (started_at) VALUES ({NOW})"),
            [],
        )?;
        Ok(self.conn.last_insert_rowid())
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
