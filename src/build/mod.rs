//! `build` command: load the seed JSON into data/market.sqlite.
//!
//! The database is written to `<out>.tmp` and renamed over `<out>` only once
//! it is complete, so `serve` never opens a half-built file.

pub mod demo;
pub mod geocode;
pub mod notify;
pub mod obsidian;
pub mod people;
pub mod register;
pub(crate) mod schema;
pub mod seed;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, params, types::Value as SqlValue};

use seed::SeedFirm;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub const SOURCE_SEED: &str = "gtm_seed";
pub const SOURCE_SEED_NETWORK: &str = "gtm_seed_network";

pub const TYPE_AR: &str = "Appointed Representative";
pub const TYPE_NETWORK: &str = "Network";
pub const TYPE_DA: &str = "Directly authorised";

/// AR if the status mentions it, else Network if another firm names this one
/// as its network, else Directly authorised.
pub fn firm_type(status: Option<&str>, is_network: bool) -> &'static str {
    if status.is_some_and(|s| s.to_lowercase().contains("appointed representative")) {
        TYPE_AR
    } else if is_network {
        TYPE_NETWORK
    } else {
        TYPE_DA
    }
}

/// Inactive if the status is missing/blank or starts with "No longer". Such
/// firms aren't loaded (see [`is_current`]), so every loaded seed firm is
/// active.
pub fn is_active(status: Option<&str>) -> bool {
    status.is_some_and(|s| !s.to_lowercase().starts_with("no longer"))
}

#[derive(Debug, Default)]
pub struct Summary {
    pub firms_loaded: i64,
    pub skipped_no_frn: usize,
    pub duplicate_frns: usize,
    pub by_status: Vec<(String, i64)>,
    pub by_type: Vec<(String, i64)>,
    /// Seed firms that are pure advice / advice plus other services
    /// (accountancy, legal or software).
    pub pure_advice: i64,
    pub non_pure_advice: i64,
    pub networks_found: i64,
    pub network_stubs: i64,
    pub no_postcode: i64,
    pub links_by_source: Vec<(String, i64)>,
    /// data_issue detail ("<network name> (matches N network FRNs)") and firm count.
    pub unlinked_by_network: Vec<(String, i64)>,
    /// (frn, firm name) of firms that name themselves as their network.
    pub self_referencing: Vec<(String, Option<String>)>,
    /// Seed postcode fields holding several postcodes (the first valid one is used).
    pub multi_postcode: usize,
    /// Seed postcode fields that failed the format check (stored as NULL).
    pub invalid_postcode: usize,
    /// Directly authorised firms with a network (status_network_conflict),
    /// by status.
    pub status_network_conflict: Vec<(String, i64)>,
    /// Set once people, snapshots and movements have been processed.
    pub people: Option<people::PeopleSummary>,
    /// Set once geocoding has run.
    pub geo: Option<geocode::GeoSummary>,
    /// Firms in the search index, once built.
    pub search_indexed: Option<usize>,
    pub notify: Option<notify::NotifySummary>,
    /// Set when FCA Register replies were loaded (`build --fca`).
    pub register: Option<register::RegisterSummary>,
    /// The onboarded list: joined, or why not (no source, or the fetch failed).
    pub obsidian: Option<std::result::Result<obsidian::ObsidianSummary, String>>,
}

impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Firms loaded: {}", self.firms_loaded)?;
        if self.skipped_no_frn > 0 || self.duplicate_frns > 0 {
            writeln!(
                f,
                "  skipped: {} with no FRN, {} duplicate FRNs",
                self.skipped_no_frn, self.duplicate_frns
            )?;
        }
        writeln!(f, "By status:")?;
        for (status, n) in &self.by_status {
            writeln!(f, "  {n:>7}  {status}")?;
        }
        writeln!(f, "By type:")?;
        for (ty, n) in &self.by_type {
            writeln!(f, "  {n:>7}  {ty}")?;
        }
        writeln!(
            f,
            "Networks found: {} ({} stubs not in the seed)",
            self.networks_found, self.network_stubs
        )?;
        writeln!(f, "Firms with no postcode: {}", self.no_postcode)?;
        writeln!(
            f,
            "Postcode fields with several postcodes (first valid one used): {}",
            self.multi_postcode
        )?;
        writeln!(
            f,
            "Postcode fields failing the format check (stored as NULL): {}",
            self.invalid_postcode
        )?;
        writeln!(f, "Network links by source:")?;
        for (source, n) in &self.links_by_source {
            writeln!(f, "  {n:>7}  {source}")?;
        }
        let unlinked: i64 = self.unlinked_by_network.iter().map(|(_, n)| n).sum();
        writeln!(
            f,
            "Unlinked name-only firms (name maps to 0 or 2+ network FRNs): {unlinked}"
        )?;
        for (detail, n) in &self.unlinked_by_network {
            writeln!(f, "  {n:>7}  {detail}")?;
        }
        write!(
            f,
            "Self-referencing network (skipped): {}",
            self.self_referencing.len()
        )?;
        for (frn, name) in &self.self_referencing {
            write!(f, "\n  {frn}  {}", name.as_deref().unwrap_or("(no name)"))?;
        }
        let conflicts: i64 = self.status_network_conflict.iter().map(|(_, n)| n).sum();
        write!(
            f,
            "\nDirectly authorised firms with a network (status_network_conflict): {conflicts}"
        )?;
        for (status, n) in &self.status_network_conflict {
            write!(f, "\n  {n:>7}  {status}")?;
        }
        write!(
            f,
            "\nAdvice focus (seed firms; non-pure: services include any of {}):\n  {:>7}  pure\n  {:>7}  non-pure",
            NON_PURE_SERVICES.map(|(code, _)| code).join(", "),
            self.pure_advice,
            self.non_pure_advice
        )?;
        if let Some(register) = &self.register {
            write!(f, "\n{register}")?;
        }
        if let Some(people) = &self.people {
            write!(f, "\n{people}")?;
        }
        match &self.obsidian {
            Some(Ok(o)) => write!(f, "\n{}", o.to_string().trim_end())?,
            Some(Err(e)) if e.starts_with("ONBOARDED_SOURCE") => {
                write!(f, "\nObsidian status: not loaded: {e}")?
            }
            Some(Err(e)) => write!(
                f,
                "\nObsidian status: not loaded: {e}\n  no previous list to keep: every firm UNKNOWN"
            )?,
            None => write!(f, "\nObsidian status: not loaded: ONBOARDED_SOURCE not set")?,
        }
        if let Some(geo) = &self.geo {
            write!(f, "\n{geo}")?;
        }
        if let Some(n) = self.search_indexed {
            write!(f, "\nSearch index: {n} firms")?;
        }
        if let Some(n) = &self.notify {
            write!(f, "\n{n}")?;
        }
        Ok(())
    }
}

pub const LINK_SEED_FRN: &str = "seed_frn";
pub const LINK_NAME_INFERRED: &str = "seed_name_inferred";
pub const ISSUE_SELF_REFERENCE: &str = "network_self_reference";
pub const ISSUE_NAME_UNLINKED: &str = "network_name_unlinked";
pub const ISSUE_MULTIPLE_POSTCODES: &str = "multiple_postcodes";
pub const ISSUE_INVALID_POSTCODE: &str = "invalid_postcode";
/// Only seed firms whose services include at least one of these are loaded;
/// the rest are left out of the database entirely (network stubs are kept).
/// The rule itself is [`in_scope`].
pub const SCOPE_SERVICES: [&str; 3] = ["ADVISORY", "RETIREMENT_PLANNING", "INVESTMENT"];

/// A seed firm listing any of these is not pure advice; its label names them
/// in this order ("Advice + accountancy and legal"). Corporate advisory,
/// insurance and mortgages don't count.
pub const NON_PURE_SERVICES: [(&str, &str); 3] = [
    ("ACCOUNTANT", "accountancy"),
    ("LEGAL", "legal"),
    ("SOFTWARE", "software"),
];
pub const FOCUS_PURE: &str = "pure";
pub const FOCUS_MIXED: &str = "mixed";
pub const LABEL_PURE: &str = "Pure advice";

/// "Pure advice", or "Advice + " and the other businesses in plain words:
/// "Advice + legal", "Advice + accountancy and legal",
/// "Advice + accountancy, legal and software". Codes not in
/// [`NON_PURE_SERVICES`] are ignored.
pub fn advice_label<S: AsRef<str>>(services: &[S]) -> String {
    let words: Vec<&str> = NON_PURE_SERVICES
        .iter()
        .filter(|(code, _)| services.iter().any(|s| s.as_ref() == *code))
        .map(|(_, word)| *word)
        .collect();
    match words.as_slice() {
        [] => LABEL_PURE.to_string(),
        [one] => format!("Advice + {one}"),
        [rest @ .., last] => format!("Advice + {} and {last}", rest.join(", ")),
    }
}

/// The scope rule, and the only place it is decided: a seed firm is in
/// scope (loaded, if also current) when it lists any of [`SCOPE_SERVICES`].
/// To scope by FCA permissions instead, change this function (and the
/// mirrors in generator/gen_mock.py and generator/gen_metabase.py).
pub fn in_scope(firm: &SeedFirm) -> bool {
    firm.services
        .iter()
        .any(|x| SCOPE_SERVICES.contains(&x.as_str()))
}

/// Seed statuses of firms that have closed or are closing: never loaded.
pub const REMOVED_STATUSES: [&str; 3] = [
    "No longer authorised",
    "No longer registered as an Appointed Representative",
    "Authorised - applied to cancel",
];

/// A seed firm is current (loaded) only if it has a status and it isn't
/// one of [`REMOVED_STATUSES`]. Network stubs aren't seed rows, so they
/// stay whatever this says.
pub fn is_current(firm: &SeedFirm) -> bool {
    firm.regulatory_status
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| {
            !s.is_empty() && !REMOVED_STATUSES.iter().any(|r| r.eq_ignore_ascii_case(s))
        })
}

/// A seed firm is loaded only if it is in scope and current.
pub fn is_loaded(firm: &SeedFirm) -> bool {
    in_scope(firm) && is_current(firm)
}
/// A firm typed Directly authorised that has a network
/// link or names a network in the seed: its status and network disagree.
pub const ISSUE_STATUS_NETWORK_CONFLICT: &str = "status_network_conflict";

/// How a seed firm's `network` field was resolved.
#[derive(Debug, Clone, PartialEq)]
pub enum NetworkLink {
    /// No network named.
    None,
    Linked {
        frn: String,
        source: &'static str,
    },
    /// The firm names itself as its network.
    SelfReference,
    /// Name only, and the name maps to `candidates` network FRNs (not exactly one).
    Unlinked {
        candidates: usize,
    },
    /// Name only, and the firm isn't an Appointed Representative, so no link
    /// is inferred (it keeps its seed network name).
    NotInferred,
}

/// Network name -> every distinct network FRN the seed gives for it
/// (ignoring self-references).
pub fn network_frns_by_name(rows: &[(String, SeedFirm)]) -> HashMap<String, BTreeSet<String>> {
    let mut map: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (frn, firm) in rows {
        let Some(net) = &firm.network else { continue };
        if let (Some(name), Some(net_frn)) = (&net.name, &net.regulatory_number)
            && net_frn != frn
        {
            map.entry(name.clone()).or_default().insert(net_frn.clone());
        }
    }
    map
}

/// Resolve one firm's network: the seed FRN if given, otherwise (Appointed
/// Representatives only) the FRN its exact name maps to if that is unique.
/// A firm whose name or FRN points at itself is a self-reference, whatever
/// its type.
pub fn resolve_network(
    frn: &str,
    is_ar: bool,
    firm: &SeedFirm,
    by_name: &HashMap<String, BTreeSet<String>>,
) -> NetworkLink {
    let Some(net) = &firm.network else {
        return NetworkLink::None;
    };
    let (net_frn, source) = match (&net.regulatory_number, &net.name) {
        (Some(net_frn), _) => (net_frn, LINK_SEED_FRN),
        (None, Some(name)) => {
            let candidates = by_name.get(name);
            match candidates.map(|c| c.iter().collect::<Vec<_>>()).as_deref() {
                Some([only]) if *only == frn => return NetworkLink::SelfReference,
                _ if !is_ar => return NetworkLink::NotInferred,
                Some([only]) => (*only, LINK_NAME_INFERRED),
                _ => {
                    return NetworkLink::Unlinked {
                        candidates: candidates.map_or(0, |c| c.len()),
                    };
                }
            }
        }
        (None, None) => return NetworkLink::None,
    };
    if net_frn == frn {
        NetworkLink::SelfReference
    } else {
        NetworkLink::Linked {
            frn: net_frn.clone(),
            source,
        }
    }
}

/// Stub display names: when two or more networks share a name, each stub
/// becomes "Name (FRN)". Seed firms keep their own names.
fn stub_display_names(
    networks: &BTreeMap<String, Option<String>>,
    seed_names: &HashMap<&str, Option<&str>>,
) -> BTreeMap<String, Option<String>> {
    let name_of = |frn: &str, stub_name: &Option<String>| -> Option<String> {
        match seed_names.get(frn) {
            Some(seed_name) => seed_name.map(str::to_string),
            None => stub_name.clone(),
        }
    };
    let mut uses: HashMap<String, usize> = HashMap::new();
    for (frn, stub_name) in networks {
        if let Some(name) = name_of(frn, stub_name) {
            *uses.entry(name).or_default() += 1;
        }
    }
    networks
        .iter()
        .filter(|(frn, _)| !seed_names.contains_key(frn.as_str()))
        .map(|(frn, name)| {
            let display = name.as_ref().map(|n| {
                if uses.get(n).copied().unwrap_or(0) >= 2 {
                    format!("{n} ({frn})")
                } else {
                    n.clone()
                }
            });
            (frn.clone(), display)
        })
        .collect()
}

pub struct BuildOptions {
    pub seed: PathBuf,
    pub out: PathBuf,
    /// Postcode cache database (data/raw.sqlite).
    pub raw: PathBuf,
    /// Use only the postcode cache; no network.
    pub offline: bool,
    pub postcodes_base_url: String,
    /// Raw FCA reply store to load on top of the seed.
    pub fca: Option<PathBuf>,
    /// Where the onboarded (Obsidian customer) list comes from; None: skip.
    pub onboarded: Option<crate::onboarded::Source>,
    /// Events CSV for event_nearby notifications (EVENTS_FILE); None: none.
    pub events: Option<PathBuf>,
}

/// Read the seed, load and geocode it, and atomically write the database.
pub async fn run(opts: &BuildOptions) -> Result<Summary> {
    let (seed_path, out) = (opts.seed.as_path(), opts.out.as_path());
    let text = fs::read_to_string(seed_path)
        .map_err(|e| format!("reading {}: {e}", seed_path.display()))?;
    let firms: Vec<SeedFirm> =
        serde_json::from_str(&text).map_err(|e| format!("parsing {}: {e}", seed_path.display()))?;
    drop(text);

    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir)?;
    }
    let tmp = tmp_path(out);
    if tmp.exists() {
        fs::remove_file(&tmp)?;
    }

    let result = build_into(&tmp, firms, opts).await;
    match result {
        Ok(summary) => {
            fs::rename(&tmp, out)?;
            Ok(summary)
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

async fn build_into(tmp: &Path, firms: Vec<SeedFirm>, opts: &BuildOptions) -> Result<Summary> {
    let mut conn = Connection::open(tmp)?;
    let mut summary = load(&mut conn, firms)?;
    if let Some(fca) = &opts.fca {
        summary.register = Some(register::apply(&mut conn, fca)?);
    }
    let today = people::today(&conn)?;
    let register_snapshots = match (&opts.fca, &summary.register) {
        (Some(fca), Some(r)) if !r.snapshots.is_empty() => {
            Some(register::load_snapshots(&conn, fca, &r.snapshots)?)
        }
        _ => None,
    };
    summary.people = Some(match &register_snapshots {
        // FCA Register snapshots: the store holds the whole history.
        Some(snaps) => people::process_register_snapshots(&conn, &today, snaps)?,
        None => {
            // Role snapshots and movements build up across builds: start
            // from the previous database's, then add today's. An unreadable
            // previous file (not a database) has no history to keep.
            if let Err(e) = people::carry_over(&conn, &opts.out) {
                tracing::warn!(
                    "not carrying role snapshots over from {}: {e}",
                    opts.out.display()
                );
            }
            people::process(
                &conn,
                &today,
                people::SNAPSHOT_FROM_ROLES,
                people::last_collection(opts.fca.as_deref().unwrap_or(&opts.raw)),
            )?
        }
    });
    if let Some(r) = summary.register.as_mut() {
        register::finish(&conn, r)?;
    }
    summary.obsidian = Some(load_onboarded(&conn, opts.onboarded.as_ref(), &opts.out).await?);
    set_demo_flag(&conn, false)?;
    let geocoder = if opts.offline {
        None
    } else {
        Some(geocode::Geocoder::new(&opts.postcodes_base_url)?)
    };
    summary.geo = Some(geocode::geocode(&conn, &opts.raw, geocoder.as_ref()).await?);
    summary.search_indexed = Some(crate::search::build_index(&conn)?);
    let mut events = match &opts.events {
        Some(p) => notify::read_events(p)?,
        None => Vec::new(),
    };
    notify::place_events(&mut events, &opts.raw)?;
    let events_source = opts
        .events
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned());
    summary.notify = Some(notify::detect(
        &conn,
        &today,
        &events,
        events_source.as_deref(),
    )?);
    conn.close().map_err(|(_, e)| e)?;
    Ok(summary)
}

/// Fetch the onboarded list once and join it. A failed fetch doesn't fail
/// the build: the previous build's list (in `previous`, the database being
/// replaced) is joined again and marked stale, keeping its source and fetch
/// date; with no previous list the table stays empty. Either way the error
/// is reported and kept in build_stat.
async fn load_onboarded(
    conn: &Connection,
    source: Option<&crate::onboarded::Source>,
    previous: &Path,
) -> Result<std::result::Result<obsidian::ObsidianSummary, String>> {
    let Some(source) = source else {
        obsidian::record_missing(conn, "none", None)?;
        conn.execute(
            "INSERT OR REPLACE INTO build_stat (key, value) VALUES (?1, ?2)",
            params![obsidian::STAT_STATE, obsidian::STATE_OFF],
        )?;
        return Ok(Err("ONBOARDED_SOURCE not set".into()));
    };
    tracing::info!("fetching the onboarded list from {}", source.label());
    match source.fetch().await {
        Ok(rows) => Ok(Ok(obsidian::apply(
            conn,
            &rows,
            &source.label(),
            source.is_mock(),
        )?)),
        Err(e) => {
            let msg = e.to_string();
            let prev = obsidian::read_previous(previous).unwrap_or_else(|e| {
                tracing::warn!(
                    "can't read the previous Obsidian status from {}: {e}",
                    previous.display()
                );
                None
            });
            match prev {
                Some(prev) => {
                    tracing::warn!(
                        "{msg}; keeping the previous build's list ({}, fetched {})",
                        prev.source,
                        prev.fetched_at
                    );
                    Ok(Ok(obsidian::apply_previous(conn, &prev, &msg)?))
                }
                None => {
                    tracing::warn!("{msg}; no previous list to keep: every firm UNKNOWN");
                    obsidian::mark_unknown(conn, &source.label(), &msg)?;
                    Ok(Err(msg))
                }
            }
        }
    }
}

fn tmp_path(out: &Path) -> PathBuf {
    let mut s = OsString::from(out.as_os_str());
    s.push(".tmp");
    PathBuf::from(s)
}

/// Create the schema and load the seed firms into `conn`.
pub fn load(conn: &mut Connection, firms: Vec<SeedFirm>) -> Result<Summary> {
    conn.execute_batch(schema::SCHEMA)?;
    let mut summary = Summary::default();

    // Keep the first row for each FRN.
    let mut seen = HashSet::new();
    let mut rows = Vec::with_capacity(firms.len());
    // frn -> original postcode field, where it held several postcodes.
    let mut multi_postcode: Vec<(String, String)> = Vec::new();
    // frn -> original postcode field, where it failed the format check. The
    // firm gets NULL; firm_contact keeps the original.
    let mut invalid_postcode: HashMap<String, String> = HashMap::new();
    for mut firm in firms {
        let Some(frn) = firm.regulatory_number.clone() else {
            summary.skipped_no_frn += 1;
            continue;
        };
        if !seen.insert(frn.clone()) {
            summary.duplicate_frns += 1;
            continue;
        }
        if let Some(raw) = firm.postcode.take() {
            let picked = geocode::pick_postcode(&raw);
            match picked.postcode {
                Some(pc) if geocode::is_plausible_postcode(&pc) => {
                    if picked.several {
                        multi_postcode.push((frn.clone(), raw));
                    }
                    firm.postcode = Some(pc);
                }
                Some(_) => {
                    invalid_postcode.insert(frn.clone(), raw);
                }
                None => {}
            }
        }
        rows.push((frn, firm));
    }

    // Resolve each firm's network, then collect every linked network FRN with
    // the first name seen for it.
    let by_name = network_frns_by_name(&rows);
    let links: Vec<NetworkLink> = rows
        .iter()
        .map(|(frn, firm)| {
            let is_ar = firm_type(firm.regulatory_status.as_deref(), false) == TYPE_AR;
            resolve_network(frn, is_ar, firm, &by_name)
        })
        .collect();
    let mut networks: BTreeMap<String, Option<String>> = BTreeMap::new();
    for ((_, firm), link) in rows.iter().zip(&links) {
        if let NetworkLink::Linked { frn: net_frn, .. } = link {
            let name = networks.entry(net_frn.clone()).or_default();
            if name.is_none() {
                *name = firm.network.as_ref().and_then(|n| n.name.clone());
            }
        }
    }
    let seed_names: HashMap<&str, Option<&str>> = rows
        .iter()
        .map(|(frn, f)| (frn.as_str(), f.name.as_deref()))
        .collect();
    let stubs = stub_display_names(&networks, &seed_names);

    // Leave out-of-scope and closed (or closing, or status-less) seed firms
    // out entirely: no firm row, contacts, services, links or issues.
    // Networks and stubs were worked out from every seed row above, so each
    // network stub is still created; a link to a seed network that is itself
    // not loaded is dropped.
    let (rows, links): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .zip(links)
        .filter(|((_, firm), _)| is_loaded(firm))
        .unzip();
    let loaded: HashSet<&str> = rows.iter().map(|(frn, _)| frn.as_str()).collect();
    multi_postcode.retain(|(frn, _)| loaded.contains(frn.as_str()));
    invalid_postcode.retain(|frn, _| loaded.contains(frn.as_str()));
    summary.multi_postcode = multi_postcode.len();
    summary.invalid_postcode = invalid_postcode.len();
    let linkable = |net: &str| loaded.contains(net) || stubs.contains_key(net);

    let tx = conn.transaction()?;
    {
        let mut ins_firm = tx.prepare(
            "INSERT INTO firm (frn, name, status, type, is_network, is_directly_authorised,
                               is_active, client_facing_count, client_facing_source, postcode,
                               latitude, longitude, region, has_location, fca_url, source,
                               last_checked, network_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, 'none', ?8, NULL, NULL, NULL, 0, ?9, ?10,
                     NULL, ?11)",
        )?;
        let mut ins_contact = tx.prepare(
            "INSERT INTO firm_contact (frn, address_type, address_lines, town, postcode, phone,
                                       email, website, contact_name)
             VALUES (?1, 'seed_unspecified', ?2, ?3, ?4, ?5, NULL, ?6, NULL)",
        )?;
        let mut ins_service =
            tx.prepare("INSERT OR IGNORE INTO firm_service (frn, service) VALUES (?1, ?2)")?;
        let mut ins_extra = tx.prepare(
            "INSERT INTO seed_extra (frn, linkedin, year_founded, employee_count_estimate,
                                     seed_latitude, seed_longitude)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        let mut ins_member = tx.prepare(
            "INSERT OR IGNORE INTO network_member (network_frn, member_frn, status, effective_from,
                                                   link_source)
             VALUES (?1, ?2, ?3, NULL, ?4)",
        )?;
        let mut ins_issue =
            tx.prepare("INSERT INTO data_issue (frn, issue, detail) VALUES (?1, ?2, ?3)")?;

        for (frn, original) in &multi_postcode {
            ins_issue.execute(params![frn, ISSUE_MULTIPLE_POSTCODES, original])?;
        }
        for (frn, original) in &invalid_postcode {
            ins_issue.execute(params![frn, ISSUE_INVALID_POSTCODE, original])?;
        }

        for (frn, f) in &rows {
            let is_network = networks.contains_key(frn);
            let status = f.regulatory_status.as_deref();
            let ty = firm_type(status, is_network);
            ins_firm.execute(params![
                frn,
                f.name,
                f.regulatory_status,
                ty,
                is_network,
                ty != TYPE_AR,
                is_active(status),
                f.postcode,
                f.fca_url,
                SOURCE_SEED,
                f.network.as_ref().and_then(|n| n.name.as_deref()),
            ])?;
            let contact_postcode = invalid_postcode.get(frn).or(f.postcode.as_ref());
            ins_contact.execute(params![
                frn,
                f.address,
                f.city,
                contact_postcode,
                f.phone,
                f.website
            ])?;
            for service in &f.services {
                ins_service.execute(params![frn, service])?;
            }
            ins_extra.execute(params![
                frn,
                f.linked_in,
                int_or_text(&f.year_founded),
                int_or_text(&f.employee_count),
                parse_f64(&f.latitude),
                parse_f64(&f.longitude),
            ])?;
        }

        // Networks that aren't firms in the seed get a stub row. Their status
        // is unknown (not "inactive"), so is_active and is_directly_authorised
        // are NULL. Readers treat a NULL is_active as active.
        for (net_frn, display_name) in &stubs {
            ins_firm.execute(params![
                net_frn,
                display_name,
                None::<String>,
                TYPE_NETWORK,
                true,
                None::<bool>,
                None::<bool>,
                None::<String>,
                None::<String>,
                SOURCE_SEED_NETWORK,
                None::<String>,
            ])?;
        }

        for ((frn, firm), link) in rows.iter().zip(&links) {
            let net_name = firm.network.as_ref().and_then(|n| n.name.as_deref());
            match link {
                NetworkLink::Linked {
                    frn: net_frn,
                    source,
                } if linkable(net_frn) => {
                    ins_member.execute(params![net_frn, frn, firm.regulatory_status, source])?;
                }
                // Not linkable: the network is a seed firm that wasn't loaded.
                NetworkLink::None | NetworkLink::NotInferred | NetworkLink::Linked { .. } => {}
                NetworkLink::SelfReference => {
                    ins_issue.execute(params![frn, ISSUE_SELF_REFERENCE, net_name])?;
                }
                NetworkLink::Unlinked { candidates } => {
                    let detail = format!(
                        "{} (matches {candidates} network FRNs)",
                        net_name.unwrap_or("(no name)")
                    );
                    ins_issue.execute(params![frn, ISSUE_NAME_UNLINKED, detail])?;
                }
            }
        }
    }
    tx.commit()?;

    // Directly authorised but with a network: the status says one thing, the
    // network link or seed network name another. Network name: the seed's,
    // else the linked network's.
    conn.execute(
        &format!(
            "INSERT INTO data_issue (frn, issue, detail)
             SELECT f.frn, ?1,
                    'status: ' || COALESCE(f.status, '(none)') || '; network: ' ||
                    COALESCE(f.network_name, (
                        SELECT COALESCE(n.name, m.network_frn) FROM network_member m
                        LEFT JOIN firm n ON n.frn = m.network_frn
                        WHERE m.member_frn = f.frn
                        ORDER BY m.link_source = '{LINK_SEED_FRN}' DESC, m.network_frn LIMIT 1))
             FROM firm f
             WHERE f.type = ?2
               AND (f.network_name IS NOT NULL
                    OR EXISTS (SELECT 1 FROM network_member m WHERE m.member_frn = f.frn))
             ORDER BY f.frn"
        ),
        params![ISSUE_STATUS_NETWORK_CONFLICT, TYPE_DA],
    )?;

    apply_advice_focus(conn)?;

    let count = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0));
    let group = |sql: &str| -> rusqlite::Result<Vec<(String, i64)>> {
        conn.prepare(sql)?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    };
    summary.firms_loaded = count("SELECT COUNT(*) FROM firm WHERE source = 'gtm_seed'")?;
    summary.by_status = group(
        "SELECT COALESCE(status, '(none)'), COUNT(*) FROM firm WHERE source = 'gtm_seed'
         GROUP BY 1 ORDER BY 2 DESC, 1",
    )?;
    summary.by_type = group(
        "SELECT type, COUNT(*) FROM firm WHERE source = 'gtm_seed' GROUP BY 1 ORDER BY 2 DESC, 1",
    )?;
    summary.networks_found = count("SELECT COUNT(*) FROM firm WHERE is_network = 1")?;
    summary.network_stubs = count("SELECT COUNT(*) FROM firm WHERE source = 'gtm_seed_network'")?;
    summary.no_postcode = count(
        "SELECT COUNT(*) FROM firm f WHERE source = 'gtm_seed' AND postcode IS NULL
           AND NOT EXISTS (SELECT 1 FROM data_issue d
                           WHERE d.frn = f.frn AND d.issue = 'invalid_postcode')",
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO build_stat (key, value) VALUES
             ('postcode_fields_multiple', ?1), ('postcode_fields_invalid', ?2)",
        params![
            summary.multi_postcode as i64,
            summary.invalid_postcode as i64
        ],
    )?;
    summary.links_by_source =
        group("SELECT link_source, COUNT(*) FROM network_member GROUP BY 1 ORDER BY 2 DESC, 1")?;
    summary.unlinked_by_network = group(
        "SELECT detail, COUNT(*) FROM data_issue WHERE issue = 'network_name_unlinked'
         GROUP BY 1 ORDER BY 2 DESC, 1",
    )?;
    summary.status_network_conflict = conn
        .prepare(
            "SELECT COALESCE(f.status, '(none)'), COUNT(*) FROM data_issue d
             JOIN firm f ON f.frn = d.frn WHERE d.issue = ?1
             GROUP BY 1 ORDER BY 2 DESC, 1",
        )?
        .query_map([ISSUE_STATUS_NETWORK_CONFLICT], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    conn.execute(
        "INSERT OR REPLACE INTO build_stat (key, value) VALUES ('status_network_conflict', ?1)",
        [summary
            .status_network_conflict
            .iter()
            .map(|(_, n)| n)
            .sum::<i64>()],
    )?;
    summary.pure_advice = count(&format!(
        "SELECT COUNT(*) FROM firm WHERE source = '{SOURCE_SEED}' AND advice_focus = '{FOCUS_PURE}'"
    ))?;
    summary.non_pure_advice = count(&format!(
        "SELECT COUNT(*) FROM firm WHERE source = '{SOURCE_SEED}' AND advice_focus = '{FOCUS_MIXED}'"
    ))?;
    summary.self_referencing = conn
        .prepare(
            "SELECT d.frn, f.name FROM data_issue d LEFT JOIN firm f ON f.frn = d.frn
             WHERE d.issue = 'network_self_reference' ORDER BY d.frn",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(summary)
}

/// `build_stat.is_demo`: 1 for the demo database (invented firms and
/// people), 0 for the real one. The API returns it so the front end can say so.
pub const STAT_IS_DEMO: &str = "is_demo";

pub fn set_demo_flag(conn: &Connection, is_demo: bool) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO build_stat (key, value) VALUES (?1, ?2)",
        params![STAT_IS_DEMO, is_demo],
    )?;
    Ok(())
}

/// Sets `firm.advice_focus` and `firm.advice_label` for seed firms from
/// their services (see [`advice_label`]). Network stubs have no services in
/// the seed, so both stay NULL.
pub fn apply_advice_focus(conn: &Connection) -> rusqlite::Result<()> {
    let firms: Vec<(String, Option<String>)> = conn
        .prepare(&format!(
            "SELECT f.frn, (SELECT json_group_array(s.service) FROM firm_service s WHERE s.frn = f.frn)
             FROM firm f WHERE f.source = '{SOURCE_SEED}'"
        ))?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut update =
        conn.prepare("UPDATE firm SET advice_focus = ?2, advice_label = ?3 WHERE frn = ?1")?;
    for (frn, services) in firms {
        let services: Vec<String> = services
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let label = advice_label(&services);
        let focus = if label == LABEL_PURE {
            FOCUS_PURE
        } else {
            FOCUS_MIXED
        };
        update.execute(params![frn, focus, label])?;
    }
    Ok(())
}

/// Integer if it parses as one, otherwise the original text (e.g. "11-50").
fn int_or_text(v: &Option<String>) -> SqlValue {
    match v {
        None => SqlValue::Null,
        Some(s) => s
            .parse::<i64>()
            .map(SqlValue::Integer)
            .unwrap_or_else(|_| SqlValue::Text(s.clone())),
    }
}

fn parse_f64(v: &Option<String>) -> Option<f64> {
    v.as_deref().and_then(|s| s.parse().ok())
}

#[cfg(test)]
mod tests;
