//! `build --demo`: data/demo.sqlite from the invented fixture in
//! tests/fixtures/demo/, for building the adviser and movement views before
//! real people data exists (the FCA portal is down).
//!
//! Every firm, network and person in it is made up: FRNs start 99, IRNs
//! start DEMO, and locations are invented coordinates (no postcodes, so no
//! geocoding). The database is flagged `build_stat.is_demo = 1`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use rusqlite::{Connection, params};
use serde::Deserialize;

use super::people::{self, SnapshotRole};
use super::seed::SeedFirm;
use super::{Result, Summary, load, set_demo_flag, tmp_path};

pub const DEMO_DIR: &str = "tests/fixtures/demo";
pub const DEMO_OUT: &str = "data/demo.sqlite";
/// `snapshot.source` for the demo's snapshots.
pub const DEMO_SOURCE: &str = "demo_fixture";
/// `firm.location_source` for the invented coordinates.
pub const DEMO_LOCATION: &str = "demo_invented";

#[derive(Debug, Deserialize)]
pub struct DemoPeople {
    /// Date of the latest snapshot (taken from `roles`, as a build would).
    pub as_of: String,
    /// The snapshot a month before, as stored by an earlier build.
    pub previous_snapshot: DemoSnapshot,
    pub people: Vec<DemoPerson>,
    pub roles: Vec<DemoRole>,
    /// Invented location per firm FRN.
    pub places: BTreeMap<String, DemoPlace>,
}

#[derive(Debug, Deserialize)]
pub struct DemoSnapshot {
    pub date: String,
    pub roles: Vec<DemoSnapshotRole>,
}

#[derive(Debug, Deserialize)]
pub struct DemoSnapshotRole {
    pub irn: String,
    pub frn: String,
    pub role: Option<String>,
    pub is_client_facing: bool,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DemoPerson {
    pub irn: String,
    pub name: String,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DemoRole {
    pub irn: String,
    pub frn: String,
    pub role: Option<String>,
    pub is_client_facing: bool,
    pub status: Option<String>,
    pub effective_from: Option<String>,
    pub effective_to: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DemoPlace {
    pub region: String,
    pub district: Option<String>,
    pub district_code: Option<String>,
}

/// Read the fixture in `dir` and write the demo database to `out`
/// (atomically, like the real build).
pub fn run(dir: &Path, out: &Path) -> Result<Summary> {
    let (firms, people) = read(dir)?;
    if let Some(parent) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let tmp = tmp_path(out);
    if tmp.exists() {
        fs::remove_file(&tmp)?;
    }
    let result = (|| -> Result<Summary> {
        let mut conn = Connection::open(&tmp)?;
        let summary = load_demo(&mut conn, firms, &people)?;
        conn.close().map_err(|(_, e)| e)?;
        Ok(summary)
    })();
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

pub fn read(dir: &Path) -> Result<(Vec<SeedFirm>, DemoPeople)> {
    let read = |name: &str| {
        let path = dir.join(name);
        fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))
    };
    let firms = serde_json::from_str(&read("firms.json")?)
        .map_err(|e| format!("parsing {}/firms.json: {e}", dir.display()))?;
    let people = serde_json::from_str(&read("people.json")?)
        .map_err(|e| format!("parsing {}/people.json: {e}", dir.display()))?;
    Ok((firms, people))
}

/// Load the demo firms (same rules as the seed), place them, add the people
/// and both snapshots, then count advisers and find movements.
pub fn load_demo(
    conn: &mut Connection,
    firms: Vec<SeedFirm>,
    demo: &DemoPeople,
) -> Result<Summary> {
    let mut summary = load(conn, firms)?;
    let tx = conn.transaction()?;
    {
        let mut place = tx.prepare(&format!(
            "UPDATE firm SET
                 latitude = (SELECT seed_latitude FROM seed_extra e WHERE e.frn = firm.frn),
                 longitude = (SELECT seed_longitude FROM seed_extra e WHERE e.frn = firm.frn),
                 region = ?2, district = ?3, district_code = ?4,
                 has_location = 1, location_source = '{DEMO_LOCATION}'
             WHERE frn = ?1
               AND EXISTS (SELECT 1 FROM seed_extra e WHERE e.frn = firm.frn
                           AND e.seed_latitude IS NOT NULL AND e.seed_longitude IS NOT NULL)"
        ))?;
        for (frn, p) in &demo.places {
            place.execute(params![frn, p.region, p.district, p.district_code])?;
        }
        let mut person =
            tx.prepare("INSERT INTO person (irn, name, status) VALUES (?1, ?2, ?3)")?;
        for p in &demo.people {
            person.execute(params![p.irn, p.name, p.status])?;
        }
        let mut role = tx.prepare(
            "INSERT INTO person_role (irn, frn, role, is_client_facing, status, effective_from,
                                      effective_to)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for r in &demo.roles {
            role.execute(params![
                r.irn,
                r.frn,
                r.role,
                r.is_client_facing,
                r.status,
                r.effective_from,
                r.effective_to
            ])?;
        }
        let previous: Vec<SnapshotRole> = demo
            .previous_snapshot
            .roles
            .iter()
            .map(|r| SnapshotRole {
                irn: r.irn.clone(),
                frn: r.frn.clone(),
                role: r.role.clone(),
                is_client_facing: r.is_client_facing,
                status: r.status.clone(),
            })
            .collect();
        people::insert_snapshot(&tx, &demo.previous_snapshot.date, DEMO_SOURCE, &previous)?;
        summary.people = Some(people::process(&tx, &demo.as_of, DEMO_SOURCE, Ok(()))?);
        set_demo_flag(&tx, true)?;
    }
    tx.commit()?;
    summary.search_indexed = Some(crate::search::build_index(conn)?);
    Ok(summary)
}
