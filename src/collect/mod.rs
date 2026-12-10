//! `collect` command: crawl the FCA Register (or the local mock) into a raw
//! reply store (data/raw.sqlite; data/raw-mock.sqlite for the mock).
//!
//! Order: every page of each network's Firm/{FRN}/AR (current and previous
//! ARs), then per firm Firm/{FRN}, /Address, /Permissions, /Names, every
//! page of /Individuals, then Individuals/{IRN} for each person listed.
//! With --extras also /Regulators, /Requirements, /Passports, /Waivers,
//! /Exclusions and /DisciplinaryHistory. Pages are followed through
//! `ResultInfo.Next` (see [`fca::reply::next_page`]), so the last page is
//! the last request. An unknown FRN (Data null) gets no further requests.
//! URLs already saved with 200 or 404 are skipped, so a rerun (after Ctrl+C
//! or a failure) continues where the last one stopped.

pub mod store;

use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use reqwest::Url;

use crate::fca::reply;
use crate::fca::{self, FcaClient};
use store::RawStore;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// How often an in-flight request checks for Ctrl+C.
const STOP_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Safety stop for paging, in case `Next` never runs out.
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

/// Every firm in the built database, in FRN order (the default crawl list).
pub fn db_frns(db: &Path) -> Result<Vec<String>> {
    if !db.exists() {
        return Err(format!("{} not found: build it first or pass --frns", db.display()).into());
    }
    let conn =
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = conn.prepare("SELECT CAST(frn AS TEXT) FROM firm ORDER BY frn")?;
    let frns = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<_>>()?;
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

/// Per firm, before the people: details, addresses, permissions, names.
pub fn firm_paths(frn: &str) -> [String; 4] {
    [
        format!("Firm/{frn}"),
        format!("Firm/{frn}/Address"),
        format!("Firm/{frn}/Permissions"),
        format!("Firm/{frn}/Names"),
    ]
}

/// The nice-to-have endpoints (`--extras`), as the spec writes them.
pub fn extra_paths(frn: &str) -> [String; 6] {
    [
        format!("Firm/{frn}/Regulators/"),
        format!("Firm/{frn}/Requirements"),
        format!("Firm/{frn}/Passports/"),
        format!("Firm/{frn}/Waivers"),
        format!("Firm/{frn}/Exclusions"),
        format!("Firm/{frn}/DisciplinaryHistory"),
    ]
}

pub fn individuals_path(frn: &str) -> String {
    format!("Firm/{frn}/Individuals")
}

pub fn ar_path(frn: &str) -> String {
    format!("Firm/{frn}/AR")
}

pub fn person_path(irn: &str) -> String {
    format!("Individuals/{irn}")
}

pub fn page_path(base: &str, page: u32) -> String {
    format!("{base}?pgnp={page}")
}

/// What to crawl besides the essentials.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct CrawlOptions {
    /// Also the six nice-to-have endpoints per firm.
    pub extras: bool,
    /// Only the first N firms (networks' AR lists are still all fetched).
    pub limit: Option<usize>,
    /// With a snapshot: also crawl, as firms, current appointed
    /// representatives on the networks' AR lists that aren't in the FRN list
    /// and weren't current on the previous snapshot's lists (newly appointed
    /// or newly authorised firms), after the listed firms.
    pub new_ars: bool,
}

impl CrawlOptions {
    fn firms<'a>(&self, frns: &'a [String]) -> &'a [String] {
        &frns[..self.limit.unwrap_or(frns.len()).min(frns.len())]
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct CrawlStats {
    pub firms: usize,
    /// Networks whose AR lists were read.
    pub networks: usize,
    /// FRNs the register doesn't know (Data null): nothing more fetched.
    pub unknown_firms: usize,
    /// Distinct people listed by the firms crawled.
    pub people: usize,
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
    /// Current ARs not in the FRN list, crawled as firms (--new-ars).
    pub new_ars: usize,
}

impl fmt::Display for CrawlStats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Run {}: {} networks' AR lists, {} firms ({} unknown to the register), {} people; \
             {} requests, {} replies saved, {} already saved (skipped), {} errors{}",
            self.run_id,
            self.networks,
            self.firms,
            self.unknown_firms,
            self.people,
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
    /// People already handled this run (listed by an earlier firm).
    seen_people: HashSet<String>,
}

/// A paged list: its pages' bodies (200s only), or stopped.
enum Paged {
    Pages(Vec<String>),
    Stopped,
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

    /// Fetch `base?pgnp=1`, then each page's `ResultInfo.Next`, until a
    /// page has no Next or no data, isn't a 200, or a request fails.
    async fn fetch_paged(&mut self, base: &str) -> Result<Paged> {
        let mut pages = Vec::new();
        let mut path = page_path(base, 1);
        let mut visited = HashSet::new();
        for _ in 0..MAX_PAGES {
            visited.insert(path.clone());
            match self.fetch(&path).await? {
                Fetched::Reply { status, body } => {
                    let next = reply::next_page(status, &body);
                    if status == 200 {
                        pages.push(body);
                    }
                    match next {
                        // A Next that goes back is the end, not a loop.
                        Some(n) if !visited.contains(&n) => path = n,
                        _ => return Ok(Paged::Pages(pages)),
                    }
                }
                Fetched::Failed => return Ok(Paged::Pages(pages)),
                Fetched::Stopped => return Ok(Paged::Stopped),
            }
        }
        tracing::warn!("{base}: stopped after {MAX_PAGES} pages");
        Ok(Paged::Pages(pages))
    }

    /// Every page of a network's AR list: its current ARs' FRNs, or None
    /// if stopped.
    async fn network(&mut self, frn: &str) -> Result<Option<Vec<String>>> {
        match self.fetch_paged(&ar_path(frn)).await? {
            Paged::Pages(pages) => {
                self.stats.networks += 1;
                Ok(Some(
                    pages
                        .iter()
                        .filter_map(|b| reply::parse(b))
                        .flat_map(|r| reply::appointed_reps(&r))
                        .filter(|a| a.current)
                        .map(|a| a.frn)
                        .collect(),
                ))
            }
            Paged::Stopped => Ok(None),
        }
    }

    /// All endpoints for one firm, then its people. Returns false if stopped.
    async fn firm(&mut self, frn: &str, extras: bool) -> Result<bool> {
        let [details, rest @ ..] = firm_paths(frn);
        match self.fetch(&details).await? {
            Fetched::Stopped => return Ok(false),
            Fetched::Reply { status, body } => {
                let known = status == 200 && reply::parse(&body).is_some_and(|r| !r.is_empty());
                if !known {
                    // Unknown to the register (Data null, or 404): nothing
                    // else to ask about it.
                    self.stats.unknown_firms += 1;
                    return Ok(true);
                }
            }
            Fetched::Failed => {}
        }
        let extra = if extras {
            extra_paths(frn).to_vec()
        } else {
            Vec::new()
        };
        for path in rest.iter().chain(&extra) {
            if let Fetched::Stopped = self.fetch(path).await? {
                return Ok(false);
            }
        }
        let pages = match self.fetch_paged(&individuals_path(frn)).await? {
            Paged::Pages(p) => p,
            Paged::Stopped => return Ok(false),
        };
        // Each person once per run, in list order.
        let mut irns = Vec::new();
        for body in &pages {
            if let Some(r) = reply::parse(body) {
                for p in reply::individuals(&r) {
                    if self.seen_people.insert(p.irn.clone()) {
                        irns.push(p.irn);
                    }
                }
            }
        }
        self.stats.people += irns.len();
        for irn in irns {
            if let Fetched::Stopped = self.fetch(&person_path(&irn)).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Crawl: every network's AR list first (`networks`, in FRN order), then
/// `frns` (the first `opts.limit`), saving replies to `store`. Checks
/// `stop` before each request: setting it (Ctrl+C) ends the run cleanly
/// after the current request.
pub async fn crawl(
    client: &FcaClient,
    store: &RawStore,
    frns: &[String],
    networks: &HashSet<String>,
    opts: CrawlOptions,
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
        seen_people: HashSet::new(),
    };
    let networks: BTreeSet<&String> = networks.iter().collect();
    let mut firms: Vec<String> = opts.firms(frns).to_vec();
    let result = async {
        tracing::info!("AR lists of {} networks", networks.len());
        let listed: HashSet<&String> = frns.iter().collect();
        let mut new_ars = BTreeSet::new();
        for frn in &networks {
            match crawler.network(frn).await? {
                Some(current) if opts.new_ars => {
                    let before: HashSet<String> = store
                        .previous_ar_pages(frn)?
                        .iter()
                        .filter_map(|b| reply::parse(b))
                        .flat_map(|r| reply::appointed_reps(&r))
                        .filter(|a| a.current)
                        .map(|a| a.frn)
                        .collect();
                    if !before.is_empty() {
                        new_ars.extend(
                            current
                                .into_iter()
                                .filter(|a| !listed.contains(a) && !before.contains(a)),
                        );
                    }
                }
                Some(_) => {}
                None => {
                    crawler.stats.interrupted = true;
                    return Ok(());
                }
            }
        }
        if opts.new_ars {
            tracing::info!(
                "{} current ARs not in the FRN list: crawled too",
                new_ars.len()
            );
            crawler.stats.new_ars = new_ars.len();
            firms.extend(new_ars);
        }
        for (i, frn) in firms.iter().enumerate() {
            if i % 250 == 0 {
                tracing::info!(
                    "firm {}/{} (FRN {frn}); {} requests so far",
                    i + 1,
                    firms.len(),
                    client.requests_made() - start_requests
                );
            }
            if !crawler.firm(frn, opts.extras).await? {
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

/// The request count for a crawl, from what is already saved.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Plan {
    pub networks: usize,
    pub firms: usize,
    /// Requests the saved replies show are still needed (already-saved URLs
    /// excluded). A list whose first page isn't saved counts one request:
    /// its further pages and people are unknown until it is fetched.
    pub requests: usize,
    /// Firms whose people list is fully saved (the sample).
    pub sampled_firms: usize,
    /// Of `requests`, those for firms not yet sampled (their fixed
    /// endpoints and first list page).
    pub unsampled_firms: usize,
    /// Extra list pages and people per sampled firm, for the estimate.
    pub per_firm_extra: f64,
    /// Of those, extra Individuals pages and people.
    pub per_firm_pages: f64,
    pub per_firm_people: f64,
    /// Per endpoint, in crawl order: (endpoint, still to make, whole crawl).
    pub by_endpoint: Vec<(&'static str, usize, usize)>,
    /// Requests the whole crawl takes, saved ones included (known part).
    pub total_known: usize,
    pub extras: bool,
    pub per_second: u32,
}

pub const EP_AR: &str = "Firm/{FRN}/AR (pages)";
pub const EP_LIST: &str = "Firm/{FRN}/Individuals (pages)";
pub const EP_PERSON: &str = "Individuals/{IRN}";

/// The endpoint a crawl path belongs to, for the plan's table.
fn endpoint_of(path: &str) -> &'static str {
    let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    match parts.as_slice() {
        [_, _] => "Firm/{FRN}",
        [_, _, "Address"] => "Firm/{FRN}/Address",
        [_, _, "Permissions"] => "Firm/{FRN}/Permissions",
        [_, _, "Names"] => "Firm/{FRN}/Names",
        [_, _, "Regulators"] => "Firm/{FRN}/Regulators/",
        [_, _, "Requirements"] => "Firm/{FRN}/Requirements",
        [_, _, "Passports"] => "Firm/{FRN}/Passports/",
        [_, _, "Waivers"] => "Firm/{FRN}/Waivers",
        [_, _, "Exclusions"] => "Firm/{FRN}/Exclusions",
        [_, _, "DisciplinaryHistory"] => "Firm/{FRN}/DisciplinaryHistory",
        _ => "other",
    }
}

impl Plan {
    fn count(&mut self, endpoint: &'static str, todo: usize, total: usize) {
        self.requests += todo;
        self.total_known += total;
        match self.by_endpoint.iter_mut().find(|e| e.0 == endpoint) {
            Some(e) => {
                e.1 += todo;
                e.2 += total;
            }
            None => self.by_endpoint.push((endpoint, todo, total)),
        }
    }

    /// Estimated extra requests for an endpoint from the unsampled firms.
    fn estimated_extra(&self, endpoint: &str) -> usize {
        let per = match endpoint {
            EP_LIST => self.per_firm_pages,
            EP_PERSON => self.per_firm_people,
            _ => 0.0,
        };
        (self.unsampled_firms as f64 * per).round() as usize
    }
    /// Requests still needed, with unsampled firms' people and extra pages
    /// estimated from the sampled firms.
    pub fn estimated_requests(&self) -> usize {
        self.requests + self.estimated_extra(EP_LIST) + self.estimated_extra(EP_PERSON)
    }

    /// The whole crawl, saved requests included, estimated the same way.
    pub fn estimated_total(&self) -> usize {
        self.total_known + self.estimated_extra(EP_LIST) + self.estimated_extra(EP_PERSON)
    }
}

pub fn seconds_at(requests: usize, per_second: u32) -> f64 {
    requests as f64 / f64::from(per_second.max(1))
}

impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let real = fca::REAL_MAX_PER_SECOND;
        writeln!(
            f,
            "Plan: AR lists of {} networks, then {} firms{}.",
            self.networks,
            self.firms,
            if self.extras { " with --extras" } else { "" }
        )?;
        writeln!(
            f,
            "  Known from saved replies: {} requests still to make (whole crawl: {}).",
            self.requests, self.total_known
        )?;
        if self.unsampled_firms > 0 && self.sampled_firms > 0 {
            writeln!(
                f,
                "  {} firms not fetched yet; from the {} whose lists are saved, each adds about \
                 {:.1} more (list pages and people).",
                self.unsampled_firms, self.sampled_firms, self.per_firm_extra
            )?;
            writeln!(
                f,
                "  Estimate: {} requests still to make, {} for the whole crawl.",
                self.estimated_requests(),
                self.estimated_total()
            )?;
        } else if self.unsampled_firms > 0 {
            writeln!(
                f,
                "  {} firms not fetched yet: their extra list pages and people are unknown \
                 (collect a sample with --limit N, then plan again for an estimate).",
                self.unsampled_firms
            )?;
        }
        let estimating = self.unsampled_firms > 0 && self.sampled_firms > 0;
        writeln!(
            f,
            "  {:<36} {:>12} {:>12}",
            "Requests by endpoint",
            "still to make",
            if estimating {
                "whole (est.)"
            } else {
                "whole crawl"
            }
        )?;
        for (ep, todo, total) in &self.by_endpoint {
            let more = if estimating {
                self.estimated_extra(ep)
            } else {
                0
            };
            writeln!(f, "  {ep:<36} {:>12} {:>12}", todo + more, total + more)?;
        }
        let todo = self.estimated_requests();
        let total = self.estimated_total();
        writeln!(f, "  {:<36} {todo:>12} {total:>12}", "Total")?;
        writeln!(
            f,
            "  Time for what's left: {} at {}/s here; {} at {real}/s on the real register.",
            human_duration(seconds_at(todo, self.per_second)),
            self.per_second,
            human_duration(seconds_at(todo, real))
        )?;
        write!(
            f,
            "  Whole crawl on the real register at {real}/s: {} ({} requests).",
            human_duration(seconds_at(total, real)),
            total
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

/// Count the requests a crawl would make, without making any: follows
/// saved pages through Next and counts saved lists' people.
pub fn plan(
    base: &Url,
    store: &RawStore,
    frns: &[String],
    networks: &HashSet<String>,
    opts: CrawlOptions,
    per_second: u32,
) -> Result<Plan> {
    let firms = opts.firms(frns);
    let mut plan = Plan {
        networks: networks.len(),
        firms: firms.len(),
        extras: opts.extras,
        per_second,
        ..Default::default()
    };
    let saved = |path: &str| -> Result<Option<(u16, String)>> {
        Ok(store.final_reply(fca::join(base, path)?.as_str())?)
    };
    // A list: (requests still needed, requests in all, saved 200 bodies,
    // whether every page is saved). An unsaved page counts one request;
    // what follows it is unknown.
    let paged = |base_path: &str| -> Result<(usize, usize, Vec<String>, bool)> {
        let mut path = page_path(base_path, 1);
        let mut bodies = Vec::new();
        let mut total = 0;
        let mut visited = HashSet::new();
        for _ in 0..MAX_PAGES {
            visited.insert(path.clone());
            total += 1;
            match saved(&path)? {
                None => return Ok((1, total, bodies, false)),
                Some((status, body)) => {
                    let next = reply::next_page(status, &body);
                    if status == 200 {
                        bodies.push(body);
                    }
                    match next {
                        Some(n) if !visited.contains(&n) => path = n,
                        _ => return Ok((0, total, bodies, true)),
                    }
                }
            }
        }
        Ok((0, total, bodies, true))
    };
    let mut nets: Vec<&String> = networks.iter().collect();
    nets.sort();
    for frn in nets {
        let (todo, total, _, _) = paged(&ar_path(frn))?;
        plan.count(EP_AR, todo, total);
    }
    let mut seen_people = HashSet::new();
    let (mut sampled_pages, mut sampled_people) = (0usize, 0usize);
    for frn in firms {
        let [details, rest @ ..] = firm_paths(frn);
        let details_saved = saved(&details)?;
        plan.count("Firm/{FRN}", usize::from(details_saved.is_none()), 1);
        match details_saved {
            None => {}
            Some((status, body)) => {
                let known = status == 200 && reply::parse(&body).is_some_and(|r| !r.is_empty());
                if !known {
                    continue;
                }
            }
        }
        let extra = if opts.extras {
            extra_paths(frn).to_vec()
        } else {
            Vec::new()
        };
        for path in rest.iter().chain(&extra) {
            let todo = usize::from(saved(path)?.is_none());
            plan.count(endpoint_of(path), todo, 1);
        }
        let (todo, total, bodies, complete) = paged(&individuals_path(frn))?;
        plan.count(EP_LIST, todo, total);
        if !complete {
            plan.unsampled_firms += 1;
            continue;
        }
        plan.sampled_firms += 1;
        sampled_pages += total - 1;
        for body in &bodies {
            let Some(r) = reply::parse(body) else {
                continue;
            };
            for p in reply::individuals(&r) {
                if seen_people.insert(p.irn.clone()) {
                    sampled_people += 1;
                    let todo = usize::from(saved(&person_path(&p.irn))?.is_none());
                    plan.count(EP_PERSON, todo, 1);
                }
            }
        }
    }
    if plan.sampled_firms > 0 {
        let n = plan.sampled_firms as f64;
        plan.per_firm_pages = sampled_pages as f64 / n;
        plan.per_firm_people = sampled_people as f64 / n;
        plan.per_firm_extra = plan.per_firm_pages + plan.per_firm_people;
    }
    Ok(plan)
}

#[cfg(test)]
mod tests;
