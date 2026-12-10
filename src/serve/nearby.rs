//! `GET /api/firms/{frn}/nearby`: placed firms within NEARBY_MILES of a
//! firm, nearest first, and for an appointed representative the nearby
//! members of its network. Distances come from [`crate::geo`]: a
//! latitude/longitude box (indexed) narrows the candidates, then the exact
//! great-circle distance decides.

use axum::Json;
use axum::extract::{Path, State};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use super::{ApiError, AppState, with_db};
use crate::build::LINK_SEED_FRN;
use crate::build::register::LINK_FCA_AR;
use crate::geo::{bounding_box, haversine_miles};

/// A firm's type, whether it is placed, and its coordinates.
type FirmPlace = (Option<String>, bool, Option<f64>, Option<f64>);

pub const NEARBY_MILES: f64 = 10.0;
pub const NEARBY_LIMIT: usize = 5;

/// One nearby firm, before it becomes JSON.
struct Near {
    frn: String,
    name: Option<String>,
    town: Option<String>,
    firm_type: Option<String>,
    miles: f64,
}

/// Up to `limit` placed firms within `miles` of (lat, lon), nearest first
/// (then name, FRN), leaving out `exclude`. With `network`: only that
/// network's members.
fn near(
    conn: &Connection,
    (lat, lon): (f64, f64),
    miles: f64,
    limit: usize,
    exclude: &str,
    network: Option<&str>,
) -> rusqlite::Result<Vec<Near>> {
    let (lat0, lat1, lon0, lon1) = bounding_box(lat, lon, miles);
    let member = if network.is_some() {
        "AND EXISTS (SELECT 1 FROM current_network_member m WHERE m.member_frn = f.frn AND m.network_frn = ?6)"
    } else {
        "AND ?6 IS NULL"
    };
    let sql = format!(
        "SELECT f.frn, f.name, c.town, f.type, f.latitude, f.longitude
         FROM firm f LEFT JOIN firm_contact c
           ON c.rowid = (SELECT MIN(rowid) FROM firm_contact WHERE frn = f.frn)
         WHERE f.has_location = 1
           AND f.latitude BETWEEN ?1 AND ?2 AND f.longitude BETWEEN ?3 AND ?4
           AND f.frn <> ?5 {member}"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut found: Vec<Near> = stmt
        .query_map(params![lat0, lat1, lon0, lon1, exclude, network], |r| {
            Ok(Near {
                frn: r.get(0)?,
                name: r.get(1)?,
                town: r.get(2)?,
                firm_type: r.get(3)?,
                miles: haversine_miles(lat, lon, r.get(4)?, r.get(5)?),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter(|n| n.miles <= miles)
        .collect();
    found.sort_by(|a, b| {
        a.miles
            .total_cmp(&b.miles)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.frn.cmp(&b.frn))
    });
    found.truncate(limit);
    Ok(found)
}

fn to_json(list: Vec<Near>) -> Vec<Value> {
    list.into_iter()
        .map(|n| {
            json!({
                "frn": n.frn,
                "name": n.name,
                "town": n.town,
                "type": n.firm_type,
                // One decimal place: 0.4 miles, 7.2 miles.
                "distance_miles": (n.miles * 10.0).round() / 10.0,
            })
        })
        .collect()
}

pub async fn nearby(
    State(st): State<AppState>,
    Path(frn): Path<String>,
) -> Result<Json<Value>, ApiError> {
    with_db(&st, move |conn| {
        let firm: Option<FirmPlace> = conn
            .query_row(
                "SELECT type, has_location, latitude, longitude FROM firm WHERE frn = ?1",
                [&frn],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((firm_type, placed, lat, lon)) = firm else {
            return Err(ApiError::NotFound(format!("no firm with FRN {frn:?}")));
        };
        let at = match (placed, lat, lon) {
            (true, Some(lat), Some(lon)) => Some((lat, lon)),
            _ => None,
        };
        let mut out = json!({
            "frn": frn,
            "has_location": at.is_some(),
            "radius_miles": NEARBY_MILES,
            "limit": NEARBY_LIMIT,
            "nearby": [],
            "network": null,
        });
        let Some(at) = at else {
            return Ok(Json(out));
        };
        out["nearby"] = json!(to_json(near(
            conn,
            at,
            NEARBY_MILES,
            NEARBY_LIMIT,
            &frn,
            None
        )?));
        // An AR's network (seed FRN before inferred): its members nearby.
        if firm_type.as_deref() == Some("Appointed Representative") {
            let network: Option<(String, Option<String>)> = conn
                .query_row(
                    &format!(
                        "SELECT m.network_frn, n.name FROM current_network_member m
                         LEFT JOIN firm n ON n.frn = m.network_frn
                         WHERE m.member_frn = ?1
                         ORDER BY m.link_source = '{LINK_FCA_AR}' DESC, m.link_source = '{LINK_SEED_FRN}' DESC, m.network_frn LIMIT 1"
                    ),
                    [&frn],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if let Some((nfrn, name)) = network {
                let members = near(conn, at, NEARBY_MILES, NEARBY_LIMIT, &frn, Some(&nfrn))?;
                out["network"] = json!({ "frn": nfrn, "name": name, "members": to_json(members) });
            }
        }
        Ok(Json(out))
    })
    .await
}
