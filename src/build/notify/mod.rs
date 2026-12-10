//! Notifications: things worth telling sales about, rebuilt by every build
//! into the `notification` table.
//!
//! From comparing the latest two FCA Register snapshots (collect
//! --snapshot; nothing without two):
//! - adviser_left_customer: an adviser moved from an Obsidian customer to a
//!   firm that isn't one (a warm lead: they know Obsidian).
//! - adviser_joined_customer: an adviser moved to a customer from a firm
//!   that isn't one (a reference for their old firm).
//! - team_move: [`TEAM_MIN`]+ advisers moved from one firm to the same firm.
//! - customer_losing / customer_gaining: a customer lost or gained
//!   [`ADVISER_CHANGE_MIN`]+ advisers (left or moved out; joined or moved in).
//! - firm_left_network / firm_joined_network: from the networks' AR lists
//!   (current on one snapshot's list and not the other's), dated by the
//!   list's Termination / Effective Date. Joining a customer network is
//!   flagged. A firm that left one network and joined another between the
//!   same two snapshots is one firm_switched_network instead.
//! - new_firm: on the register in the latest snapshot only, authorised
//!   since the previous one.
//! - new_permission: a firm on both snapshots with a permission it didn't
//!   have.
//!
//! From the Obsidian list: signup_stalled (SIGNING_UP for
//! [`STALLED_DAYS`]+ days since first_signed_up) and customer_anniversary
//! (a customer's yearly anniversary within the check-in window, see
//! `serve::checkins`). From the events list
//! (`EVENTS_FILE`): event_nearby, with how many best prospects and
//! customers are within [`EVENT_MILES`].
//!
//! The first three name people: the server only shows them when adviser
//! moves are enabled (ADVISER_MOVES_ENABLED).

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

pub const ADVISER_LEFT_CUSTOMER: &str = "adviser_left_customer";
pub const ADVISER_JOINED_CUSTOMER: &str = "adviser_joined_customer";
pub const TEAM_MOVE: &str = "team_move";
pub const CUSTOMER_LOSING: &str = "customer_losing";
pub const CUSTOMER_GAINING: &str = "customer_gaining";
pub const FIRM_LEFT_NETWORK: &str = "firm_left_network";
pub const FIRM_JOINED_NETWORK: &str = "firm_joined_network";
pub const FIRM_SWITCHED_NETWORK: &str = "firm_switched_network";
pub const NEW_FIRM: &str = "new_firm";
pub const NEW_PERMISSION: &str = "new_permission";
pub const SIGNUP_STALLED: &str = "signup_stalled";
pub const CUSTOMER_ANNIVERSARY: &str = "customer_anniversary";
pub const EVENT_NEARBY: &str = "event_nearby";

/// Every type, in the order the page lists them.
pub const TYPES: [&str; 13] = [
    ADVISER_LEFT_CUSTOMER,
    ADVISER_JOINED_CUSTOMER,
    TEAM_MOVE,
    CUSTOMER_LOSING,
    CUSTOMER_GAINING,
    FIRM_LEFT_NETWORK,
    FIRM_JOINED_NETWORK,
    FIRM_SWITCHED_NETWORK,
    NEW_FIRM,
    NEW_PERMISSION,
    SIGNUP_STALLED,
    CUSTOMER_ANNIVERSARY,
    EVENT_NEARBY,
];

/// Types naming people: shown only with adviser moves enabled.
pub const PERSON_TYPES: [&str; 3] = [ADVISER_LEFT_CUSTOMER, ADVISER_JOINED_CUSTOMER, TEAM_MOVE];

pub const TEAM_MIN: i64 = 3;
pub const ADVISER_CHANGE_MIN: i64 = 3;
pub const STALLED_DAYS: i64 = 30;
pub const EVENT_MILES: f64 = 20.0;

/// `build_stat` keys: the snapshots compared (text dates).
pub const STAT_PREVIOUS: &str = "notify_previous_snapshot";
pub const STAT_LATEST: &str = "notify_latest_snapshot";
/// Where the events came from (file name), and how many.
pub const STAT_EVENTS_SOURCE: &str = "events_source";

pub const SOURCE_SAMPLE_EVENTS: &str = "Sample events list";

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// An event from the events list, placed from the postcode cache.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: String,
    /// ISO date.
    pub date: String,
    pub town: String,
    pub postcode: String,
    pub url: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub region: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct NotifySummary {
    /// The snapshots compared, if two.
    pub compared: Option<(String, String)>,
    pub by_type: Vec<(String, i64)>,
    pub events: usize,
    pub events_unplaced: usize,
}

impl std::fmt::Display for NotifySummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let total: i64 = self.by_type.iter().map(|(_, n)| n).sum();
        match &self.compared {
            Some((a, b)) => write!(f, "Notifications {total} ({a} vs {b} snapshots")?,
            None => write!(f, "Notifications {total} (no two FCA Register snapshots")?,
        }
        write!(
            f,
            "; events {}, not placed {})",
            self.events, self.events_unplaced
        )?;
        for (t, n) in &self.by_type {
            write!(f, "\n  {t} {n}")?;
        }
        Ok(())
    }
}

/// Read an events CSV (name, date, town, postcode, url optional). Rows
/// without a name or an ISO date are skipped with a warning.
pub fn read_events(path: &Path) -> Result<Vec<Event>> {
    let mut rdr = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_path(path)
        .map_err(|e| format!("reading {}: {e}", path.display()))?;
    let headers = rdr.headers()?.clone();
    let col = |name: &str| headers.iter().position(|h| h.eq_ignore_ascii_case(name));
    let (Some(n), Some(d), Some(t), Some(p)) =
        (col("name"), col("date"), col("town"), col("postcode"))
    else {
        return Err(format!(
            "{}: needs columns name, date, town, postcode (url optional)",
            path.display()
        )
        .into());
    };
    let u = col("url");
    let mut out = Vec::new();
    for rec in rdr.records() {
        let rec = rec?;
        let get = |i: usize| rec.get(i).unwrap_or("").to_string();
        let (name, date) = (get(n), get(d));
        if name.is_empty() || !crate::collect::store::is_snapshot_date(&date) {
            tracing::warn!("events: skipping a row without a name or an ISO date");
            continue;
        }
        out.push(Event {
            name,
            date,
            town: get(t),
            postcode: get(p).to_ascii_uppercase(),
            url: u.map(get).filter(|s| !s.is_empty()),
            latitude: None,
            longitude: None,
            region: None,
        });
    }
    Ok(out)
}

/// Place events from the postcode cache in `cache` (read only; no
/// network calls).
pub fn place_events(events: &mut [Event], cache: &Path) -> Result<()> {
    if !cache.exists() {
        return Ok(());
    }
    let conn = Connection::open_with_flags(cache, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let has: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'postcode_cache')",
        [],
        |r| r.get(0),
    )?;
    if !has {
        return Ok(());
    }
    for e in events.iter_mut() {
        let Some(pc) = super::geocode::normalise_postcode(&e.postcode) else {
            continue;
        };
        if let Some((lat, lon, region)) = conn
            .query_row(
                "SELECT latitude, longitude, COALESCE(region, country) FROM postcode_cache
                 WHERE postcode = ?1 AND latitude IS NOT NULL",
                [&pc],
                |r| Ok((r.get::<_, f64>(0)?, r.get::<_, f64>(1)?, r.get(2)?)),
            )
            .optional()?
        {
            e.postcode = pc;
            e.latitude = Some(lat);
            e.longitude = Some(lon);
            e.region = region;
        }
    }
    Ok(())
}

/// "Mock FCA data, Nov vs Dec snapshot" / "FCA Register, Nov vs Dec snapshot".
pub fn fca_source(is_mock: bool, previous: &str, latest: &str) -> String {
    format!(
        "{}, {} vs {} snapshot",
        if is_mock {
            "Mock FCA data"
        } else {
            "FCA Register"
        },
        month(previous),
        month(latest)
    )
}

fn month(date: &str) -> &'static str {
    const M: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    date.get(5..7)
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| M.get(m.wrapping_sub(1)))
        .copied()
        .unwrap_or("?")
}

/// "14 Jan" from an ISO date.
pub fn day_month(date: &str) -> String {
    let day = date
        .get(8..10)
        .and_then(|d| d.parse::<u32>().ok())
        .unwrap_or(0);
    format!("{day} {}", month(date))
}

/// "20 Nov 2026" from an ISO date.
pub fn long_date(date: &str) -> String {
    format!("{} {}", day_month(date), date.get(..4).unwrap_or(""))
}

fn stat(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT CAST(value AS TEXT) FROM build_stat WHERE key = ?1",
        [key],
        |r| r.get(0),
    )
    .optional()
}

fn set_stat(conn: &Connection, key: &str, value: impl rusqlite::ToSql) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO build_stat (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}

/// The latest two snapshot dates in firm_snapshot: (previous, latest).
pub fn latest_two(conn: &Connection) -> rusqlite::Result<Option<(String, String)>> {
    let dates: Vec<String> = conn
        .prepare("SELECT DISTINCT snapshot_date FROM firm_snapshot ORDER BY 1 DESC LIMIT 2")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(match dates.as_slice() {
        [latest, previous] => Some((previous.clone(), latest.clone())),
        _ => None,
    })
}

const CUSTOMER: &str =
    "EXISTS (SELECT 1 FROM obsidian_status o WHERE o.frn = {} AND o.status = 'CUSTOMER')";

fn is_customer(col: &str) -> String {
    CUSTOMER.replace("{}", col)
}

/// A notification to insert; region and network are looked up from the
/// firm unless given.
#[derive(Debug, Default)]
struct Note {
    kind: &'static str,
    date: String,
    firm_frn: Option<String>,
    other_frn: Option<String>,
    irn: Option<String>,
    title: String,
    detail: Option<String>,
    network_frn: Option<String>,
    region: Option<String>,
    event_id: Option<i64>,
    source: String,
}

// ---- links in titles and details ----
//
// While a note is made, a firm, person or event town is written as
// LINK_START, a kind ('f' firm FRN, 'p' person IRN, 'e' event id) and the
// id, LINK_SEP, the text, LINK_END. `insert` splits that into the plain
// text (title, detail) and JSON parts the page links
// ([{"text": "..."}, {"text": "Firm A", "frn": "123"}, ...]).
const LINK_START: char = '\u{1}';
const LINK_SEP: char = '\u{2}';
const LINK_END: char = '\u{3}';

fn link(kind: char, id: &str, text: &str) -> String {
    format!("{LINK_START}{kind}{id}{LINK_SEP}{text}{LINK_END}")
}

/// Plain text and its parts (None when nothing is linked).
pub fn split_links(marked: &str) -> (String, Option<serde_json::Value>) {
    use serde_json::{Value, json};
    let mut plain = String::new();
    let mut parts: Vec<Value> = Vec::new();
    let mut linked = false;
    let mut rest = marked;
    while let Some(i) = rest.find(LINK_START) {
        if i > 0 {
            parts.push(json!({ "text": &rest[..i] }));
            plain.push_str(&rest[..i]);
        }
        let after = &rest[i + LINK_START.len_utf8()..];
        let (Some(sep), Some(end)) = (after.find(LINK_SEP), after.find(LINK_END)) else {
            break;
        };
        let mut head = after[..sep].chars();
        let kind = head.next().unwrap_or('?');
        let id = head.as_str();
        let text = &after[sep + LINK_SEP.len_utf8()..end];
        let key = match kind {
            'f' => "frn",
            'p' => "irn",
            _ => "event",
        };
        let id_value = if kind == 'e' {
            id.parse::<i64>().map(Value::from).unwrap_or(Value::Null)
        } else {
            Value::from(id)
        };
        parts.push(json!({ "text": text, key: id_value }));
        plain.push_str(text);
        linked = true;
        rest = &after[end + LINK_END.len_utf8()..];
    }
    if !rest.is_empty() {
        parts.push(json!({ "text": rest }));
        plain.push_str(rest);
    }
    (plain, linked.then_some(Value::Array(parts)))
}

struct Names<'a> {
    conn: &'a Connection,
    cache: HashMap<String, String>,
}

impl Names<'_> {
    /// The firm's name (loaded, else as on a snapshot), else its FRN;
    /// a link to its page when it is loaded.
    fn of(&mut self, frn: &str) -> rusqlite::Result<String> {
        if let Some(n) = self.cache.get(frn) {
            return Ok(n.clone());
        }
        let (n, loaded): (Option<String>, bool) = self.conn.query_row(
            "SELECT COALESCE(
                     (SELECT name FROM firm WHERE frn = ?1),
                     (SELECT name FROM firm_snapshot WHERE frn = ?1 AND name IS NOT NULL
                      ORDER BY snapshot_date DESC LIMIT 1)),
                        EXISTS (SELECT 1 FROM firm WHERE frn = ?1)",
            [frn],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let n = n.unwrap_or_else(|| format!("FRN {frn}"));
        let n = if loaded { link('f', frn, &n) } else { n };
        self.cache.insert(frn.to_string(), n.clone());
        Ok(n)
    }

    /// A person's name (else their IRN), a link to their page when known.
    fn person(&self, irn: &str, name: Option<&str>) -> rusqlite::Result<String> {
        let text = name.map_or_else(|| format!("IRN {irn}"), str::to_string);
        let known: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM person WHERE irn = ?1)",
            [irn],
            |r| r.get(0),
        )?;
        Ok(if known { link('p', irn, &text) } else { text })
    }
}

/// Rebuild the notification table. `today` dates the account and event
/// notifications; `events` (placed) are stored in the event table.
pub fn detect(
    conn: &Connection,
    today: &str,
    events: &[Event],
    events_source: Option<&str>,
) -> Result<NotifySummary> {
    conn.execute("DELETE FROM notification", [])?;
    conn.execute("DELETE FROM event", [])?;
    let is_mock = stat(conn, super::register::STAT_IS_MOCK)?.as_deref() == Some("1");
    let mut notes: Vec<Note> = Vec::new();
    let mut names = Names {
        conn,
        cache: HashMap::new(),
    };
    let compared = latest_two(conn)?;
    if let Some((prev, latest)) = &compared {
        set_stat(conn, STAT_PREVIOUS, prev)?;
        set_stat(conn, STAT_LATEST, latest)?;
        let source = fca_source(is_mock, prev, latest);
        snapshot_changes(conn, &mut names, prev, latest, &source, &mut notes)?;
    }
    signup_stalled(conn, &mut names, today, &mut notes)?;
    customer_anniversaries(
        conn,
        &mut names,
        today,
        crate::serve::checkins::window_from_env(),
        &mut notes,
    )?;
    let mut s = NotifySummary {
        compared,
        ..Default::default()
    };
    if let Some(src) = events_source {
        set_stat(conn, STAT_EVENTS_SOURCE, src)?;
    }
    for e in events {
        s.events += 1;
        if e.latitude.is_none() {
            s.events_unplaced += 1;
        }
        conn.execute(
            "INSERT INTO event (name, date, town, postcode, url, latitude, longitude)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                e.name,
                e.date,
                e.town,
                e.postcode,
                e.url,
                e.latitude,
                e.longitude
            ],
        )?;
        let id = conn.last_insert_rowid();
        if e.date.as_str() < today || e.latitude.is_none() {
            continue; // past, or not placed: listed, not notified
        }
        let (prospects, customers) = event_counts(conn, id)?;
        let region = e.region.clone();
        notes.push(Note {
            kind: EVENT_NEARBY,
            date: today.to_string(),
            title: format!(
                "{}, {}, {}: {prospects} prospects, {customers} customers within {} miles",
                e.name,
                link('e', &id.to_string(), &e.town),
                day_month(&e.date),
                EVENT_MILES
            ),
            detail: Some(format!("{} {}", e.town, e.postcode)),
            region,
            event_id: Some(id),
            source: if events_source.is_some_and(|s| s.to_ascii_lowercase().contains("sample")) {
                SOURCE_SAMPLE_EVENTS.to_string()
            } else {
                "Events list".to_string()
            },
            ..Default::default()
        });
    }
    insert(conn, &notes)?;
    s.by_type = conn
        .prepare("SELECT type, COUNT(*) FROM notification GROUP BY type ORDER BY type")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(s)
}

/// Best prospects and customers within [`EVENT_MILES`] of event `id`,
/// counted as the list's filters count them.
pub fn event_counts(conn: &Connection, id: i64) -> rusqlite::Result<(i64, i64)> {
    use crate::serve::filters::{ProspectKind, event_sql};
    let near = event_sql();
    let prospects = conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM firm f WHERE {} AND {near}",
            ProspectKind::Best.sql()
        ),
        [id],
        |r| r.get(0),
    )?;
    let customers = conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM firm f WHERE {} AND {near}",
            is_customer("f.frn")
        ),
        [id],
        |r| r.get(0),
    )?;
    Ok((prospects, customers))
}

/// member, old network, new network, left on, joined on.
type Switch = (String, String, String, Option<String>, Option<String>);

/// irn, name, from, to, effective date.
type MovedRow = (String, Option<String>, String, String, Option<String>);

fn snapshot_changes(
    conn: &Connection,
    names: &mut Names,
    prev: &str,
    latest: &str,
    source: &str,
    notes: &mut Vec<Note>,
) -> Result<()> {
    // ---- people (movement holds this period's: built from the snapshots) ----
    let moved: Vec<MovedRow> = conn
        .prepare(
            "SELECT irn, name, from_frn, to_frn, effective_date FROM movement
             WHERE type = 'moved' AND from_frn IS NOT NULL AND to_frn IS NOT NULL
             ORDER BY effective_date, irn",
        )?
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let customers: std::collections::HashSet<String> = conn
        .prepare("SELECT frn FROM obsidian_status WHERE status = 'CUSTOMER'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut teams: std::collections::BTreeMap<(String, String), Vec<String>> = Default::default();
    for (irn, name, from, to, date) in &moved {
        let who = names.person(irn, name.as_deref())?;
        let date = date.clone().unwrap_or_else(|| latest.to_string());
        teams
            .entry((from.clone(), to.clone()))
            .or_default()
            .push(who.clone());
        let (fc, tc) = (customers.contains(from), customers.contains(to));
        if fc && !tc {
            notes.push(Note {
                kind: ADVISER_LEFT_CUSTOMER,
                date,
                firm_frn: Some(to.clone()),
                other_frn: Some(from.clone()),
                irn: Some(irn.clone()),
                title: format!(
                    "{who} left {} (Obsidian customer) for {}",
                    names.of(from)?,
                    names.of(to)?
                ),
                detail: Some("Warm lead: they know Obsidian from their last firm".into()),
                source: source.into(),
                ..Default::default()
            });
        } else if tc && !fc {
            notes.push(Note {
                kind: ADVISER_JOINED_CUSTOMER,
                date,
                firm_frn: Some(from.clone()),
                other_frn: Some(to.clone()),
                irn: Some(irn.clone()),
                title: format!(
                    "{who} joined {} (Obsidian customer) from {}",
                    names.of(to)?,
                    names.of(from)?
                ),
                detail: Some("Reference: ask them to introduce their old firm".into()),
                source: source.into(),
                ..Default::default()
            });
        }
    }
    for ((from, to), who) in &teams {
        if (who.len() as i64) < TEAM_MIN {
            continue;
        }
        notes.push(Note {
            kind: TEAM_MOVE,
            date: latest.to_string(),
            firm_frn: Some(to.clone()),
            other_frn: Some(from.clone()),
            title: format!(
                "{} advisers moved together from {} to {}",
                who.len(),
                names.of(from)?,
                names.of(to)?
            ),
            detail: Some(who.join(", ")),
            source: source.into(),
            ..Default::default()
        });
    }

    // ---- customers losing or gaining advisers ----
    let changes: Vec<(String, i64, i64)> = conn
        .prepare(&format!(
            "SELECT m.frn, m.left_firm + m.moved_out, m.joined + m.moved_in
             FROM firm_movement m WHERE {} ORDER BY m.frn",
            is_customer("m.frn")
        ))?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (frn, lost, gained) in changes {
        if lost >= ADVISER_CHANGE_MIN {
            notes.push(Note {
                kind: CUSTOMER_LOSING,
                date: latest.to_string(),
                firm_frn: Some(frn.clone()),
                title: format!(
                    "{} (Obsidian customer) lost {lost} advisers",
                    names.of(&frn)?
                ),
                detail: Some("Check in: fewer advisers may mean fewer seats".into()),
                source: source.into(),
                ..Default::default()
            });
        }
        if gained >= ADVISER_CHANGE_MIN {
            notes.push(Note {
                kind: CUSTOMER_GAINING,
                date: latest.to_string(),
                firm_frn: Some(frn.clone()),
                title: format!(
                    "{} (Obsidian customer) gained {gained} advisers",
                    names.of(&frn)?
                ),
                detail: Some("Upsell: new advisers may need seats".into()),
                source: source.into(),
                ..Default::default()
            });
        }
    }

    // ---- networks (AR lists; only networks with a list on both) ----
    let both_lists = "EXISTS (SELECT 1 FROM ar_snapshot x WHERE x.snapshot_date = ?2
                              AND x.network_frn = p.network_frn)";
    let left: Vec<(String, String, Option<String>)> = conn
        .prepare(&format!(
            "SELECT p.network_frn, p.member_frn, l.effective_to FROM ar_snapshot p
             LEFT JOIN ar_snapshot l ON l.snapshot_date = ?2
                  AND l.network_frn = p.network_frn AND l.member_frn = p.member_frn
             WHERE p.snapshot_date = ?1 AND p.is_current = 1 AND COALESCE(l.is_current, 0) = 0
               AND {both_lists}
               AND EXISTS (SELECT 1 FROM firm f WHERE f.frn = p.member_frn)
             ORDER BY 1, 2"
        ))?
        .query_map([prev, latest], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let joined: Vec<(String, String, Option<String>)> = conn
        .prepare(
            "SELECT l.network_frn, l.member_frn, l.effective_from FROM ar_snapshot l
             LEFT JOIN ar_snapshot p ON p.snapshot_date = ?1
                  AND p.network_frn = l.network_frn AND p.member_frn = l.member_frn
             WHERE l.snapshot_date = ?2 AND l.is_current = 1 AND COALESCE(p.is_current, 0) = 0
               AND EXISTS (SELECT 1 FROM ar_snapshot x WHERE x.snapshot_date = ?1
                           AND x.network_frn = l.network_frn)
               AND EXISTS (SELECT 1 FROM firm f WHERE f.frn = l.member_frn)
               -- a firm new to the register is a new_firm instead
               AND EXISTS (SELECT 1 FROM firm_snapshot s WHERE s.snapshot_date = ?1
                           AND s.frn = l.member_frn)
             ORDER BY 1, 2",
        )?
        .query_map([prev, latest], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    // A firm that left one network and joined another between the same
    // two snapshots: one firm_switched_network instead of both.
    let mut switched: Vec<Switch> = Vec::new();
    let mut left = left;
    let mut joined = joined;
    for (old, member, to) in std::mem::take(&mut left) {
        match joined
            .iter()
            .position(|(new, m, _)| *m == member && *new != old)
        {
            Some(i) => {
                let (new, _, from) = joined.remove(i);
                switched.push((member, old, new, to, from));
            }
            None => left.push((old, member, to)),
        }
    }
    for (member, old, new, to, from) in switched {
        let date = from.or(to).unwrap_or_else(|| latest.to_string());
        let customer_net = customers.contains(&new);
        notes.push(Note {
            kind: FIRM_SWITCHED_NETWORK,
            firm_frn: Some(member.clone()),
            other_frn: Some(old.clone()),
            network_frn: Some(new.clone()),
            title: format!(
                "{} switched from {} to {} ({})",
                names.of(&member)?,
                names.of(&old)?,
                names.of(&new)?,
                long_date(&date)
            ),
            detail: Some(if customer_net {
                "Moved to an Obsidian customer network: an easy introduction".into()
            } else {
                "Software may now follow the new network's choice".into()
            }),
            date,
            source: source.into(),
            ..Default::default()
        });
    }
    for (net, member, to) in left {
        notes.push(Note {
            kind: FIRM_LEFT_NETWORK,
            date: to.unwrap_or_else(|| latest.to_string()),
            firm_frn: Some(member.clone()),
            other_frn: Some(net.clone()),
            network_frn: Some(net.clone()),
            title: format!("{} left {}", names.of(&member)?, names.of(&net)?),
            detail: Some("Now choosing its own software".into()),
            source: source.into(),
            ..Default::default()
        });
    }
    for (net, member, from) in joined {
        let customer_net = customers.contains(&net);
        notes.push(Note {
            kind: FIRM_JOINED_NETWORK,
            date: from.unwrap_or_else(|| latest.to_string()),
            firm_frn: Some(member.clone()),
            other_frn: Some(net.clone()),
            network_frn: Some(net.clone()),
            title: format!(
                "{} joined {}{}",
                names.of(&member)?,
                names.of(&net)?,
                if customer_net {
                    " (Obsidian customer network)"
                } else {
                    ""
                }
            ),
            detail: Some(if customer_net {
                "Joined a customer network: an easy introduction".into()
            } else {
                "Software may now follow the network's choice".into()
            }),
            source: source.into(),
            ..Default::default()
        });
    }

    // ---- new firms ----
    let new: Vec<(String, Option<String>)> = conn
        .prepare(
            "SELECT l.frn, l.authorised_since FROM firm_snapshot l
             WHERE l.snapshot_date = ?2
               AND NOT EXISTS (SELECT 1 FROM firm_snapshot p WHERE p.snapshot_date = ?1 AND p.frn = l.frn)
               AND (l.authorised_since IS NULL OR l.authorised_since > ?1)
               AND EXISTS (SELECT 1 FROM firm f WHERE f.frn = l.frn)
             ORDER BY 1",
        )?
        .query_map([prev, latest], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (frn, since) in new {
        let net: Option<String> = conn
            .query_row(
                "SELECT network_frn FROM current_network_member WHERE member_frn = ?1
                 ORDER BY network_frn LIMIT 1",
                [&frn],
                |r| r.get(0),
            )
            .optional()?;
        let with = match &net {
            Some(n) => format!(", an appointed representative of {}", names.of(n)?),
            None => String::new(),
        };
        notes.push(Note {
            kind: NEW_FIRM,
            date: since.unwrap_or_else(|| latest.to_string()),
            firm_frn: Some(frn.clone()),
            title: format!("{} is newly authorised{with}", names.of(&frn)?),
            detail: Some("A new firm choosing its software".into()),
            source: source.into(),
            ..Default::default()
        });
    }

    // ---- new permissions (firms with permissions on both) ----
    let perms: Vec<(String, String)> = conn
        .prepare(
            "SELECT l.frn, GROUP_CONCAT(l.permission, '; ') FROM permission_snapshot l
             WHERE l.snapshot_date = ?2
               AND EXISTS (SELECT 1 FROM permission_snapshot a WHERE a.snapshot_date = ?1 AND a.frn = l.frn)
               AND NOT EXISTS (SELECT 1 FROM permission_snapshot p WHERE p.snapshot_date = ?1
                               AND p.frn = l.frn AND p.permission = l.permission)
               AND EXISTS (SELECT 1 FROM firm f WHERE f.frn = l.frn)
             GROUP BY l.frn ORDER BY l.frn",
        )?
        .query_map([prev, latest], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (frn, list) in perms {
        let n = list.split("; ").count();
        notes.push(Note {
            kind: NEW_PERMISSION,
            date: latest.to_string(),
            firm_frn: Some(frn.clone()),
            title: format!(
                "{} gained {}",
                names.of(&frn)?,
                if n == 1 {
                    "a new permission".to_string()
                } else {
                    format!("{n} new permissions")
                }
            ),
            detail: Some(list),
            source: source.into(),
            ..Default::default()
        });
    }
    Ok(())
}

/// "Metabase mock, fetched 10 Dec" (or "Metabase ..."), as the app labels
/// Obsidian numbers.
fn account_source(conn: &Connection) -> rusqlite::Result<String> {
    let name = match stat(conn, "onboarded_source")? {
        Some(s) if s.starts_with("mock") => "Metabase mock",
        Some(s) if s.starts_with("file") => "Metabase export",
        _ => "Metabase",
    };
    Ok(match stat(conn, "onboarded_fetched_at")? {
        Some(at) => format!("{name}, fetched {}", day_month(&at)),
        None => name.to_string(),
    })
}

/// Customers whose yearly anniversary is within `window` days of `today`.
fn customer_anniversaries(
    conn: &Connection,
    names: &mut Names,
    today: &str,
    window: i64,
    notes: &mut Vec<Note>,
) -> Result<()> {
    use crate::serve::checkins::{adoption, due_customers};
    let source = account_source(conn)?;
    for c in due_customers(conn, "1", &[], today, window)? {
        let a = &c.anniversary;
        notes.push(Note {
            kind: CUSTOMER_ANNIVERSARY,
            date: a.date.clone(),
            firm_frn: Some(c.frn.clone()),
            title: format!(
                "{}: {} year{} with Obsidian on {}",
                names.of(&c.frn)?,
                a.years,
                if a.years == 1 { "" } else { "s" },
                day_month(&a.date)
            ),
            detail: Some(format!(
                "Check-in due: {} on Obsidian, a customer for {} months",
                adoption(c.active_advisers, c.register_advisers),
                c.months
            )),
            source: source.clone(),
            ..Default::default()
        });
    }
    Ok(())
}

fn signup_stalled(
    conn: &Connection,
    names: &mut Names,
    today: &str,
    notes: &mut Vec<Note>,
) -> Result<()> {
    let source = account_source(conn)?;
    let rows: Vec<(String, String, i64)> = conn
        .prepare(
            "SELECT frn, first_signed_up,
                    CAST(julianday(?1) - julianday(first_signed_up) AS INTEGER)
             FROM obsidian_status
             WHERE status = 'SIGNING_UP' AND first_signed_up IS NOT NULL
               AND julianday(?1) - julianday(first_signed_up) >= ?2
             ORDER BY first_signed_up, frn",
        )?
        .query_map(params![today, STALLED_DAYS], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (frn, since, days) in rows {
        let stalled_on: String = conn.query_row(
            "SELECT date(?1, ?2)",
            params![since, format!("+{STALLED_DAYS} days")],
            |r| r.get(0),
        )?;
        notes.push(Note {
            kind: SIGNUP_STALLED,
            date: stalled_on,
            firm_frn: Some(frn.clone()),
            title: format!(
                "{} has been signing up for {days} days (since {})",
                names.of(&frn)?,
                day_month(&since)
            ),
            detail: Some("Stalled sign-up: offer help to finish onboarding".into()),
            source: source.clone(),
            ..Default::default()
        });
    }
    Ok(())
}

fn insert(conn: &Connection, notes: &[Note]) -> rusqlite::Result<()> {
    let mut ins = conn.prepare(
        "INSERT INTO notification (type, date, firm_frn, other_frn, irn, title, detail,
                                   region, network_frn, event_id, source, title_parts,
                                   detail_parts)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
                 COALESCE(?8, (SELECT region FROM firm WHERE frn = ?3)),
                 COALESCE(?9, (SELECT network_frn FROM current_network_member
                               WHERE member_frn = ?3 ORDER BY network_frn LIMIT 1)),
                 ?10, ?11, ?12, ?13)",
    )?;
    let mut sorted: Vec<&Note> = notes.iter().collect();
    sorted.sort_by(|a, b| {
        b.date.cmp(&a.date).then(
            TYPES
                .iter()
                .position(|t| *t == a.kind)
                .cmp(&TYPES.iter().position(|t| *t == b.kind)),
        )
    });
    for n in sorted {
        let (title, title_parts) = split_links(&n.title);
        let (detail, detail_parts) = match &n.detail {
            Some(d) => {
                let (plain, parts) = split_links(d);
                (Some(plain), parts)
            }
            None => (None, None),
        };
        let title_parts =
            title_parts.unwrap_or_else(|| serde_json::json!([{ "text": title.clone() }]));
        ins.execute(params![
            n.kind,
            n.date,
            n.firm_frn,
            n.other_frn,
            n.irn,
            title,
            detail,
            n.region,
            n.network_frn,
            n.event_id,
            n.source,
            title_parts.to_string(),
            detail_parts.map(|p| p.to_string()),
        ])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
