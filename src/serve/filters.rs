//! Filters shared by search, map, overview and export: parsed once from the
//! query string and turned into one SQL condition, so every endpoint selects
//! exactly the same firms for the same filters.

use rusqlite::types::Value;

use super::people::ADVISER_BANDS;
use crate::build::SOURCE_SEED_NETWORK;
use crate::search::UNKNOWN_STATUS;

/// Services kept in the database and CSV exports but never shown in the
/// app (the seed's catch-all "Other"): not a Service filter option or count,
/// and ignored in a link's service=. The front end hides them too
/// (web/src/text.ts HIDDEN_SERVICES).
pub const HIDDEN_SERVICES: [&str; 1] = ["OTHER"];

pub fn is_hidden_service(code: &str) -> bool {
    HIDDEN_SERVICES
        .iter()
        .any(|h| h.eq_ignore_ascii_case(code.trim()))
}

/// Query keys accepted as filters. `q` is also allowed (search only).
pub const FILTER_KEYS: [&str; 12] = [
    "network",
    "region",
    "type",
    "service",
    "business",
    "has_location",
    "advisers",
    "prospects",
    "network_change",
    "obsidian",
    "near",
    "event",
];

pub use super::obsidian::ProspectKind;

/// Best prospects: at least this many advisers, once adviser data exists.
pub const PROSPECT_MIN: i64 = 2;

/// True once any firm has an FCA client-facing (adviser) count.
pub const HAS_ADVISER_DATA_SQL: &str =
    "EXISTS (SELECT 1 FROM firm a WHERE a.client_facing_count IS NOT NULL)";

/// A size band ("1", "2-5", "6-10", "11-50", "50+"; an en dash also works)
/// as its inclusive range.
fn band_range(value: &str) -> Option<(i64, i64)> {
    ADVISER_BANDS
        .iter()
        .find(|b| b.0.replace('–', "-") == value.replace('–', "-"))
        .map(|b| (b.1, b.2))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filters {
    /// Network FRNs: firms that are members of any of these networks (the
    /// network firms themselves are not members). Repeat the key or separate
    /// FRNs with commas.
    pub network: Vec<String>,
    pub region: Vec<String>,
    pub firm_type: Vec<String>,
    pub service: Vec<String>,
    /// Advice focus: "pure" (Pure advice) or "mixed" (Advice + other services).
    pub business: Vec<String>,
    pub has_location: Option<bool>,
    /// Adviser size bands (FCA client-facing count), e.g. "2-5".
    pub advisers: Vec<String>,
    /// Only one prospect list: best, win back or expand.
    pub prospects: Option<ProspectKind>,
    /// Network changes from the AR lists: "joined_6m" or "left_12m".
    pub network_change: Vec<String>,
    /// Obsidian status values: customer, signing_up, former, none.
    pub obsidian: Vec<String>,
    /// A firm's FRN: placed firms within 10 miles of it.
    pub near: Option<String>,
    /// An event's id: placed firms within 20 miles of it.
    pub event: Option<i64>,
}

/// Placed firms (`f`) within [`crate::build::notify::EVENT_MILES`] of the
/// event whose id is the one parameter.
pub fn event_sql() -> String {
    super::obsidian::radius_sql(
        "event c WHERE c.event_id = ?",
        crate::build::notify::EVENT_MILES,
    )
}

/// The status shown for a firm: its seed status, or "Unknown (not in seed)"
/// for network stubs (same rule as search). Uses alias `f`.
pub fn status_label_sql() -> String {
    format!(
        "COALESCE(f.status, CASE WHEN f.source = '{SOURCE_SEED_NETWORK}' THEN '{UNKNOWN_STATUS}' END)"
    )
}

/// Parsed query: the optional search text and the filters.
#[derive(Debug, Default)]
pub struct ApiQuery {
    pub q: Option<String>,
    pub filters: Filters,
}

/// Parse `key=value` pairs (keys may repeat). Empty values are ignored.
/// Unknown keys are an error, so a typo doesn't silently return everything.
pub fn parse(pairs: &[(String, String)]) -> Result<ApiQuery, String> {
    let mut out = ApiQuery::default();
    let f = &mut out.filters;
    for (key, value) in pairs {
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "q" => out.q = Some(value.to_string()),
            "network" => {
                for frn in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    // FRNs are digits; demo IDs are like DEMO-N001.
                    let demo_id = frn.len() > 5
                        && frn[..5].eq_ignore_ascii_case("DEMO-")
                        && frn[5..].chars().all(|c| c.is_ascii_alphanumeric());
                    if !(frn.chars().all(|c| c.is_ascii_digit()) || demo_id) {
                        return Err(format!("network must be FRNs, got {frn:?}"));
                    }
                    f.network.push(frn.to_string());
                }
            }
            "region" => f.region.push(value.to_string()),
            "type" => f.firm_type.push(value.to_string()),
            // The regulatory status filter was dropped; old links still work.
            "status" => {}
            // Hidden services (Other) aren't offered: old links' service=OTHER
            // is ignored.
            "service" if is_hidden_service(value) => {}
            "service" => f.service.push(value.to_string()),
            "business" => match value {
                "pure" | "mixed" => f.business.push(value.to_string()),
                _ => return Err(format!("business must be pure or mixed, got {value:?}")),
            },
            // Closed firms aren't loaded any more; old links still work.
            "active_only" => {}
            "has_location" => f.has_location = Some(parse_bool(key, value)?),
            // The seed's headcount isn't used any more; old links still work.
            "headcount" => {}
            // An earlier name for `business`; old links are ignored.
            "focus" => {}
            "advisers" => {
                for band in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if band_range(band).is_none() {
                        return Err(format!(
                            "{key} must be a size band (1, 2-5, 6-10, 11-50, 50+), got {band:?}"
                        ));
                    }
                    f.advisers.push(band.replace('–', "-"));
                }
            }
            // "advisers" and "headcount" are from old links (one rule now).
            "prospects" => f.prospects = ProspectKind::parse(value)?,
            "obsidian" => {
                for v in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if super::obsidian::status_of(v).is_none() {
                        return Err(format!(
                            "obsidian must be customer, signing_up, former or none, got {v:?}"
                        ));
                    }
                    f.obsidian.push(v.to_ascii_lowercase());
                }
            }
            "near" => {
                let ok = !value.is_empty()
                    && value.len() <= 20
                    && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
                if !ok {
                    return Err(format!("near must be a firm's FRN, got {value:?}"));
                }
                f.near = Some(value.to_string());
            }
            "event" => match value.parse::<i64>() {
                Ok(id) if id > 0 => f.event = Some(id),
                _ => return Err(format!("event must be an event's id, got {value:?}")),
            },
            "network_change" => {
                if !super::changes::is_value(value) {
                    return Err(format!(
                        "network_change must be {} or {}, got {value:?}",
                        super::changes::JOINED,
                        super::changes::LEFT
                    ));
                }
                f.network_change.push(value.to_string());
            }
            other => {
                return Err(format!(
                    "unknown parameter {other:?}; filters are {}",
                    FILTER_KEYS.join(", ")
                ));
            }
        }
    }
    Ok(out)
}

fn parse_bool(key: &str, value: &str) -> Result<bool, String> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" => Ok(true),
        "0" | "false" | "no" => Ok(false),
        _ => Err(format!("{key} must be true or false, got {value:?}")),
    }
}

/// A list filter that /api/filters counts options for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facet {
    Network,
    Region,
    Type,
    Service,
    Business,
    Obsidian,
}

impl Facet {
    pub const ALL: [Facet; 6] = [
        Facet::Network,
        Facet::Region,
        Facet::Type,
        Facet::Service,
        Facet::Business,
        Facet::Obsidian,
    ];

    /// The query key (also the key in the counts JSON).
    pub fn key(self) -> &'static str {
        match self {
            Facet::Network => "network",
            Facet::Region => "region",
            Facet::Type => "type",
            Facet::Service => "service",
            Facet::Business => "business",
            Facet::Obsidian => "obsidian",
        }
    }
}

impl Filters {
    /// These filters with `facet`'s own selection cleared. Counting a facet's
    /// options against this gives, for each option, the number of firms the
    /// results would hold with that option selected (and nothing else from
    /// the same facet).
    pub fn without(&self, facet: Facet) -> Filters {
        let mut f = self.clone();
        match facet {
            Facet::Network => f.network.clear(),
            Facet::Region => f.region.clear(),
            Facet::Type => f.firm_type.clear(),
            Facet::Service => f.service.clear(),
            Facet::Business => f.business.clear(),
            Facet::Obsidian => f.obsidian.clear(),
        }
        f
    }

    /// A condition on `firm f` (always valid SQL, "1 = 1" for no filters)
    /// and its positional parameters, in order.
    pub fn sql(&self) -> (String, Vec<Value>) {
        let mut conds = vec!["1 = 1".to_string()];
        let mut params: Vec<Value> = Vec::new();
        let mut list = |conds: &mut Vec<String>, template: &str, values: &[String]| {
            if values.is_empty() {
                return;
            }
            let marks = vec!["?"; values.len()].join(", ");
            conds.push(template.replace("{}", &marks));
            params.extend(values.iter().cloned().map(Value::Text));
        };
        list(
            &mut conds,
            "f.frn IN (SELECT member_frn FROM current_network_member WHERE network_frn IN ({}))",
            &self.network,
        );
        list(&mut conds, "f.region IN ({})", &self.region);
        list(&mut conds, "f.type IN ({})", &self.firm_type);
        list(&mut conds, "f.advice_focus IN ({})", &self.business);
        list(
            &mut conds,
            "EXISTS (SELECT 1 FROM firm_service s WHERE s.frn = f.frn AND s.service IN ({}))",
            &self.service,
        );
        if let Some(placed) = self.has_location {
            conds.push(format!("f.has_location = {}", i64::from(placed)));
        }
        if !self.advisers.is_empty() {
            let ranges: Vec<String> = self
                .advisers
                .iter()
                .filter_map(|b| band_range(b))
                .map(|(lo, hi)| format!("f.client_facing_count BETWEEN {lo} AND {hi}"))
                .collect();
            conds.push(format!("({})", ranges.join(" OR ")));
        }
        if let Some(kind) = self.prospects {
            conds.push(format!("({})", kind.sql()));
        }
        if !self.obsidian.is_empty() {
            conds.push(super::obsidian::filter_sql(self.obsidian.len()));
            params.extend(
                self.obsidian
                    .iter()
                    .filter_map(|v| super::obsidian::status_of(v))
                    .map(|s| Value::Text(s.to_string())),
            );
        }
        if let Some(frn) = &self.near {
            conds.push(super::obsidian::near_sql());
            params.push(Value::Text(frn.clone()));
        }
        if let Some(id) = self.event {
            conds.push(event_sql());
            params.push(Value::Integer(id));
        }
        // Either change, when both are picked.
        let changes: Vec<String> = self
            .network_change
            .iter()
            .filter_map(|v| super::changes::filter_sql(v))
            .collect();
        if !changes.is_empty() {
            conds.push(format!("({})", changes.join(" OR ")));
        }
        (conds.join(" AND "), params)
    }
}
