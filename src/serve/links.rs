//! "Report a broken link" on the firm page: each report appends the firm's
//! FRN and the stored website to `link-reports.csv` next to the database
//! (data/link-reports.csv; data/ is never committed). Nothing here ever
//! requests a firm's website. GET /api/link-reports.csv exports the list.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use axum::Json;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::json;

use super::api::formula_safe;
use super::{ApiError, AppState, with_db};

pub const REPORTS_FILE: &str = "link-reports.csv";
pub const REPORT_COLUMNS: [&str; 5] = ["reported_at", "frn", "firm_name", "url", "homepage"];

/// One writer at a time, so rows never interleave.
static WRITE: Mutex<()> = Mutex::new(());

pub fn reports_path(db: &Path) -> PathBuf {
    db.with_file_name(REPORTS_FILE)
}

/// The site's homepage: scheme (https:// when none) and host only, e.g.
/// "www.isio.com/about-us" → "https://www.isio.com". Same rule as the
/// web app's `websiteTarget`.
pub fn homepage(raw: &str) -> Option<String> {
    let t = raw.trim();
    let (scheme, rest) = match t.split_once("://") {
        Some((s, r)) if s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https") => {
            (s.to_ascii_lowercase(), r)
        }
        Some(_) => return None,
        None => ("https".to_string(), t),
    };
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    // A trailing dot ("example.co.uk.") is the same domain.
    let host = host.strip_suffix('.').map(str::to_string).unwrap_or(host);
    let ok = host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ':');
    ok.then(|| format!("{scheme}://{host}"))
}

#[derive(Deserialize)]
pub struct Report {
    frn: String,
    url: String,
}

/// POST /api/link-reports {frn, url}: the URL must be one of the firm's
/// stored websites.
pub async fn report(
    State(st): State<AppState>,
    Json(r): Json<Report>,
) -> Result<Response, ApiError> {
    let (frn, url) = (r.frn.trim().to_string(), r.url.trim().to_string());
    if frn.is_empty() || frn.len() > 20 || !frn.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(ApiError::BadRequest(format!("bad FRN {frn:?}")));
    }
    let q = (frn.clone(), url.clone());
    let (name, now) = with_db(&st, move |conn| {
        let name: Option<Option<String>> = conn
            .query_row("SELECT name FROM firm WHERE frn = ?1", [&q.0], |r| r.get(0))
            .optional()?;
        let Some(name) = name else {
            return Err(ApiError::NotFound(format!("no firm with FRN {}", q.0)));
        };
        let stored: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM firm_contact WHERE frn = ?1 AND trim(website) = ?2)",
            [&q.0, &q.1],
            |r| r.get(0),
        )?;
        if !stored {
            return Err(ApiError::BadRequest(
                "that website isn't stored for this firm".into(),
            ));
        }
        let now: String =
            conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')", [], |r| {
                r.get(0)
            })?;
        Ok((name.unwrap_or_default(), now))
    })
    .await?;
    let path = reports_path(&st.db);
    let home = homepage(&url).unwrap_or_default();
    let count = tokio::task::spawn_blocking(move || append(&path, [now, frn, name, url, home]))
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?
        .map_err(|e| ApiError::Internal(format!("{REPORTS_FILE}: {e}")))?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "reported": true, "reports": count })),
    )
        .into_response())
}

/// Appends one row (writing the header first for a new file); returns the
/// number of reports in the file.
fn append(path: &Path, row: [String; 5]) -> std::io::Result<usize> {
    let _guard = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let new = !path.exists() || std::fs::metadata(path)?.len() == 0;
    let mut out = csv::Writer::from_writer(Vec::new());
    if new {
        out.write_record(REPORT_COLUMNS)?;
    }
    out.write_record(row.map(formula_safe))?;
    let bytes = out.into_inner().map_err(|e| e.into_error())?;
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(&bytes)?;
    let text = std::fs::read(path)?;
    Ok(csv::Reader::from_reader(text.as_slice()).records().count())
}

/// GET /api/link-reports.csv: every report so far (the header alone when none).
pub async fn reports_csv(State(st): State<AppState>) -> Result<Response, ApiError> {
    let path = reports_path(&st.db);
    let body = tokio::task::spawn_blocking(move || -> std::io::Result<Vec<u8>> {
        let _guard = WRITE.lock().unwrap_or_else(|e| e.into_inner());
        match std::fs::read(&path) {
            Ok(b) if !b.is_empty() => Ok(b),
            Ok(_) => Ok(format!("{}\n", REPORT_COLUMNS.join(",")).into_bytes()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(format!("{}\n", REPORT_COLUMNS.join(",")).into_bytes())
            }
            Err(e) => Err(e),
        }
    })
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?
    .map_err(|e| ApiError::Internal(format!("{REPORTS_FILE}: {e}")))?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"fca-market-map-link-reports.csv\"",
            ),
        ],
        body,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::homepage;

    #[test]
    fn homepage_is_scheme_and_host_only() {
        for (raw, want) in [
            ("www.isio.com", Some("https://www.isio.com")),
            (
                "  https://www.Isio.com/about-us/?x=1 ",
                Some("https://www.isio.com"),
            ),
            ("http://example.co.uk/contact", Some("http://example.co.uk")),
            ("example.co.uk/", Some("https://example.co.uk")),
            ("two10.co.uk.", Some("https://two10.co.uk")),
            ("javascript:alert(1)", None),
            ("ftp://example.com", None),
            ("not a site", None),
            ("", None),
        ] {
            assert_eq!(homepage(raw).as_deref(), want, "{raw:?}");
        }
    }
}
