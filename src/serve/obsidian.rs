//! Obsidian customer status in the API: the `obsidian` and `near` filters,
//! the three prospect lists (best, win back, expand), the overview's counts
//! and coverage, and the firm page's status and proof lines.
//!
//! Statuses come from `obsidian_status` (one row per firm, see
//! `build::obsidian`). UNKNOWN (the list couldn't be loaded) is never
//! "not a customer"; databases without the table get an empty one (see
//! `serve::ensure_obsidian_tables`), so everything here reads as no data.

use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use super::filters::{Filters, HAS_ADVISER_DATA_SQL, PROSPECT_MIN};
use super::nearby::NEARBY_MILES;

/// Filter values (`obsidian=customer`), their stored status and label.
pub const VALUES: [(&str, &str, &str); 4] = [
    ("customer", "CUSTOMER", "Customer"),
    ("signing_up", "SIGNING_UP", "Signing up"),
    ("former", "FORMER", "Former customer"),
    ("none", "NONE", "Not a customer"),
];

/// The stored status for a filter value.
pub fn status_of(value: &str) -> Option<&'static str> {
    VALUES
        .iter()
        .find(|v| v.0.eq_ignore_ascii_case(value))
        .map(|v| v.1)
}

/// Firms (`f`) with any of `n` statuses (positional parameters).
pub fn filter_sql(n: usize) -> String {
    format!(
        "EXISTS (SELECT 1 FROM obsidian_status os WHERE os.frn = f.frn AND os.status IN ({}))",
        vec!["?"; n].join(", ")
    )
}

/// The facet's option for a firm: the filter value ("customer"...), or
/// "unknown"; over `firm f` joined with `obsidian_status os`.
pub const FACET_KEY_SQL: &str = "LOWER(os.status)";
pub const FACET_JOIN_SQL: &str = "JOIN obsidian_status os ON os.frn = f.frn";

/// Placed firms (`f`) within [`NEARBY_MILES`] of the firm whose FRN is the
/// one parameter, leaving that firm out. SQLite here has no trig functions,
/// so this is the equirectangular distance (exact to well under 0.1% at 10
/// miles) with cos(mean latitude) from its Taylor series, compared squared.
pub fn near_sql() -> String {
    radius_sql(
        "firm c WHERE c.frn = ? AND c.has_location = 1 AND f.frn <> c.frn",
        NEARBY_MILES,
    )
}

/// Placed firms (`f`) within `miles` of the place `c` that `from` picks:
/// "<table> c WHERE <conditions>", with latitude and longitude on `c`.
pub fn radius_sql(from: &str, miles: f64) -> String {
    const RAD: f64 = std::f64::consts::PI / 180.0;
    // Earth's mean radius in miles, as crate::geo uses.
    const R: f64 = 3958.8;
    let max = (miles / R) * (miles / R);
    // A box first (a degree of latitude is ~69 miles; longitude ~43 at 51N,
    // ~35 at 60N), so the index narrows it.
    let dlat = miles / 69.0 + 0.01;
    let dlon = miles / 30.0 + 0.01;
    let m = format!("((f.latitude + c.latitude) * {half})", half = RAD / 2.0);
    let cos = format!(
        "(1 - {m}*{m}/2 + {m}*{m}*{m}*{m}/24 - {m}*{m}*{m}*{m}*{m}*{m}/720 + {m}*{m}*{m}*{m}*{m}*{m}*{m}*{m}/40320)"
    );
    format!(
        "EXISTS (SELECT 1 FROM {from} AND c.latitude IS NOT NULL
           AND f.has_location = 1
           AND f.latitude BETWEEN c.latitude - {dlat} AND c.latitude + {dlat}
           AND f.longitude BETWEEN c.longitude - {dlon} AND c.longitude + {dlon}
           AND ((f.latitude - c.latitude) * {RAD}) * ((f.latitude - c.latitude) * {RAD})
             + ({cos} * (f.longitude - c.longitude) * {RAD}) * ({cos} * (f.longitude - c.longitude) * {RAD})
             <= {max})"
    )
}

/// Which prospect list: `prospects=true` (best), `winback` or `expand`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProspectKind {
    /// Directly authorised, pure advice, a phone, 2+ advisers once counted;
    /// not a customer or signing up.
    Best,
    /// Former customers.
    WinBack,
    /// Customers with more advisers on the register than active on Obsidian.
    Expand,
}

impl ProspectKind {
    pub const ALL: [ProspectKind; 3] = [
        ProspectKind::Best,
        ProspectKind::WinBack,
        ProspectKind::Expand,
    ];

    /// `None` for "false"; old links' "advisers" and "headcount" are Best.
    pub fn parse(value: &str) -> Result<Option<ProspectKind>, String> {
        match value.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "best" | "advisers" | "headcount" => Ok(Some(Self::Best)),
            "winback" | "win_back" => Ok(Some(Self::WinBack)),
            "expand" => Ok(Some(Self::Expand)),
            "0" | "false" | "no" => Ok(None),
            _ => Err(format!(
                "prospects must be true, winback or expand, got {value:?}"
            )),
        }
    }

    /// The filter value, and the key in /api/overview.
    pub fn value(self) -> &'static str {
        match self {
            Self::Best => "true",
            Self::WinBack => "winback",
            Self::Expand => "expand",
        }
    }

    /// The condition on `f`.
    pub fn sql(self) -> String {
        match self {
            Self::Best => format!(
                "f.type IN ('{DA}', '{AR}') AND f.is_network = 0 AND f.advice_focus = 'pure'
                 AND EXISTS (SELECT 1 FROM firm_contact pc WHERE pc.frn = f.frn AND TRIM(COALESCE(pc.phone, '')) <> '')
                 AND (NOT {HAS_ADVISER_DATA_SQL} OR f.client_facing_count >= {PROSPECT_MIN})
                 AND NOT EXISTS (SELECT 1 FROM obsidian_status os
                                 WHERE os.frn = f.frn AND os.status IN ('CUSTOMER', 'SIGNING_UP'))",
                DA = ProspectType::Da.firm_type(),
                AR = ProspectType::Ar.firm_type(),
            ),
            Self::WinBack => "EXISTS (SELECT 1 FROM obsidian_status os
                                      WHERE os.frn = f.frn AND os.status = 'FORMER')"
                .to_string(),
            Self::Expand => "EXISTS (SELECT 1 FROM obsidian_status os
                                     WHERE os.frn = f.frn AND os.status = 'CUSTOMER'
                                       AND f.client_facing_count > os.active_adviser_count)"
                .to_string(),
        }
    }

    /// The list's rules in words.
    pub fn rules(self, advisers: bool, customers_known: bool) -> Vec<String> {
        match self {
            Self::Best => {
                let mut r = vec![
                    "Appointed representative or directly authorised (not a network)".to_string(),
                    "Pure advice: no accountancy, legal or software services".to_string(),
                    "Has a phone number".to_string(),
                ];
                if advisers {
                    r.push(format!("{PROSPECT_MIN} or more advisers (FCA Register)"));
                }
                if customers_known {
                    r.push("Not an Obsidian customer and not signing up".to_string());
                }
                r
            }
            Self::WinBack => vec!["Former Obsidian customer: stopped using it".to_string()],
            Self::Expand => vec![
                "Obsidian customer".to_string(),
                "More advisers on the FCA Register than active on Obsidian".to_string(),
            ],
        }
    }
}

/// Best prospects narrowed to one firm type (`prospect_type=da|ar`); the
/// panel's All / DA / AR switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProspectType {
    Da,
    Ar,
}

impl ProspectType {
    /// `None` for "all" (or empty).
    pub fn parse(value: &str) -> Result<Option<ProspectType>, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "all" => Ok(None),
            "da" => Ok(Some(Self::Da)),
            "ar" => Ok(Some(Self::Ar)),
            _ => Err(format!(
                "prospect_type must be all, da or ar, got {value:?}"
            )),
        }
    }
    pub fn value(self) -> &'static str {
        match self {
            Self::Da => "da",
            Self::Ar => "ar",
        }
    }
    /// firm.type, which the list's Type filter also uses.
    pub fn firm_type(self) -> &'static str {
        match self {
            Self::Da => "Directly authorised",
            Self::Ar => "Appointed Representative",
        }
    }
}

/// The list's order over `f` with `os` (LEFT JOINed): best by size (or
/// name without adviser counts), win back by size, expand by the gap.
pub fn prospect_order(kind: ProspectKind, advisers: bool) -> String {
    let size = super::size::SIZE_SQL;
    match kind {
        ProspectKind::Best if advisers => format!("{size} DESC, f.name, f.frn"),
        ProspectKind::Best => "f.name, f.frn".to_string(),
        ProspectKind::WinBack => format!("{size} DESC, f.name, f.frn"),
        ProspectKind::Expand => {
            "(f.client_facing_count - os.active_adviser_count) DESC, f.name, f.frn".to_string()
        }
    }
}

/// True when the list said who the customers are (fetched or kept).
pub fn customers_known(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM obsidian_status WHERE status <> 'UNKNOWN')",
        [],
        |r| r.get(0),
    )
}

use super::people::Rows;

fn share(n: i64, of: i64) -> f64 {
    if of == 0 {
        0.0
    } else {
        (n as f64 / of as f64 * 1000.0).round() / 1000.0
    }
}

/// The overview's `obsidian` block over the selection `sel`: firms by
/// status, and coverage (customers / firms) by region and by network,
/// largest white space (firms that aren't customers) first.
pub fn overview(conn: &Connection, rows: Rows) -> rusqlite::Result<Value> {
    let int = |v: &Value| v.as_i64().unwrap_or(0);
    let counts = rows(
        "SELECT COALESCE(os.status, 'NO_ROW'), COUNT(*) FROM sel f
         LEFT JOIN obsidian_status os ON os.frn = f.frn GROUP BY 1",
    )?;
    let count_of = |s: &str| {
        counts
            .iter()
            .find(|r| r[0].as_str() == Some(s))
            .map(|r| int(&r[1]))
            .unwrap_or(0)
    };
    let mut by_status: Vec<Value> = VALUES
        .iter()
        .map(|(value, status, label)| {
            json!({ "value": value, "label": label, "count": count_of(status) })
        })
        .collect();
    let unknown = count_of("UNKNOWN");
    if unknown > 0 {
        by_status.push(json!({ "value": "unknown", "label": "Unknown", "count": unknown }));
    }

    let coverage = |rows: Vec<Vec<Value>>, key: &dyn Fn(&[Value]) -> Value| -> Vec<Value> {
        rows.into_iter()
            .map(|r| {
                let (firms, customers) = (int(&r[r.len() - 2]), int(&r[r.len() - 1]));
                let mut v = key(&r);
                v["firms"] = firms.into();
                v["customers"] = customers.into();
                v["share"] = share(customers, firms).into();
                v
            })
            .collect()
    };
    let regions = coverage(
        rows(
            "SELECT f.region, COUNT(*), COALESCE(SUM(os.status = 'CUSTOMER'), 0)
             FROM sel f LEFT JOIN obsidian_status os ON os.frn = f.frn
             GROUP BY f.region
             ORDER BY f.region IS NULL, COUNT(*) - COALESCE(SUM(os.status = 'CUSTOMER'), 0) DESC,
                      COUNT(*) DESC, f.region",
        )?,
        &|r| json!({ "region": r[0] }),
    );
    let networks = coverage(
        rows(
            "SELECT m.network_frn, n.name, COUNT(DISTINCT f.frn),
                    COUNT(DISTINCT CASE WHEN os.status = 'CUSTOMER' THEN f.frn END)
             FROM sel f JOIN current_network_member m ON m.member_frn = f.frn
             LEFT JOIN firm n ON n.frn = m.network_frn
             LEFT JOIN obsidian_status os ON os.frn = f.frn
             GROUP BY m.network_frn
             ORDER BY COUNT(DISTINCT f.frn)
                      - COUNT(DISTINCT CASE WHEN os.status = 'CUSTOMER' THEN f.frn END) DESC,
                      COUNT(DISTINCT f.frn) DESC, n.name, m.network_frn
             LIMIT 10",
        )?,
        &|r| json!({ "network_frn": r[0], "name": r[1] }),
    );
    let total: i64 = counts.iter().map(|r| int(&r[1])).sum();
    let customers = count_of("CUSTOMER");
    let unmatched: i64 =
        conn.query_row("SELECT COUNT(*) FROM obsidian_unmatched", [], |r| r.get(0))?;
    Ok(json!({
        "available": customers_known(conn)?,
        "by_status": by_status,
        "firms": total,
        "customers": customers,
        "share": share(customers, total),
        "coverage_by_region": regions,
        "coverage_by_network": networks,
        "unmatched": unmatched,
    }))
}

/// Count of firms passing `filters` (as the list would show).
fn count(conn: &Connection, filters: &Filters) -> rusqlite::Result<i64> {
    let (cond, params) = filters.sql();
    conn.query_row(
        &format!("SELECT COUNT(*) FROM firm f WHERE {cond}"),
        rusqlite::params_from_iter(params),
        |r| r.get(0),
    )
}

/// The firm page's `obsidian`: its status row, its network's status (for a
/// member), customers within 10 miles and in the same network. Null when
/// the database has no status for the firm.
pub fn firm(conn: &Connection, frn: &str, has_location: bool) -> rusqlite::Result<Value> {
    let row = conn
        .query_row(
            "SELECT status, firm_count, active_adviser_count, first_signed_up
             FROM obsidian_status WHERE frn = ?1",
            [frn],
            |r| {
                Ok(json!({
                    "status": r.get::<_, String>(0)?,
                    "firm_count": r.get::<_, i64>(1)?,
                    "active_adviser_count": r.get::<_, i64>(2)?,
                    "first_signed_up": r.get::<_, Option<String>>(3)?,
                }))
            },
        )
        .optional()?;
    let Some(mut row) = row else {
        return Ok(Value::Null);
    };
    let known = customers_known(conn)?;

    // A member's network (the current link), or a network's own members.
    let is_network: bool = conn
        .query_row("SELECT is_network FROM firm WHERE frn = ?1", [frn], |r| {
            r.get(0)
        })
        .optional()?
        .unwrap_or(false);
    let network: Option<(String, Option<String>, Option<String>)> = if is_network {
        conn.query_row(
            "SELECT f.frn, f.name, os.status FROM firm f
             LEFT JOIN obsidian_status os ON os.frn = f.frn WHERE f.frn = ?1",
            [frn],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
    } else {
        conn.query_row(
            "SELECT m.network_frn, n.name, os.status FROM current_network_member m
             LEFT JOIN firm n ON n.frn = m.network_frn
             LEFT JOIN obsidian_status os ON os.frn = m.network_frn
             WHERE m.member_frn = ?1 ORDER BY m.network_frn LIMIT 1",
            [frn],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
    };
    if let Some((nfrn, name, status)) = &network
        && !is_network
    {
        row["network"] = json!({ "frn": nfrn, "name": name, "status": status });
    } else {
        row["network"] = Value::Null;
    }
    // Same network: members that are customers, of all members.
    row["network_coverage"] = match (&network, known) {
        (Some((nfrn, name, _)), true) => {
            let members = Filters {
                network: vec![nfrn.clone()],
                ..Default::default()
            };
            let customers = Filters {
                obsidian: vec!["customer".into()],
                ..members.clone()
            };
            json!({
                "network_frn": nfrn, "name": name,
                "firms": count(conn, &members)?, "customers": count(conn, &customers)?,
                "filter": { "network": [nfrn], "obsidian": ["customer"] },
            })
        }
        _ => Value::Null,
    };
    row["nearby_customers"] = if has_location && known {
        let f = Filters {
            near: Some(frn.to_string()),
            obsidian: vec!["customer".into()],
            ..Default::default()
        };
        json!({ "count": count(conn, &f)?, "miles": NEARBY_MILES,
                "filter": { "near": frn, "obsidian": ["customer"] } })
    } else {
        Value::Null
    };
    Ok(row)
}

/// Export columns from `obsidian_status os` (LEFT JOINed).
pub const EXPORT_SQL: &str = "os.status, CASE WHEN os.status = 'CUSTOMER' THEN os.active_adviser_count END, os.first_signed_up";
