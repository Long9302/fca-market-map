//! Firm size by firm type, the same everywhere (list, sort, firm page,
//! prospects, map, export):
//! - a network: its member firms (current appointed representatives in the
//!   data), plus the advisers counted across those members when any are;
//! - any other firm: its advisers (`client_facing_count`), with the source
//!   saying how sure the count is. Null until the FCA Register gives one.

use serde::Serialize;
use serde_json::{Value, json};

use crate::build::register::CLIENT_FACING_WORKPLACE;

/// A network's member firms, over a row aliased `f`.
pub const MEMBERS_SQL: &str =
    "(SELECT COUNT(*) FROM current_network_member sm WHERE sm.network_frn = f.frn)";

/// Advisers counted across a network's members; NULL when none is counted.
pub const MEMBER_ADVISERS_SQL: &str = "(SELECT SUM(sf.client_facing_count)
     FROM current_network_member sm JOIN firm sf ON sf.frn = sm.member_frn
     WHERE sm.network_frn = f.frn)";

/// The size number: member firms for a network, advisers otherwise. Sorting
/// by size sorts by this. (Spelled out: [`MEMBERS_SQL`] inside.)
pub const SIZE_SQL: &str = "(CASE WHEN f.is_network = 1
     THEN (SELECT COUNT(*) FROM current_network_member sm WHERE sm.network_frn = f.frn)
     ELSE f.client_facing_count END)";

pub fn size_sql() -> &'static str {
    SIZE_SQL
}

/// The columns [`Size::read`] reads, in order, over a row aliased `f`.
/// How many columns [`size_columns`] selects.
pub const SIZE_COLUMNS: usize = 5;

pub fn size_columns() -> String {
    format!(
        "f.is_network, {MEMBERS_SQL}, {MEMBER_ADVISERS_SQL}, f.client_facing_count, \
         f.client_facing_source"
    )
}

/// Shown for a firm with no adviser count yet.
pub const AWAITING: &str = "Advisers: awaiting FCA Register";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Size {
    Network {
        members: i64,
        /// Advisers counted across the members; null when none is.
        member_advisers: Option<i64>,
        /// "12 member firms"
        text: String,
        /// "~340 advisers across members", or null.
        secondary: Option<String>,
    },
    Firm {
        advisers: Option<i64>,
        source: Option<String>,
        /// "unconfirmed" while the count comes from workplace location.
        source_label: Option<String>,
        /// "6 advisers" or [`AWAITING`].
        text: String,
    },
}

fn plural(n: i64, one: &str, many: &str) -> String {
    let word = if n == 1 { one } else { many };
    format!("{} {word}", group(n))
}

/// 12345 → "12,345".
pub fn group(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// A short label for how an adviser count was found: "unconfirmed" for
/// workplace-location counts; none for a confirmed source or none at all.
pub fn source_label(source: Option<&str>) -> Option<String> {
    match source {
        Some(CLIENT_FACING_WORKPLACE) => Some("unconfirmed".into()),
        Some(s) if s.contains("unconfirmed") => Some("unconfirmed".into()),
        _ => None,
    }
}

impl Size {
    pub fn new(
        is_network: bool,
        members: i64,
        member_advisers: Option<i64>,
        advisers: Option<i64>,
        source: Option<String>,
    ) -> Size {
        if is_network {
            Size::Network {
                members,
                member_advisers,
                text: plural(members, "member firm", "member firms"),
                secondary: member_advisers
                    .filter(|n| *n > 0)
                    .map(|n| format!("~{} across members", plural(n, "adviser", "advisers"))),
            }
        } else {
            let source = source.filter(|s| advisers.is_some() && s != "none");
            Size::Firm {
                advisers,
                source_label: source_label(source.as_deref()),
                text: match advisers {
                    Some(n) => plural(n, "adviser", "advisers"),
                    None => AWAITING.into(),
                },
                source,
            }
        }
    }

    /// From [`size_columns`] starting at column `at`.
    pub fn read(r: &rusqlite::Row, at: usize) -> rusqlite::Result<Size> {
        Ok(Size::new(
            r.get::<_, Option<bool>>(at)?.unwrap_or(false),
            r.get::<_, Option<i64>>(at + 1)?.unwrap_or(0),
            r.get(at + 2)?,
            r.get(at + 3)?,
            r.get(at + 4)?,
        ))
    }

    /// One line for exports and hovers: "12 member firms (~340 advisers
    /// across members)", "6 advisers (unconfirmed)".
    pub fn line(&self) -> String {
        match self {
            Size::Network {
                text, secondary, ..
            } => match secondary {
                Some(s) => format!("{text} ({s})"),
                None => text.clone(),
            },
            Size::Firm {
                text, source_label, ..
            } => match source_label {
                Some(l) => format!("{text} ({l})"),
                None => text.clone(),
            },
        }
    }

    /// The size number: members for a network, advisers otherwise.
    pub fn value(&self) -> Option<i64> {
        match self {
            Size::Network { members, .. } => Some(*members),
            Size::Firm { advisers, .. } => *advisers,
        }
    }

    pub fn json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(json!(null))
    }
}

/// An FCA permission in plain words: known ones mapped, others with the
/// bracketed qualifiers dropped.
pub fn plain_permission(name: &str) -> String {
    const KNOWN: [(&str, &str); 22] = [
        (
            "Advising on investments (except on Pension Transfers and Pension Opt Outs)",
            "Advising on investments",
        ),
        ("Advising on investments", "Advising on investments"),
        (
            "Advising on Pension Transfers and Pension Opt Outs",
            "Advising on pension transfers and opt-outs",
        ),
        (
            "Arranging (bringing about) deals in investments",
            "Arranging investment deals",
        ),
        (
            "Making arrangements with a view to transactions in investments",
            "Arranging investment transactions",
        ),
        (
            "Dealing in investments as agent",
            "Buying and selling investments for clients",
        ),
        (
            "Dealing in investments as principal",
            "Buying and selling investments on its own account",
        ),
        ("Managing investments", "Managing investments"),
        (
            "Agreeing to carry on a regulated activity",
            "Agreeing to carry out regulated work",
        ),
        (
            "Assisting in the administration and performance of a contract of insurance",
            "Helping with insurance claims and policies",
        ),
        (
            "Advising on regulated mortgage contracts",
            "Advising on mortgages",
        ),
        (
            "Arranging (bringing about) regulated mortgage contracts",
            "Arranging mortgages",
        ),
        (
            "Making arrangements with a view to regulated mortgage contracts",
            "Making mortgage arrangements",
        ),
        (
            "Advising on regulated mortgage contracts for the purposes of a home purchase plan",
            "Advising on home purchase plans",
        ),
        (
            "Safeguarding and administration of assets (without arranging)",
            "Looking after clients' investments",
        ),
        (
            "Arranging safeguarding and administration of assets",
            "Arranging custody of clients' investments",
        ),
        ("Credit broking", "Credit broking"),
        ("Debt counselling", "Debt counselling"),
        ("Debt adjusting", "Debt adjusting"),
        (
            "Advising on a home reversion plan",
            "Advising on home reversion plans",
        ),
        (
            "Arranging (bringing about) a home reversion plan",
            "Arranging home reversion plans",
        ),
        (
            "Establishing, operating or winding up a personal pension scheme",
            "Running personal pension schemes",
        ),
    ];
    let name = name.trim();
    if let Some((_, plain)) = KNOWN.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
        return (*plain).to_string();
    }
    // Drop "(...)" qualifiers and tidy the spaces.
    let mut out = String::new();
    let mut depth = 0;
    for ch in name.chars() {
        match ch {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() {
        name.to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_sql_uses_members_sql() {
        let squash = |s: &str| s.split_whitespace().collect::<String>();
        assert!(squash(SIZE_SQL).contains(&squash(MEMBERS_SQL)));
    }

    #[test]
    fn network_size_is_member_firms() {
        let s = Size::new(true, 801, Some(4321), None, None);
        assert_eq!(s.value(), Some(801));
        assert_eq!(
            s.line(),
            "801 member firms (~4,321 advisers across members)"
        );
        let s = Size::new(true, 1, None, Some(9), Some("x".into()));
        assert_eq!(s.line(), "1 member firm");
        let s = Size::new(true, 0, Some(0), None, None);
        assert_eq!(s.line(), "0 member firms");
    }

    #[test]
    fn firm_size_is_advisers_with_source() {
        let s = Size::new(
            false,
            0,
            None,
            Some(6),
            Some(CLIENT_FACING_WORKPLACE.into()),
        );
        assert_eq!(s.line(), "6 advisers (unconfirmed)");
        assert_eq!(s.value(), Some(6));
        let s = Size::new(false, 0, None, Some(1), Some("fca_roles".into()));
        assert_eq!(s.line(), "1 adviser");
        let s = Size::new(false, 0, None, None, Some("none".into()));
        assert_eq!(s.line(), AWAITING);
        assert_eq!(s.value(), None);
        assert_eq!(
            s.json(),
            json!({ "kind": "firm", "advisers": null, "source": null, "source_label": null,
                    "text": AWAITING })
        );
    }

    #[test]
    fn permissions_in_plain_words() {
        assert_eq!(
            plain_permission(
                "Advising on investments (except on Pension Transfers and Pension Opt Outs)"
            ),
            "Advising on investments"
        );
        assert_eq!(
            plain_permission("Advising on regulated mortgage contracts"),
            "Advising on mortgages"
        );
        assert_eq!(
            plain_permission("Bidding in emissions auctions (other)"),
            "Bidding in emissions auctions"
        );
        assert_eq!(group(1234567), "1,234,567");
    }
}
