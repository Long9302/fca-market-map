//! Firm search: a trigram FTS5 index over normalised name, town and postcode,
//! built by `fca-map build` and queried by [`search`] (used by the `search`
//! dev command, and later by `serve`).

use std::cmp::Ordering;
use std::collections::HashMap;

use rusqlite::{Connection, params};

use crate::build::SOURCE_SEED_NETWORK;

/// Normalise text for both the index and queries: lowercase, `&` -> "and",
/// apostrophes dropped ("james's" -> "jamess"), other punctuation -> space,
/// spaces collapsed, and the word "ltd" -> "limited". "plc" is left as is.
pub fn normalise(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str(" and "),
            '\'' | '\u{2019}' | '`' => {}
            c if c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => out.push(' '),
        }
    }
    out.split_whitespace()
        .map(|w| if w == "ltd" { "limited" } else { w })
        .collect::<Vec<_>>()
        .join(" ")
}

const INDEX_SCHEMA: &str = "
DROP TABLE IF EXISTS firm_search;
CREATE VIRTUAL TABLE firm_search USING fts5(
    frn UNINDEXED,
    name,
    name_compact,
    town,
    postcode,
    postcode_compact,
    -- The firm's other current names (FCA Register), separated by a bar.
    other_names,
    tokenize = 'trigram'
);
";

/// frn, name, town, postcode, other names ("\u{1f}" between them)
type IndexRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Between other names in the index.
const NAME_SEP: &str = " | ";

/// (Re)build the search index from `firm` and its first `firm_contact` (the
/// Principal Place of Business, for firms loaded from the register).
/// Returns the number of firms indexed. Names and postcodes are also stored with spaces
/// removed, so "1fs" finds "1 FS Limited" and "ch40gx" finds "CH4 0GX".
pub fn build_index(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute_batch(INDEX_SCHEMA)?;
    let rows: Vec<IndexRow> = conn
        .prepare(
            "SELECT f.frn, f.name, c.town, f.postcode,
                    (SELECT group_concat(n.name, char(31)) FROM firm_name n
                     WHERE n.frn = f.frn AND n.effective_to IS NULL)
             FROM firm f LEFT JOIN firm_contact c
               ON c.rowid = (SELECT MIN(rowid) FROM firm_contact WHERE frn = f.frn)",
        )?
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut insert = conn.prepare(
        "INSERT INTO firm_search (frn, name, name_compact, town, postcode, postcode_compact,
                                  other_names)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for (frn, name, town, postcode, others) in &rows {
        let name = name.as_deref().map(normalise).unwrap_or_default();
        let mut other: Vec<String> = others
            .as_deref()
            .unwrap_or_default()
            .split('\u{1f}')
            .map(normalise)
            .filter(|n| !n.is_empty() && *n != name)
            .collect();
        other.sort();
        other.dedup();
        let postcode = postcode.as_deref().map(normalise).unwrap_or_default();
        insert.execute(params![
            frn,
            name,
            compact(&name),
            town.as_deref().map(normalise).unwrap_or_default(),
            postcode,
            compact(&postcode),
            other.join(NAME_SEP),
        ])?;
    }
    Ok(rows.len())
}

fn compact(s: &str) -> String {
    s.replace(' ', "")
}

/// Why a hit ranked where it did, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchKind {
    ExactFrn,
    ExactName,
    /// The query is the firm's postcode (spaces ignored).
    ExactPostcode,
    /// The query is the firm's whole town.
    ExactTown,
    /// Every query word starts a word of the name or town ("chester" in
    /// "Chester Financial" or "Chesterfield"), or the query starts the name
    /// with spaces removed ("1fs" for "1 FS Limited").
    WordStart,
    /// The query is one of the firm's other current names (FCA Register).
    OtherName,
    /// Matched inside a word ("chester" in "Winchester").
    Text,
}

impl MatchKind {
    /// Exact postcode and exact town share a tier.
    fn tier(self) -> u8 {
        match self {
            MatchKind::ExactFrn => 0,
            MatchKind::ExactName => 1,
            MatchKind::ExactPostcode | MatchKind::ExactTown | MatchKind::OtherName => 2,
            MatchKind::WordStart => 3,
            MatchKind::Text => 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub frn: String,
    pub name: Option<String>,
    pub status: Option<String>,
    pub firm_type: Option<String>,
    pub town: Option<String>,
    pub postcode: Option<String>,
    /// None for network stubs whose status isn't in the seed.
    pub is_active: Option<bool>,
    pub kind: MatchKind,
}

/// Status shown for network stubs: they're not in the seed, so their FCA
/// status isn't known yet.
pub const UNKNOWN_STATUS: &str = "Unknown (not in seed)";

/// How many candidates to rank before cutting to `limit`.
const CANDIDATES: usize = 2000;

/// Columns 0-6 and 11 feed [`SearchHit`], 7-10 and 12 are the indexed
/// (normalised) fields, 13 is the relevance score.
const SELECT: &str = "SELECT f.frn, f.name, f.status, f.type, c.town, f.postcode, f.is_active,
                             s.name, s.name_compact, s.town, s.postcode_compact, f.source,
                             s.other_names";

/// Search firms by exact FRN, postcode (with or without the space), part of a
/// name, or town.
///
/// Ranking: exact FRN; exact name; exact postcode or town; every query word
/// at the start of a word; anything else. Within each tier, by FTS
/// relevance. Queries under 3 characters (after
/// normalising) use a prefix match, since trigrams need 3.
pub fn search(conn: &Connection, query: &str, limit: usize) -> rusqlite::Result<Vec<SearchHit>> {
    let q = normalise(query);
    if q.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let q_compact = compact(&q);
    let frn_query = query.trim();
    let tokens: Vec<&str> = q.split(' ').collect();

    // frn -> (hit, relevance score; lower is better)
    let mut found: HashMap<String, (SearchHit, f64)> = HashMap::new();
    let mut add = |hit: SearchHit, score: f64| {
        found.entry(hit.frn.clone()).or_insert((hit, score));
    };

    // An FRN: digits, or a demo ID such as DEMO-F001 (any case).
    let looks_like_frn = frn_query.chars().all(|c| c.is_ascii_digit())
        || (frn_query.len() > 5 && frn_query[..5].eq_ignore_ascii_case("DEMO-"));
    if !frn_query.is_empty() && looks_like_frn {
        let sql = format!(
            "{SELECT}, 0.0 FROM firm f
             LEFT JOIN firm_contact c
               ON c.rowid = (SELECT MIN(rowid) FROM firm_contact WHERE frn = f.frn)
             LEFT JOIN firm_search s ON s.frn = f.frn
             WHERE f.frn = ?1 COLLATE NOCASE"
        );
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query([frn_query])?;
        while let Some(r) = rows.next()? {
            add(hit_from_row(r, MatchKind::ExactFrn)?, f64::MIN);
        }
    }

    let (sql, fts_query) = if q.chars().count() < 3 {
        // Too short for trigrams: prefix match on name, town or postcode.
        (
            format!(
                "{SELECT}, 0.0 FROM firm_search s
                 JOIN firm f ON f.frn = s.frn
                 LEFT JOIN firm_contact c
               ON c.rowid = (SELECT MIN(rowid) FROM firm_contact WHERE frn = f.frn)
                 WHERE (s.name LIKE ?1 || '%' OR s.town LIKE ?1 || '%'
                        OR s.postcode_compact LIKE ?2 || '%')
                   AND ?3 IS NOT NULL
                 ORDER BY s.name
                 LIMIT ?4"
            ),
            String::new(),
        )
    } else {
        // Every token of 3+ characters must appear somewhere (AND). If no
        // token is that long, match the whole query as one substring.
        let long: Vec<&str> = tokens
            .iter()
            .copied()
            .filter(|t| t.chars().count() >= 3)
            .collect();
        let fts_query = if long.is_empty() {
            format!("\"{q}\"")
        } else {
            long.iter()
                .map(|t| format!("\"{t}\""))
                .collect::<Vec<_>>()
                .join(" AND ")
        };
        (
            format!(
                "{SELECT}, bm25(firm_search) FROM firm_search s
                 JOIN firm f ON f.frn = s.frn
                 LEFT JOIN firm_contact c
               ON c.rowid = (SELECT MIN(rowid) FROM firm_contact WHERE frn = f.frn)
                 WHERE firm_search MATCH ?3
                 ORDER BY (s.name = ?1) DESC, (s.postcode_compact = ?2) DESC,
                          (s.town = ?1) DESC, bm25(firm_search)
                 LIMIT ?4"
            ),
            fts_query,
        )
    };
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(params![q, q_compact, fts_query, CANDIDATES as i64])?;
    while let Some(r) = rows.next()? {
        let idx = Indexed::from_row(r)?;
        // Short tokens weren't in the MATCH: require them as substrings.
        if !tokens.iter().all(|t| idx.contains(t)) {
            continue;
        }
        let score: f64 = r.get(13)?;
        add(
            hit_from_row(r, idx.classify(&q, &q_compact, &tokens))?,
            score,
        );
    }

    let mut hits: Vec<(SearchHit, f64)> = found.into_values().collect();
    hits.sort_by(|(a, sa), (b, sb)| {
        a.kind
            .tier()
            .cmp(&b.kind.tier())
            .then(sa.partial_cmp(sb).unwrap_or(Ordering::Equal))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.frn.cmp(&b.frn))
    });
    hits.truncate(limit);
    Ok(hits.into_iter().map(|(h, _)| h).collect())
}

/// A firm's normalised, indexed fields.
struct Indexed {
    name: String,
    name_compact: String,
    town: String,
    postcode_compact: String,
    other_names: String,
}

impl Indexed {
    fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let s = |i| -> rusqlite::Result<String> {
            Ok(r.get::<_, Option<String>>(i)?.unwrap_or_default())
        };
        Ok(Self {
            name: s(7)?,
            name_compact: s(8)?,
            town: s(9)?,
            postcode_compact: s(10)?,
            other_names: s(12)?,
        })
    }

    fn contains(&self, token: &str) -> bool {
        self.name.contains(token)
            || self.name_compact.contains(token)
            || self.town.contains(token)
            || self.postcode_compact.contains(token)
            || self.other_names.contains(token)
    }

    fn classify(&self, q: &str, q_compact: &str, tokens: &[&str]) -> MatchKind {
        if self.name == q {
            MatchKind::ExactName
        } else if !self.postcode_compact.is_empty() && self.postcode_compact == q_compact {
            MatchKind::ExactPostcode
        } else if !self.town.is_empty() && self.town == q {
            MatchKind::ExactTown
        } else if !self.other_names.is_empty() && self.other_names.split(NAME_SEP).any(|n| n == q) {
            MatchKind::OtherName
        } else if self.name_compact.starts_with(q_compact)
            || tokens.iter().all(|t| {
                self.name
                    .split(' ')
                    .chain(self.town.split(' '))
                    .any(|w| w.starts_with(t))
            })
        {
            MatchKind::WordStart
        } else {
            MatchKind::Text
        }
    }
}

fn hit_from_row(r: &rusqlite::Row<'_>, kind: MatchKind) -> rusqlite::Result<SearchHit> {
    Ok(SearchHit {
        frn: r.get(0)?,
        name: r.get(1)?,
        status: r.get::<_, Option<String>>(2)?.or_else(|| {
            // Network stubs aren't in the seed, so their status is unknown.
            let source: Option<String> = r.get(11).ok().flatten();
            (source.as_deref() == Some(SOURCE_SEED_NETWORK)).then(|| UNKNOWN_STATUS.to_string())
        }),
        firm_type: r.get(3)?,
        town: r.get(4)?,
        postcode: r.get(5)?,
        is_active: r.get(6)?,
        kind,
    })
}

#[cfg(test)]
mod tests;
