//! Filters shared by search, map, overview and export: parsed once from the
//! query string and turned into one SQL condition, so every endpoint selects
//! exactly the same firms for the same filters.

use rusqlite::types::Value;

use super::people::{ADVISER_BANDS, Measure};
use crate::build::SOURCE_SEED_NETWORK;
use crate::search::UNKNOWN_STATUS;

/// Query keys accepted as filters. `q` is also allowed (search only).
pub const FILTER_KEYS: [&str; 11] = [
    "network",
    "region",
    "type",
    "status",
    "service",
    "active_only",
    "has_location",
    "advisers",
    "headcount",
    "focus",
    "prospects",
];

/// The seed's headcount estimate for `firm f`: a whole number, or NULL when
/// missing or not a number (a band such as "11-50" counts as unknown). Never
/// a client-facing count.
pub const HEADCOUNT_SQL: &str =
    "(SELECT CASE WHEN typeof(e.employee_count_estimate) IN ('integer', 'real')
          AND e.employee_count_estimate >= 0
     THEN CAST(e.employee_count_estimate AS INTEGER) END
   FROM seed_extra e WHERE e.frn = f.frn)";

/// Best prospects: at least this many advisers (or staff, by headcount).
pub const PROSPECT_MIN: i64 = 2;

/// Best prospects among `firm f` (or any row aliased `f` with `frn`, `type`
/// and `advice_focus`), sized by `value`: directly authorised (decides for
/// itself), pure advice, at least PROSPECT_MIN by the measure, and a phone
/// number to call.
pub fn prospect_sql(value: &str) -> String {
    format!(
        "f.type = 'Directly authorised' AND f.advice_focus = 'pure' AND {value} >= {PROSPECT_MIN}
         AND EXISTS (SELECT 1 FROM firm_contact pc WHERE pc.frn = f.frn AND TRIM(COALESCE(pc.phone, '')) <> '')"
    )
}

/// The value of `measure` for `firm f`.
pub fn measure_sql(measure: Measure) -> &'static str {
    match measure {
        Measure::Advisers => "f.client_facing_count",
        Measure::Headcount => HEADCOUNT_SQL,
    }
}

/// A size band ("1", "2-5", "6-10", "11-50", "50+"; an en dash also works)
/// as its inclusive range.
fn band_range(value: &str) -> Option<(i64, i64)> {
    ADVISER_BANDS
        .iter()
        .find(|b| b.0.replace('–', "-") == value.replace('–', "-"))
        .map(|b| (b.1, b.2))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Filters {
    /// Network FRNs: firms that are members of any of these networks (the
    /// network firms themselves are not members). Repeat the key or separate
    /// FRNs with commas.
    pub network: Vec<String>,
    pub region: Vec<String>,
    pub firm_type: Vec<String>,
    /// Status labels, as /api/filters lists them ("Unknown (not in seed)"
    /// matches network stubs).
    pub status: Vec<String>,
    pub service: Vec<String>,
    /// Default true: drop closed firms; unknown (NULL) counts as active.
    pub active_only: bool,
    pub has_location: Option<bool>,
    /// Adviser size bands (FCA client-facing count), e.g. "2-5".
    pub advisers: Vec<String>,
    /// Headcount size bands (seed estimate), e.g. "2-5".
    pub headcount: Vec<String>,
    /// Advice focus: "pure" or "mixed".
    pub focus: Vec<String>,
    /// Only best prospects, sized by this measure.
    pub prospects: Option<Measure>,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            network: Vec::new(),
            region: Vec::new(),
            firm_type: Vec::new(),
            status: Vec::new(),
            service: Vec::new(),
            active_only: true,
            has_location: None,
            advisers: Vec::new(),
            headcount: Vec::new(),
            focus: Vec::new(),
            prospects: None,
        }
    }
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
            "status" => f.status.push(value.to_string()),
            "service" => f.service.push(value.to_string()),
            "active_only" => f.active_only = parse_bool(key, value)?,
            "has_location" => f.has_location = Some(parse_bool(key, value)?),
            "advisers" | "headcount" => {
                for band in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if band_range(band).is_none() {
                        return Err(format!(
                            "{key} must be a size band (1, 2-5, 6-10, 11-50, 50+), got {band:?}"
                        ));
                    }
                    let list = if key == "advisers" {
                        &mut f.advisers
                    } else {
                        &mut f.headcount
                    };
                    list.push(band.replace('–', "-"));
                }
            }
            "focus" => match value {
                "pure" | "mixed" => f.focus.push(value.to_string()),
                _ => return Err(format!("focus must be pure or mixed, got {value:?}")),
            },
            "prospects" => f.prospects = Some(Measure::parse(value)?),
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
    Status,
    Service,
}

impl Facet {
    pub const ALL: [Facet; 5] = [
        Facet::Network,
        Facet::Region,
        Facet::Type,
        Facet::Status,
        Facet::Service,
    ];

    /// The query key (also the key in the counts JSON).
    pub fn key(self) -> &'static str {
        match self {
            Facet::Network => "network",
            Facet::Region => "region",
            Facet::Type => "type",
            Facet::Status => "status",
            Facet::Service => "service",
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
            Facet::Status => f.status.clear(),
            Facet::Service => f.service.clear(),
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
            "f.frn IN (SELECT member_frn FROM network_member WHERE network_frn IN ({}))",
            &self.network,
        );
        list(&mut conds, "f.region IN ({})", &self.region);
        list(&mut conds, "f.type IN ({})", &self.firm_type);
        let status = format!("{} IN ({{}})", status_label_sql());
        list(&mut conds, &status, &self.status);
        list(
            &mut conds,
            "EXISTS (SELECT 1 FROM firm_service s WHERE s.frn = f.frn AND s.service IN ({}))",
            &self.service,
        );
        if self.active_only {
            conds.push("COALESCE(f.is_active, 1) = 1".to_string());
        }
        if let Some(placed) = self.has_location {
            conds.push(format!("f.has_location = {}", i64::from(placed)));
        }
        for (bands, measure) in [
            (&self.advisers, Measure::Advisers),
            (&self.headcount, Measure::Headcount),
        ] {
            if bands.is_empty() {
                continue;
            }
            let value = measure_sql(measure);
            let ranges: Vec<String> = bands
                .iter()
                .filter_map(|b| band_range(b))
                .map(|(lo, hi)| format!("{value} BETWEEN {lo} AND {hi}"))
                .collect();
            conds.push(format!("({})", ranges.join(" OR ")));
        }
        list(&mut conds, "f.advice_focus IN ({})", &self.focus);
        if let Some(measure) = self.prospects {
            conds.push(format!("({})", prospect_sql(measure_sql(measure))));
        }
        (conds.join(" AND "), params)
    }
}
