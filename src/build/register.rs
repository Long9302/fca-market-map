//! `build --fca <raw store>`: load collected FCA Register replies on top of
//! the seed.
//!
//! From the replies: firm details (name, status, Companies House number,
//! authorised_since from "Status Effective Date"), every address with its
//! type (the Principal Place of Business first, and its postcode places the
//! firm on the map), names, permissions, network links from the AR lists
//! (current and previous, with dates), people and their links to firms.
//!
//! Client-facing: the register gives no roles yet, so a person whose
//! "Workplace Location 1" is a firm counts as client-facing there. That
//! guess is labelled `workplace_location (unconfirmed)` on every count.
//! A store collected from 127.0.0.1/localhost (the mock) sets
//! `build_stat.is_mock = 1`.
//!
//! Snapshots (`collect --snapshot`): the latest snapshot is the current
//! state, and every snapshot's firms, permissions, AR lists and roles go to
//! the snapshot tables so the latest two can be compared. Current ARs of a
//! loaded network that aren't in the seed (newly appointed or authorised
//! firms) are loaded too, from their register replies.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use super::geocode::{is_plausible_postcode, pick_postcode};
use super::people::COUNTED_FROM_ROLES;
use super::{Result, firm_type, is_active};
use crate::fca::{self, reply};

/// `firm.source` for a network stub whose details came from the register.
pub const SOURCE_FCA: &str = "fca_register";
/// `network_member.link_source` for links from a network's AR list.
pub const LINK_FCA_AR: &str = "fca_ar";
/// `firm.client_facing_source` for counts from Workplace Location 1.
pub const CLIENT_FACING_WORKPLACE: &str = "workplace_location (unconfirmed)";
/// `build_stat.is_mock`: 1 when the replies came from the local mock.
pub const STAT_IS_MOCK: &str = "is_mock";
/// `data_issue.issue` for an FRN the register doesn't know.
pub const ISSUE_NOT_ON_REGISTER: &str = "not_on_register";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct RegisterSummary {
    /// Where the replies came from, and whether that is the mock.
    pub source: String,
    pub is_mock: bool,
    pub replies: usize,
    pub firms_updated: usize,
    pub not_on_register: usize,
    /// Firm replies for FRNs not in the database (not loaded).
    pub firms_not_loaded: usize,
    pub contacts: usize,
    pub firms_with_contacts: usize,
    pub firms_placed_by_register: usize,
    pub names: usize,
    pub permissions: usize,
    /// Disciplinary history records (collect --extras only).
    pub disciplinary: usize,
    pub networks_with_ar: usize,
    pub links_current: usize,
    pub links_previous: usize,
    /// Current ARs on a list that aren't loaded firms (kept, not counted).
    pub links_current_not_loaded: usize,
    pub people: usize,
    pub people_two_plus_firms: usize,
    pub person_links: usize,
    pub client_facing_links: usize,
    /// Set by [`finish`].
    pub firms_with_client_facing_count: usize,
    /// Snapshot dates in the store (oldest first); the latest was loaded.
    pub snapshots: Vec<String>,
    /// Firms loaded from the register only: current ARs of a loaded
    /// network that aren't in the seed.
    pub firms_added: usize,
}

impl fmt::Display for RegisterSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "FCA Register replies: {} from {}{}",
            self.replies,
            self.source,
            if self.is_mock {
                " (MOCK: invented people and phone numbers)"
            } else {
                ""
            }
        )?;
        writeln!(
            f,
            "  firms updated {}, not on the register {}, replies for firms not loaded {}",
            self.firms_updated, self.not_on_register, self.firms_not_loaded
        )?;
        writeln!(
            f,
            "  addresses {} ({} firms, {} placed by their Principal Place of Business), names {}, permissions {}",
            self.contacts,
            self.firms_with_contacts,
            self.firms_placed_by_register,
            self.names,
            self.permissions
        )?;
        writeln!(
            f,
            "  networks with AR lists {}: current links {} (+{} to firms not loaded), previous {}",
            self.networks_with_ar,
            self.links_current,
            self.links_current_not_loaded,
            self.links_previous
        )?;
        if !self.snapshots.is_empty() {
            writeln!(
                f,
                "  snapshots {} (loaded the latest); firms added from AR lists {}",
                self.snapshots.join(", "),
                self.firms_added
            )?;
        }
        write!(
            f,
            "  people {} ({} at 2+ firms), person-firm links {}, client-facing links {}, \
             firms with a client-facing count {} ({CLIENT_FACING_WORKPLACE})",
            self.people,
            self.people_two_plus_firms,
            self.person_links,
            self.client_facing_links,
            self.firms_with_client_facing_count
        )
    }
}

/// The replies in a raw store, by endpoint.
#[derive(Debug, Default)]
struct Replies {
    firm: BTreeMap<String, String>,
    address: BTreeMap<String, String>,
    permissions: BTreeMap<String, String>,
    names: BTreeMap<String, String>,
    disciplinary: BTreeMap<String, String>,
    /// frn -> page number -> body.
    individuals: BTreeMap<String, BTreeMap<u32, String>>,
    ar: BTreeMap<String, BTreeMap<u32, String>>,
    person: BTreeMap<String, String>,
    fetched: HashMap<String, String>,
    bases: HashSet<String>,
    count: usize,
}

fn page_of(query: Option<&str>) -> u32 {
    query
        .into_iter()
        .flat_map(|q| q.split('&'))
        .find_map(|kv| kv.strip_prefix("pgnp="))
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

/// The 200 replies in `raw`: one snapshot's, or raw_response's.
fn read(raw: &Path, snapshot: Option<&str>) -> Result<Replies> {
    let conn = Connection::open_with_flags(raw, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("reading {}: {e}", raw.display()))?;
    let mut stmt = conn.prepare(match snapshot {
        Some(_) => {
            "SELECT url, COALESCE(body, ''), fetched_at FROM snapshot_response
             WHERE snapshot = ?1 AND status_code = 200 ORDER BY url"
        }
        None => {
            "SELECT url, COALESCE(body, ''), fetched_at FROM raw_response
             WHERE status_code = 200 AND ?1 IS NULL ORDER BY url"
        }
    })?;
    let rows = stmt.query_map([snapshot], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    let mut out = Replies::default();
    for row in rows {
        let (url, body, fetched_at) = row?;
        let Some(path) = reply::api_path(&url) else {
            continue;
        };
        out.bases.insert(url[..url.len() - path.len()].to_string());
        out.count += 1;
        let (path, query) = match path.split_once('?') {
            Some((p, q)) => (p.to_string(), Some(q.to_string())),
            None => (path, None),
        };
        let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
        match parts.as_slice() {
            ["Firm", frn] => {
                out.fetched.insert(frn.to_string(), fetched_at);
                out.firm.insert(frn.to_string(), body);
            }
            ["Firm", frn, "Address"] => {
                out.address.insert(frn.to_string(), body);
            }
            ["Firm", frn, "Permissions"] => {
                out.permissions.insert(frn.to_string(), body);
            }
            ["Firm", frn, "Names"] => {
                out.names.insert(frn.to_string(), body);
            }
            ["Firm", frn, "DisciplinaryHistory"] => {
                out.disciplinary.insert(frn.to_string(), body);
            }
            ["Firm", frn, "Individuals"] => {
                out.individuals
                    .entry(frn.to_string())
                    .or_default()
                    .insert(page_of(query.as_deref()), body);
            }
            ["Firm", frn, "AR"] => {
                out.ar
                    .entry(frn.to_string())
                    .or_default()
                    .insert(page_of(query.as_deref()), body);
            }
            ["Individuals", irn] => {
                out.person.insert(irn.to_string(), body);
            }
            _ => {} // the --extras endpoints: kept in the raw store only
        }
    }
    Ok(out)
}

/// Lower case, letters and digits only, single spaces: for matching a
/// Workplace Location firm name to a firm.
pub fn name_key(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn parsed(body: &str) -> Option<reply::Reply> {
    reply::parse(body)
}

/// Load the replies in `raw` into `conn` (built from the seed). Call
/// [`finish`] after the people have been counted.
pub fn apply(conn: &mut Connection, raw: &Path) -> Result<RegisterSummary> {
    let snapshots = crate::collect::store::snapshots(raw)
        .map_err(|e| format!("reading {}: {e}", raw.display()))?;
    let replies = read(raw, snapshots.last().map(String::as_str))?;
    let mut bases: Vec<&String> = replies.bases.iter().collect();
    bases.sort();
    let is_mock = !bases.is_empty()
        && bases
            .iter()
            .all(|b| fca::base_url(b).map(|u| fca::is_local(&u)).unwrap_or(false));
    let mut s = RegisterSummary {
        source: bases
            .iter()
            .map(|b| b.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        is_mock,
        replies: replies.count,
        snapshots: snapshots.clone(),
        ..Default::default()
    };

    let tx = conn.transaction()?;
    {
        // ---- firms only on the register: new current ARs of a network ----
        // (Only with two snapshots: collect --new-ars fetched just the ARs
        // that are new since the previous one.)
        if snapshots.len() >= 2 {
            s.firms_added = add_new_ars(&tx, &replies)?;
        }
        let loaded: HashMap<String, (Option<String>, bool)> = tx
            .prepare("SELECT frn, name, is_network FROM firm")?
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (r.get(1)?, r.get::<_, i64>(2)? == 1),
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut issue =
            tx.prepare("INSERT INTO data_issue (frn, issue, detail) VALUES (?1, ?2, ?3)")?;

        // ---- firm details ----
        let mut update = tx.prepare(&format!(
            "UPDATE firm SET name = COALESCE(?2, name), status = COALESCE(?3, status),
                 type = ?4, is_active = ?5, companies_house_number = ?6,
                 authorised_since = ?7, last_checked = ?8,
                 source = CASE WHEN source = '{}' THEN '{SOURCE_FCA}' ELSE source END
             WHERE frn = ?1",
            super::SOURCE_SEED_NETWORK
        ))?;
        let mut names_now: HashMap<String, String> = HashMap::new();
        let mut on_register: HashSet<String> = HashSet::new();
        for (frn, body) in &replies.firm {
            let Some((seed_name, is_network)) = loaded.get(frn) else {
                s.firms_not_loaded += 1;
                continue;
            };
            let Some(d) = parsed(body).as_ref().and_then(reply::firm_details) else {
                s.not_on_register += 1;
                issue.execute(params![
                    frn,
                    ISSUE_NOT_ON_REGISTER,
                    "Firm/{FRN}: no data (unknown FRN)"
                ])?;
                continue;
            };
            on_register.insert(frn.clone());
            let status: Option<String> = match &d.status {
                Some(st) => Some(st.clone()),
                None => tx
                    .query_row("SELECT status FROM firm WHERE frn = ?1", [frn], |r| {
                        r.get(0)
                    })
                    .optional()?
                    .flatten(),
            };
            update.execute(params![
                frn,
                d.name,
                d.status,
                firm_type(status.as_deref(), *is_network),
                status.as_deref().map(|st| is_active(Some(st))),
                d.companies_house_number,
                d.status_effective_date,
                replies.fetched.get(frn).map(|t| t.get(..10).unwrap_or(t)),
            ])?;
            s.firms_updated += 1;
            if let Some(n) = d.name.clone().or_else(|| seed_name.clone()) {
                names_now.insert(frn.clone(), n);
            }
        }

        // ---- addresses: Principal Place of Business first ----
        let mut del_contacts = tx.prepare("DELETE FROM firm_contact WHERE frn = ?1")?;
        let mut ins_contact = tx.prepare(
            "INSERT INTO firm_contact (frn, address_type, address_lines, town, postcode, phone,
                                       email, website, contact_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, NULL)",
        )?;
        let mut set_postcode = tx.prepare("UPDATE firm SET postcode = ?2 WHERE frn = ?1")?;
        for (frn, body) in &replies.address {
            if !on_register.contains(frn) {
                continue;
            }
            let mut list = parsed(body)
                .map(|r| reply::addresses(&r))
                .unwrap_or_default();
            if list.is_empty() {
                continue;
            }
            list.sort_by_key(|a| a.address_type.as_deref() != Some(reply::PRINCIPAL_PLACE));
            del_contacts.execute([frn])?;
            for a in &list {
                let lines = (!a.lines.is_empty()).then(|| a.lines.join(", "));
                ins_contact.execute(params![
                    frn,
                    a.address_type.as_deref().unwrap_or("unspecified"),
                    lines,
                    a.town,
                    a.postcode,
                    a.phone,
                    a.website,
                ])?;
                s.contacts += 1;
            }
            s.firms_with_contacts += 1;
            let principal = list
                .iter()
                .find(|a| a.address_type.as_deref() == Some(reply::PRINCIPAL_PLACE));
            if let Some(pc) = principal
                .and_then(|a| a.postcode.as_deref())
                // "AB1 2CD; EF3 4GH": the first valid one, as for the seed.
                .and_then(|pc| pick_postcode(pc).postcode)
                .filter(|pc| is_plausible_postcode(pc))
            {
                set_postcode.execute(params![frn, pc])?;
                s.firms_placed_by_register += 1;
            }
        }

        // ---- names: the registered name, then trading names ----
        let mut ins_name = tx.prepare(
            "INSERT INTO firm_name (frn, name, name_type, effective_from, effective_to)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for frn in &on_register {
            if let Some(n) = names_now.get(frn) {
                ins_name.execute(params![
                    frn,
                    n,
                    "Registered",
                    None::<String>,
                    None::<String>
                ])?;
                s.names += 1;
            }
            let Some(body) = replies.names.get(frn) else {
                continue;
            };
            for n in parsed(body).map(|r| reply::names(&r)).unwrap_or_default() {
                let kind = match (&n.status, n.current) {
                    (Some(st), true) => st.clone(),
                    (Some(st), false) => format!("Previous {}", st.to_lowercase()),
                    (None, true) => "Other".into(),
                    (None, false) => "Previous".into(),
                };
                ins_name.execute(params![frn, n.name, kind, n.effective_from, n.effective_to])?;
                s.names += 1;
            }
        }

        // ---- permissions ----
        let mut ins_perm = tx.prepare(
            "INSERT INTO firm_permission (frn, permission, status, effective_from, detail)
             VALUES (?1, ?2, NULL, NULL, ?3)",
        )?;
        for (frn, body) in &replies.permissions {
            if !on_register.contains(frn) {
                continue;
            }
            for p in parsed(body)
                .map(|r| reply::permissions(&r))
                .unwrap_or_default()
            {
                let detail = serde_json::json!({
                    "customer_types": p.customer_types,
                    "investment_types": p.investment_types,
                    "other": p.other,
                });
                ins_perm.execute(params![frn, p.name, detail.to_string()])?;
                s.permissions += 1;
            }
        }

        // ---- disciplinary history (only with collect --extras) ----
        let mut ins_disc =
            tx.prepare("INSERT INTO firm_disciplinary (frn, detail) VALUES (?1, ?2)")?;
        for (frn, body) in &replies.disciplinary {
            if !on_register.contains(frn) {
                continue;
            }
            for rec in parsed(body)
                .map(|r| r.records().to_vec())
                .unwrap_or_default()
            {
                if !reply::is_blank(&rec) {
                    ins_disc.execute(params![frn, rec.to_string()])?;
                    s.disciplinary += 1;
                }
            }
        }
        tx.execute(
            "INSERT OR REPLACE INTO build_stat (key, value) VALUES ('disciplinary_collected', ?1)",
            [i64::try_from(replies.disciplinary.len()).unwrap_or(i64::MAX)],
        )?;

        // ---- network links from the AR lists ----
        let mut del_network = tx.prepare("DELETE FROM network_member WHERE network_frn = ?1")?;
        let mut del_other = tx.prepare(&format!(
            "DELETE FROM network_member WHERE member_frn = ?1 AND link_source <> '{LINK_FCA_AR}'"
        ))?;
        let mut ins_link = tx.prepare(&format!(
            "INSERT OR IGNORE INTO network_member (network_frn, member_frn, status, effective_from,
                                                   effective_to, member_name, link_source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '{LINK_FCA_AR}')"
        ))?;
        let mut set_network_name = tx.prepare(
            "UPDATE firm SET network_name = (SELECT name FROM firm WHERE frn = ?1) WHERE frn = ?2",
        )?;
        for (net, pages) in &replies.ar {
            if !loaded.contains_key(net) {
                continue;
            }
            let reps: Vec<reply::AppointedRep> = pages
                .values()
                .filter_map(|b| parsed(b))
                .flat_map(|r| reply::appointed_reps(&r))
                .collect();
            s.networks_with_ar += 1;
            del_network.execute([net])?;
            // Current links first, so a firm both current and previous on
            // one list keeps its current link.
            let (current, previous): (Vec<_>, Vec<_>) = reps.into_iter().partition(|a| a.current);
            for a in current.iter().chain(&previous) {
                if a.current {
                    del_other.execute([&a.frn])?;
                }
                let n = ins_link.execute(params![
                    net,
                    a.frn,
                    if a.current { "Current" } else { "Previous" },
                    a.effective_from,
                    if a.current {
                        None
                    } else {
                        a.effective_to.clone()
                    },
                    a.name,
                ])?;
                if n == 0 {
                    continue;
                }
                match (a.current, loaded.contains_key(&a.frn)) {
                    (true, true) => {
                        s.links_current += 1;
                        set_network_name.execute(params![net, a.frn])?;
                    }
                    (true, false) => s.links_current_not_loaded += 1,
                    (false, _) => s.links_previous += 1,
                }
            }
        }

        // ---- people and their firms ----
        let mut people: BTreeMap<String, reply::Individual> = BTreeMap::new();
        for (irn, body) in &replies.person {
            if let Some(p) = parsed(body).as_ref().and_then(reply::individual) {
                people.insert(irn.clone(), p);
            }
        }
        let mut listed: BTreeMap<String, reply::ListedPerson> = BTreeMap::new();
        let mut links: Vec<(String, reply::ListedPerson)> = Vec::new();
        for (frn, pages) in &replies.individuals {
            if !on_register.contains(frn) {
                continue;
            }
            let mut here = HashSet::new();
            for body in pages.values() {
                for p in parsed(body)
                    .map(|r| reply::individuals(&r))
                    .unwrap_or_default()
                {
                    if here.insert(p.irn.clone()) {
                        listed.entry(p.irn.clone()).or_insert_with(|| p.clone());
                        links.push((frn.clone(), p));
                    }
                }
            }
        }
        let mut ins_person = tx.prepare(
            "INSERT OR IGNORE INTO person (irn, name, status, workplace_firm, workplace_location)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for (irn, l) in &listed {
            let d = people.get(irn);
            ins_person.execute(params![
                irn,
                d.and_then(|d| d.full_name.clone())
                    .or_else(|| l.name.clone()),
                d.and_then(|d| d.status.clone())
                    .or_else(|| l.status.clone()),
                d.and_then(|d| d.workplace_firm.clone()),
                d.and_then(|d| d.workplace_location.clone()),
            ])?;
            s.people += 1;
        }
        let mut ins_role = tx.prepare(
            "INSERT INTO person_role (irn, frn, role, is_client_facing, status, effective_from,
                                      effective_to)
             VALUES (?1, ?2, NULL, ?3, ?4, NULL, NULL)",
        )?;
        let mut firms_per_person: HashMap<&str, usize> = HashMap::new();
        for (frn, p) in &links {
            let works_here = people
                .get(&p.irn)
                .and_then(|d| d.workplace_firm.as_deref())
                .zip(names_now.get(frn))
                .is_some_and(|(w, n)| name_key(w) == name_key(n));
            ins_role.execute(params![p.irn, frn, works_here, p.status])?;
            s.person_links += 1;
            s.client_facing_links += usize::from(works_here);
            *firms_per_person.entry(p.irn.as_str()).or_default() += 1;
        }
        s.people_two_plus_firms = firms_per_person.values().filter(|n| **n >= 2).count();

        tx.execute(
            "INSERT OR REPLACE INTO build_stat (key, value) VALUES (?1, ?2)",
            params![STAT_IS_MOCK, is_mock],
        )?;
    }
    tx.commit()?;
    Ok(s)
}

/// Load, as firms, current ARs of a loaded network that have register
/// details but aren't in the database (not in the seed): newly appointed or
/// newly authorised firms. Returns how many.
fn add_new_ars(tx: &rusqlite::Transaction, replies: &Replies) -> Result<usize> {
    let known: HashSet<String> = tx
        .prepare("SELECT frn FROM firm")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut ins = tx.prepare(&format!(
        "INSERT INTO firm (frn, name, status, type, is_network, is_active, authorised_since,
                           network_name, source)
         VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, (SELECT name FROM firm WHERE frn = ?7), '{SOURCE_FCA}')"
    ))?;
    let mut added = 0;
    for (net, pages) in &replies.ar {
        if !known.contains(net) {
            continue;
        }
        for a in pages
            .values()
            .filter_map(|b| parsed(b))
            .flat_map(|r| reply::appointed_reps(&r))
            .filter(|a| a.current)
        {
            if known.contains(&a.frn) {
                continue;
            }
            let Some(d) = replies
                .firm
                .get(&a.frn)
                .and_then(|b| parsed(b))
                .as_ref()
                .and_then(reply::firm_details)
            else {
                continue;
            };
            let n = ins.execute(params![
                a.frn,
                d.name.or(a.name.clone()),
                d.status,
                firm_type(d.status.as_deref(), false),
                d.status.as_deref().map(|st| is_active(Some(st))),
                d.status_effective_date,
                net,
            ]);
            match n {
                Ok(_) => added += 1,
                // On two lists: added once.
                Err(rusqlite::Error::SqliteFailure(e, _))
                    if e.code == rusqlite::ErrorCode::ConstraintViolation => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(added)
}

/// A firm on a snapshot: name, status, authorised since.
pub type SnapshotFirm = (Option<String>, Option<String>, Option<String>);
/// An AR list row: network, member, current, effective from, effective to.
pub type SnapshotAr = (String, String, bool, Option<String>, Option<String>);

/// One snapshot's facts, for comparing snapshots.
#[derive(Debug, Default)]
pub struct SnapshotFacts {
    /// FRN -> (name, status, authorised since) for firms on the register.
    pub firms: BTreeMap<String, SnapshotFirm>,
    pub permissions: Vec<(String, String)>,
    /// (network, member, current, effective from, effective to).
    pub ar: Vec<SnapshotAr>,
    pub roles: Vec<super::people::SnapshotRole>,
}

fn facts(replies: &Replies) -> SnapshotFacts {
    let mut f = SnapshotFacts::default();
    for (frn, body) in &replies.firm {
        if let Some(d) = parsed(body).as_ref().and_then(reply::firm_details) {
            f.firms
                .insert(frn.clone(), (d.name, d.status, d.status_effective_date));
        }
    }
    for (frn, body) in &replies.permissions {
        if f.firms.contains_key(frn) {
            for p in parsed(body)
                .map(|r| reply::permissions(&r))
                .unwrap_or_default()
            {
                f.permissions.push((frn.clone(), p.name));
            }
        }
    }
    for (net, pages) in &replies.ar {
        for a in pages
            .values()
            .filter_map(|b| parsed(b))
            .flat_map(|r| reply::appointed_reps(&r))
        {
            f.ar.push((
                net.clone(),
                a.frn,
                a.current,
                a.effective_from,
                a.effective_to,
            ));
        }
    }
    let people: HashMap<String, reply::Individual> = replies
        .person
        .iter()
        .filter_map(|(irn, b)| Some((irn.clone(), parsed(b).as_ref().and_then(reply::individual)?)))
        .collect();
    for (frn, pages) in &replies.individuals {
        let Some((Some(name), _, _)) = f.firms.get(frn) else {
            continue;
        };
        let mut here = HashSet::new();
        for body in pages.values() {
            for p in parsed(body)
                .map(|r| reply::individuals(&r))
                .unwrap_or_default()
            {
                if !here.insert(p.irn.clone()) {
                    continue;
                }
                let works_here = people
                    .get(&p.irn)
                    .and_then(|d| d.workplace_firm.as_deref())
                    .is_some_and(|w| name_key(w) == name_key(name));
                f.roles.push(super::people::SnapshotRole {
                    irn: p.irn,
                    frn: frn.clone(),
                    role: None,
                    is_client_facing: works_here,
                    status: p.status,
                });
            }
        }
    }
    f.roles.sort();
    f.roles.dedup();
    f
}

/// Every snapshot in `raw` into the snapshot tables (firm_snapshot,
/// permission_snapshot, ar_snapshot); returns each snapshot's roles, oldest
/// first, for the role snapshots.
pub fn load_snapshots(
    conn: &Connection,
    raw: &Path,
    dates: &[String],
) -> Result<Vec<(String, Vec<super::people::SnapshotRole>)>> {
    let mut out = Vec::new();
    for date in dates {
        let f = facts(&read(raw, Some(date))?);
        let mut ins_firm = conn.prepare(
            "INSERT INTO firm_snapshot (snapshot_date, frn, name, status, authorised_since)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for (frn, (name, status, since)) in &f.firms {
            ins_firm.execute(params![date, frn, name, status, since])?;
        }
        let mut ins_perm = conn.prepare(
            "INSERT OR IGNORE INTO permission_snapshot (snapshot_date, frn, permission)
             VALUES (?1, ?2, ?3)",
        )?;
        for (frn, p) in &f.permissions {
            ins_perm.execute(params![date, frn, p])?;
        }
        // A member current and previous on one list: current wins.
        let mut ins_ar = conn.prepare(
            "INSERT INTO ar_snapshot (snapshot_date, network_frn, member_frn, is_current,
                                      effective_from, effective_to)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT DO UPDATE SET is_current = MAX(is_current, excluded.is_current)",
        )?;
        for (net, member, current, from, to) in &f.ar {
            ins_ar.execute(params![date, net, member, current, from, to])?;
        }
        out.push((date.clone(), f.roles));
    }
    Ok(out)
}

/// After the people are counted: label the counts as Workplace Location
/// guesses, and record how many firms have one.
pub fn finish(conn: &Connection, s: &mut RegisterSummary) -> rusqlite::Result<()> {
    conn.execute(
        &format!(
            "UPDATE firm SET client_facing_source = '{CLIENT_FACING_WORKPLACE}'
             WHERE client_facing_source = '{COUNTED_FROM_ROLES}'"
        ),
        [],
    )?;
    s.firms_with_client_facing_count = conn.query_row(
        "SELECT COUNT(*) FROM firm WHERE client_facing_count IS NOT NULL",
        [],
        |r| r.get::<_, i64>(0),
    )? as usize;
    Ok(())
}
