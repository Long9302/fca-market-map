//! `collect` command: crawl the FCA Register for a list of FRNs into
//! data/raw.sqlite.
//!
//! Per FRN: Firm/{FRN}, Firm/{FRN}/Address, Firm/{FRN}/Permissions, every
//! page of Firm/{FRN}/Individuals, and for networks every page of
//! Firm/{FRN}/AR. URLs already saved with 200 or 404 are skipped, so a rerun
//! (after Ctrl+C or a failure) continues where the last one stopped.

pub mod store;

use std::collections::HashSet;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use reqwest::Url;
use serde_json::Value;

use crate::fca::{self, FcaClient};
use store::RawStore;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// How often an in-flight request checks for Ctrl+C.
const STOP_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Safety stop for paging, in case an endpoint never returns an empty page.
pub const MAX_PAGES: u32 = 500;

/// Read FRNs from a file: one per line; blank lines and `#` comments are
/// ignored, duplicates dropped (first kept). Non-numeric lines are skipped
/// with a warning.
pub fn read_frns(path: &Path) -> Result<Vec<String>> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("reading FRN list {}: {e}", path.display()))?;
    let mut seen = HashSet::new();
    let mut frns = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let frn = line.split('#').next().unwrap_or("").trim();
        if frn.is_empty() {
            continue;
        }
        if !frn.chars().all(|c| c.is_ascii_digit()) {
            tracing::warn!("{}:{}: not an FRN, skipped", path.display(), i + 1);
            continue;
        }
        if seen.insert(frn.to_string()) {
            frns.push(frn.to_string());
        }
    }
    Ok(frns)
}

/// FRNs flagged `is_network = 1` in the built database. Empty (with a warning)
/// if the database doesn't exist yet.
pub fn network_frns(db: &Path) -> Result<HashSet<String>> {
    if !db.exists() {
        tracing::warn!(
            "{} not found: no firms treated as networks (no AR lists)",
            db.display()
        );
        return Ok(HashSet::new());
    }
    let conn =
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = conn.prepare("SELECT CAST(frn AS TEXT) FROM firm WHERE is_network = 1")?;
    let frns = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(frns)
}

/// The fixed (unpaged) endpoints for a firm.
pub fn firm_paths(frn: &str) -> [String; 3] {
    [
        format!("Firm/{frn}"),
        format!("Firm/{frn}/Address"),
        format!("Firm/{frn}/Permissions"),
    ]
}

/// The paged endpoints for a firm (AR only for networks).
pub fn paged_paths(frn: &str, is_network: bool) -> Vec<String> {
    let mut paths = vec![format!("Firm/{frn}/Individuals")];
    if is_network {
        paths.push(format!("Firm/{frn}/AR"));
    }
    paths
}

pub fn page_path(base: &str, page: u32) -> String {
    format!("{base}?pgnp={page}")
}

/// Whether a paged reply means "no more pages".
///
/// TODO: check against the FCA Register API docs once the developer portal is
/// back. We assume replies look like `{"Data": [...], "ResultInfo": {...}}`
/// and that a page past the end has no `Data` (missing, null or empty). The
/// docs may give a total/page count in `ResultInfo` that lets us stop without
/// fetching the empty page. All paging decisions live here and in
/// [`fetch_paged`].
pub fn page_is_last(status: u16, body: &str) -> bool {
    if status != 200 {
        return true;
    }
    match serde_json::from_str::<Value>(body) {
        Ok(v) => match v.get("Data") {
            None | Some(Value::Null) => true,
            Some(Value::Array(items)) => items.is_empty(),
            Some(Value::Object(o)) => o.is_empty(),
            Some(_) => false,
        },
        Err(_) => true,
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct CrawlStats {
    pub firms: usize,
    /// HTTP requests sent, retries included.
    pub requests: usize,
    /// Replies saved this run.
    pub saved: usize,
    /// URLs skipped because a final reply was already saved.
    pub skipped: usize,
    /// URLs that failed after retries (not saved; retried next run).
    pub errors: usize,
    /// Stopped early by Ctrl+C.
    pub interrupted: bool,
    pub run_id: i64,
}

impl fmt::Display for CrawlStats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Run {}: {} firms, {} requests, {} replies saved, {} already saved (skipped), {} errors{}",
            self.run_id,
            self.firms,
            self.requests,
            self.saved,
            self.skipped,
            self.errors,
            if self.interrupted {
                " (stopped by Ctrl+C; rerun to continue)"
            } else {
                ""
            }
        )
    }
}

enum Fetched {
    Reply { status: u16, body: String },
    Failed,
    Stopped,
}

struct Crawler<'a> {
    client: &'a FcaClient,
    store: &'a RawStore,
    stop: &'a AtomicBool,
    stats: CrawlStats,
}

impl Crawler<'_> {
    /// The saved final reply for `path`, or fetch and save it.
    async fn fetch(&mut self, path: &str) -> Result<Fetched> {
        let url = self.client.url(path)?.to_string();
        if let Some((status, body)) = self.store.final_reply(&url)? {
            self.stats.skipped += 1;
            return Ok(Fetched::Reply { status, body });
        }
        if self.stop.load(Ordering::Relaxed) {
            return Ok(Fetched::Stopped);
        }
        // Race the request (and its retry waits) against Ctrl+C, so a stop
        // never waits out a long backoff. A dropped request saves nothing.
        let stopped = async {
            while !self.stop.load(Ordering::Relaxed) {
                tokio::time::sleep(STOP_POLL).await;
            }
        };
        let reply = tokio::select! {
            reply = self.client.get(path) => reply,
            () = stopped => return Ok(Fetched::Stopped),
        };
        match reply {
            Ok(reply) => {
                self.store.save(&reply.url, reply.status, &reply.body)?;
                self.stats.saved += 1;
                if reply.status != 200 && reply.status != 404 {
                    tracing::warn!(
                        "HTTP {} for {path}; saved, will retry next run",
                        reply.status
                    );
                }
                Ok(Fetched::Reply {
                    status: reply.status,
                    body: reply.body,
                })
            }
            Err(e) => {
                tracing::warn!("{path}: {e}");
                self.stats.errors += 1;
                Ok(Fetched::Failed)
            }
        }
    }

    /// Fetch `base?pgnp=1`, `2`, ... until a page is empty or not a 200
    /// (see [`page_is_last`]), or a request fails.
    async fn fetch_paged(&mut self, base: &str) -> Result<bool> {
        for page in 1..=MAX_PAGES {
            match self.fetch(&page_path(base, page)).await? {
                Fetched::Reply { status, body } => {
                    if page_is_last(status, &body) {
                        return Ok(true);
                    }
                }
                Fetched::Failed => return Ok(true),
                Fetched::Stopped => return Ok(false),
            }
        }
        tracing::warn!("{base}: stopped after {MAX_PAGES} pages");
        Ok(true)
    }

    /// All endpoints for one firm. Returns false if stopped.
    async fn firm(&mut self, frn: &str, is_network: bool) -> Result<bool> {
        for path in firm_paths(frn) {
            if let Fetched::Stopped = self.fetch(&path).await? {
                return Ok(false);
            }
        }
        for base in paged_paths(frn, is_network) {
            if !self.fetch_paged(&base).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Crawl `frns` (fetching AR pages for those in `networks`), saving replies
/// to `store`. Checks `stop` before each request: setting it (Ctrl+C) ends the
/// run cleanly after the current request.
pub async fn crawl(
    client: &FcaClient,
    store: &RawStore,
    frns: &[String],
    networks: &HashSet<String>,
    stop: &AtomicBool,
) -> Result<CrawlStats> {
    let run_id = store.start_run()?;
    let start_requests = client.requests_made();
    let mut crawler = Crawler {
        client,
        store,
        stop,
        stats: CrawlStats {
            run_id,
            ..Default::default()
        },
    };
    let result = async {
        for (i, frn) in frns.iter().enumerate() {
            if i % 25 == 0 {
                tracing::info!("firm {}/{} (FRN {frn})", i + 1, frns.len());
            }
            if !crawler.firm(frn, networks.contains(frn)).await? {
                crawler.stats.interrupted = true;
                break;
            }
            crawler.stats.firms += 1;
        }
        Ok::<_, Box<dyn std::error::Error>>(())
    }
    .await;
    crawler.stats.requests = client.requests_made() - start_requests;
    store.finish_run(run_id, crawler.stats.requests, crawler.stats.errors)?;
    result?;
    Ok(crawler.stats)
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Plan {
    pub firms: usize,
    /// Requests needed, not counting URLs already saved. Paged endpoints count
    /// one request for the first unsaved page; more pages may follow.
    pub requests: usize,
    pub per_second: u32,
}

impl Plan {
    pub fn seconds(&self) -> f64 {
        self.requests as f64 / f64::from(self.per_second.max(1))
    }
}

impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let secs = self.seconds();
        write!(
            f,
            "Plan: {} firms, at least {} requests (already-saved URLs excluded), \
             about {} at {} per second. Paged endpoints count one request for the \
             first unsaved page; each extra page adds one.",
            self.firms,
            self.requests,
            human_duration(secs),
            self.per_second
        )
    }
}

fn human_duration(secs: f64) -> String {
    let s = secs.round() as u64;
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m {:02}s", s / 60, s % 60),
        _ => format!("{}h {:02}m", s / 3600, (s % 3600) / 60),
    }
}

/// Count the requests a crawl would make, without making any.
pub fn plan(
    base: &Url,
    store: &RawStore,
    frns: &[String],
    networks: &HashSet<String>,
    per_second: u32,
) -> Result<Plan> {
    let mut plan = Plan {
        firms: frns.len(),
        per_second,
        ..Default::default()
    };
    let saved = |path: &str| -> Result<Option<(u16, String)>> {
        Ok(store.final_reply(fca::join(base, path)?.as_str())?)
    };
    for frn in frns {
        for path in firm_paths(frn) {
            if saved(&path)?.is_none() {
                plan.requests += 1;
            }
        }
        for paged in paged_paths(frn, networks.contains(frn)) {
            for page in 1..=MAX_PAGES {
                match saved(&page_path(&paged, page))? {
                    Some((status, body)) if !page_is_last(status, &body) => continue,
                    Some(_) => break,
                    None => {
                        plan.requests += 1;
                        break;
                    }
                }
            }
        }
    }
    Ok(plan)
}

#[cfg(test)]
mod tests;
