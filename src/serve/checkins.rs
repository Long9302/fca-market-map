//! Customer anniversary check-ins: for Obsidian CUSTOMER firms, months as a
//! customer and the nearest yearly anniversary of first_signed_up. A
//! customer is due when that anniversary is within the window (default
//! [`DEFAULT_WINDOW_DAYS`], CHECKIN_WINDOW_DAYS in .env) before or after
//! today. `GET /api/checkins` lists them; the build makes a
//! customer_anniversary notification for each (see `build::notify`).

use axum::Json;
use axum::extract::{Query, State};
use rusqlite::{Connection, params_from_iter};
use serde_json::{Value, json};

use super::api::{Pairs, parse};
use super::filters::ApiQuery;
use super::{ApiError, AppState, with_db};

pub const DEFAULT_WINDOW_DAYS: i64 = 30;
pub const MAX_WINDOW_DAYS: i64 = 182;

/// CHECKIN_WINDOW_DAYS from the environment, else 30 (1 to 182 days).
pub fn window_from_env() -> i64 {
    std::env::var("CHECKIN_WINDOW_DAYS")
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|d| (1..=MAX_WINDOW_DAYS).contains(d))
        .unwrap_or(DEFAULT_WINDOW_DAYS)
}

// ---- dates (ISO, proleptic Gregorian; no date library in the stack) ----

/// (year, month, day) from "YYYY-MM-DD" (a valid date only).
pub fn ymd(iso: &str) -> Option<(i64, u32, u32)> {
    let iso = iso.get(..10)?;
    let (y, rest) = iso.split_once('-')?;
    let (m, d) = rest.split_once('-')?;
    let (y, m, d) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    ((1..=12).contains(&m) && d >= 1 && d <= days_in_month(y, m)).then_some((y, m, d))
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 (Howard Hinnant's days_from_civil).
pub fn day_number(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn iso(y: i64, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

/// Whole months from `from` to `to` (0 if `to` is earlier).
pub fn months_between(from: &str, to: &str) -> Option<i64> {
    let ((fy, fm, fd), (ty, tm, td)) = (ymd(from)?, ymd(to)?);
    let m = (ty - fy) * 12 + tm as i64 - fm as i64 - i64::from(td < fd);
    Some(m.max(0))
}

/// The yearly anniversary of `signed_up` nearest `today` (a 29 February
/// sign-up has its anniversary on 28 February in other years), at least a
/// year in. None before the first one is near.
#[derive(Debug, Clone, PartialEq)]
pub struct Anniversary {
    pub date: String,
    /// Years with Obsidian on that date (1, 2, ...).
    pub years: i64,
    /// Days from today to it: negative if it has passed.
    pub days_until: i64,
}

pub fn nearest_anniversary(signed_up: &str, today: &str) -> Option<Anniversary> {
    let (sy, sm, sd) = ymd(signed_up)?;
    let (ty, tm, td) = ymd(today)?;
    let t = day_number(ty, tm, td);
    (ty - sy - 1..=ty - sy + 1)
        .filter(|&n| n >= 1)
        .map(|n| {
            let y = sy + n;
            let d = sd.min(days_in_month(y, sm));
            Anniversary {
                date: iso(y, sm, d),
                years: n,
                days_until: day_number(y, sm, d) - t,
            }
        })
        .min_by_key(|a| (a.days_until.abs(), a.days_until < 0))
}

/// Due for a check-in: an anniversary within `window` days either side.
pub fn due(signed_up: &str, today: &str, window: i64) -> Option<Anniversary> {
    nearest_anniversary(signed_up, today).filter(|a| a.days_until.abs() <= window)
}

/// A customer due for a check-in.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckIn {
    pub frn: String,
    pub name: Option<String>,
    pub first_signed_up: String,
    pub months: i64,
    pub anniversary: Anniversary,
    pub active_advisers: i64,
    /// Advisers on the register (FCA client-facing count), if counted.
    pub register_advisers: Option<i64>,
}

/// Due customers among the firms `cond` selects (alias `f`), by
/// anniversary date.
pub fn due_customers(
    conn: &Connection,
    cond: &str,
    params: &[rusqlite::types::Value],
    today: &str,
    window: i64,
) -> rusqlite::Result<Vec<CheckIn>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT f.frn, f.name, o.first_signed_up, o.active_adviser_count, f.client_facing_count
         FROM firm f JOIN obsidian_status o ON o.frn = f.frn
         WHERE o.status = 'CUSTOMER' AND o.first_signed_up IS NOT NULL AND ({cond})"
    ))?;
    let rows = stmt.query_map(params_from_iter(params.iter()), |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, Option<i64>>(4)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (frn, name, signed, active, register) = row?;
        if let Some(anniversary) = due(&signed, today, window) {
            out.push(CheckIn {
                frn,
                name,
                months: months_between(&signed, today).unwrap_or(0),
                first_signed_up: signed,
                anniversary,
                active_advisers: active,
                register_advisers: register,
            });
        }
    }
    out.sort_by(|a, b| {
        (a.anniversary.date.as_str(), a.frn.as_str())
            .cmp(&(b.anniversary.date.as_str(), b.frn.as_str()))
    });
    Ok(out)
}

/// "4 of 12 advisers" when both counts exist, else "4 advisers".
pub fn adoption(active: i64, register: Option<i64>) -> String {
    let s = |n: i64| if n == 1 { "" } else { "s" };
    match register {
        Some(r) if r > 0 => format!("{active} of {r} adviser{}", s(r)),
        _ => format!("{active} adviser{}", s(active)),
    }
}

fn today(conn: &Connection) -> rusqlite::Result<String> {
    conn.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))
}

/// `GET /api/checkins?window=30&<filters>`: customers due for an
/// anniversary check-in.
pub async fn checkins(
    State(st): State<AppState>,
    Query(pairs): Pairs,
) -> Result<Json<Value>, ApiError> {
    let mut window = window_from_env();
    let mut rest = Vec::new();
    for (k, v) in pairs {
        if k == "window" {
            window = v
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|d| (1..=MAX_WINDOW_DAYS).contains(d))
                .ok_or_else(|| {
                    ApiError::BadRequest(format!(
                        "window must be 1 to {MAX_WINDOW_DAYS} days, got {v:?}"
                    ))
                })?;
        } else {
            rest.push((k, v));
        }
    }
    let ApiQuery { filters, .. } = parse(&rest)?;
    with_db(&st, move |conn| {
        let (cond, params) = filters.sql();
        let today = today(conn)?;
        let has_status: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM obsidian_status WHERE status = 'CUSTOMER')",
            [],
            |r| r.get(0),
        )?;
        let list = due_customers(conn, &cond, &params, &today, window)?;
        let items: Vec<Value> = list
            .iter()
            .map(|c| {
                json!({
                    "frn": c.frn,
                    "name": c.name,
                    "status": "CUSTOMER",
                    "first_signed_up": c.first_signed_up,
                    "months": c.months,
                    "anniversary": c.anniversary.date,
                    "years": c.anniversary.years,
                    "days_until": c.anniversary.days_until,
                    "active_advisers": c.active_advisers,
                    "register_advisers": c.register_advisers,
                    "adoption": adoption(c.active_advisers, c.register_advisers),
                })
            })
            .collect();
        Ok(Json(json!({
            "today": today,
            "window_days": window,
            "customers_known": has_status,
            "count": items.len(),
            "items": items,
        })))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_as_customer() {
        assert_eq!(months_between("2025-12-10", "2026-12-10"), Some(12));
        assert_eq!(months_between("2025-12-11", "2026-12-10"), Some(11));
        assert_eq!(months_between("2026-01-31", "2026-02-28"), Some(0));
        assert_eq!(months_between("2026-01-31", "2026-03-01"), Some(1));
        assert_eq!(
            months_between("2027-01-01", "2026-12-10"),
            Some(0),
            "not yet"
        );
        assert_eq!(months_between("bad", "2026-12-10"), None);
    }

    #[test]
    fn nearest_anniversary_either_side() {
        let a = nearest_anniversary("2025-12-18", "2026-12-10").unwrap();
        assert_eq!(
            (a.date.as_str(), a.years, a.days_until),
            ("2026-12-18", 1, 8)
        );
        let a = nearest_anniversary("2025-11-20", "2026-12-10").unwrap();
        assert_eq!(
            (a.date.as_str(), a.years, a.days_until),
            ("2026-11-20", 1, -20)
        );
        let a = nearest_anniversary("2023-12-01", "2026-12-10").unwrap();
        assert_eq!((a.years, a.days_until), (3, -9));
        // Not a year in yet: the first anniversary is the nearest there is.
        let a = nearest_anniversary("2026-03-01", "2026-12-10").unwrap();
        assert_eq!((a.date.as_str(), a.years), ("2027-03-01", 1));
        // 29 February: the 28th in other years.
        assert_eq!(
            nearest_anniversary("2024-02-29", "2025-02-20")
                .unwrap()
                .date,
            "2025-02-28"
        );
        // Across the new year.
        let a = nearest_anniversary("2025-01-05", "2026-12-28").unwrap();
        assert_eq!((a.date.as_str(), a.days_until), ("2027-01-05", 8));
    }

    #[test]
    fn due_window_is_inclusive_either_side_and_configurable() {
        let today = "2026-12-10";
        assert!(due("2025-11-10", today, 30).is_some(), "30 days ago");
        assert!(due("2025-11-09", today, 30).is_none(), "31 days ago");
        let first = due("2026-01-09", today, 30).unwrap();
        assert_eq!(
            (first.years, first.days_until),
            (1, 30),
            "first anniversary 30 days ahead"
        );
        assert_eq!(
            due("2025-01-09", today, 30).unwrap().years,
            2,
            "second anniversary 30 days ahead"
        );
        assert!(due("2025-01-10", today, 30).is_none(), "31 days ahead");
        assert!(due("2025-12-10", today, 30).is_some(), "today");
        assert!(
            due("2025-11-20", today, 14).is_none(),
            "outside a 14-day window"
        );
        assert!(due("2025-11-30", today, 14).is_some());
        // Months since signing up don't make a customer due.
        assert!(due("2026-06-10", today, 30).is_none());
    }

    #[test]
    fn adoption_text() {
        assert_eq!(adoption(4, Some(12)), "4 of 12 advisers");
        assert_eq!(adoption(4, None), "4 advisers");
        assert_eq!(adoption(1, Some(0)), "1 adviser");
        assert_eq!(adoption(2, Some(1)), "2 of 1 adviser");
    }

    #[test]
    fn day_numbers() {
        assert_eq!(day_number(1970, 1, 1), 0);
        assert_eq!(day_number(2026, 12, 10) - day_number(2025, 12, 10), 365);
        assert_eq!(day_number(2024, 12, 10) - day_number(2023, 12, 10), 366);
        assert_eq!(ymd("2026-02-29"), None);
        assert_eq!(ymd("2024-02-29"), Some((2024, 2, 29)));
    }
}
