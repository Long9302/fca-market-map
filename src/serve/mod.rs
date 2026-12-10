//! `serve` command: read-only JSON API over data/market.sqlite, plus the
//! built front end (web/dist) when it exists.
//!
//! The database is opened read-only for each request, so a rebuild that
//! swaps the file in is picked up without restarting.

mod api;
mod changes;
pub mod checkins;
pub mod filters;
mod nearby;
pub mod notifications;
mod obsidian;
mod people;
mod person;
pub mod size;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::{Connection, OpenFlags};
use tower_http::services::{ServeDir, ServeFile};

/// Localhost only: the API is never exposed on other interfaces.
pub const HOST: [u8; 4] = [127, 0, 0, 1];

#[derive(Clone)]
pub struct AppState {
    db: Arc<PathBuf>,
    /// MOVEMENT_ENABLED=true at startup: movements are served from the real
    /// database (once it has people data). The demo database always is.
    movement_enabled: bool,
    /// ADVISER_MOVES_ENABLED at startup; None: on for a mock database only.
    adviser_moves: Option<bool>,
}

/// MOVEMENT_ENABLED from the environment (or .env): true only if "true".
pub fn movement_enabled_from_env() -> bool {
    std::env::var("MOVEMENT_ENABLED").is_ok_and(|v| v.trim().eq_ignore_ascii_case("true"))
}

#[cfg(test)]
pub fn router(db: PathBuf, static_dir: Option<&Path>, movement_enabled: bool) -> Router {
    router_with(db, static_dir, movement_enabled, None)
}

/// [`router`] with the ADVISER_MOVES_ENABLED setting.
pub fn router_with(
    db: PathBuf,
    static_dir: Option<&Path>,
    movement_enabled: bool,
    adviser_moves: Option<bool>,
) -> Router {
    let state = AppState {
        db: Arc::new(db),
        movement_enabled,
        adviser_moves,
    };
    let api = Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .route("/api/search", get(api::search))
        .route("/api/firms/{frn}", get(api::firm))
        .route("/api/firms/{frn}/nearby", get(nearby::nearby))
        .route("/api/map", get(api::map))
        .route("/api/areas", get(api::areas))
        .route("/api/overview", get(api::overview))
        .route("/api/prospects", get(api::prospects))
        .route("/api/filters", get(api::filter_options))
        .route("/api/export.csv", get(api::export_csv))
        .route("/api/people.csv", get(person::people_csv))
        .route("/api/people/{irn}", get(person::person))
        .route("/api/movements", get(people::movements))
        .route("/api/movements/summary", get(people::movements_summary))
        .route("/api/meta", get(people::meta))
        .route("/api/notifications", get(notifications::notifications))
        .route("/api/checkins", get(checkins::checkins))
        .route("/api", get(api_not_found))
        .route("/api/{*rest}", get(api_not_found))
        .with_state(state);
    match static_dir.filter(|d| d.is_dir()) {
        Some(dir) => api
            .fallback_service(ServeDir::new(dir).fallback(ServeFile::new(dir.join("index.html")))),
        None => api,
    }
}

pub async fn run(db: PathBuf, port: u16, static_dir: &Path) -> std::io::Result<()> {
    if !db.exists() {
        tracing::warn!("{} not found yet: run `make build`", db.display());
    }
    if static_dir.is_dir() {
        tracing::info!("serving front end from {}", static_dir.display());
    } else {
        tracing::info!("{} not built: API only", static_dir.display());
    }
    let movement_enabled = movement_enabled_from_env();
    tracing::info!("MOVEMENT_ENABLED: {movement_enabled}");
    let adviser_moves = notifications::adviser_moves_from_env();
    tracing::info!(
        "ADVISER_MOVES_ENABLED: {}",
        adviser_moves.map_or("unset (on for mock data only)".to_string(), |b| b
            .to_string())
    );
    let app = router_with(db, Some(static_dir), movement_enabled, adviser_moves);
    let addr = SocketAddr::from((HOST, port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("serving on http://{addr}");
    axum::serve(listener, app).await
}

async fn api_not_found() -> ApiError {
    ApiError::NotFound("no such endpoint".into())
}

#[derive(Debug)]
pub enum ApiError {
    BadRequest(String),
    NotFound(String),
    NoDatabase(PathBuf),
    Internal(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            ApiError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            ApiError::NotFound(m) => (StatusCode::NOT_FOUND, m),
            ApiError::NoDatabase(p) => (
                StatusCode::SERVICE_UNAVAILABLE,
                format!("{} not found: run `make build` first", p.display()),
            ),
            ApiError::Internal(m) => {
                tracing::error!("{m}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal error".into())
            }
        };
        (status, Json(serde_json::json!({ "error": msg }))).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        ApiError::Internal(format!("database: {e}"))
    }
}

/// Open the database read-only (fresh for each request) and run `f` on a
/// blocking thread.
async fn with_db<T, F>(state: &AppState, f: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(&Connection) -> Result<T, ApiError> + Send + 'static,
{
    let path = state.db.clone();
    tokio::task::spawn_blocking(move || {
        if !path.exists() {
            return Err(ApiError::NoDatabase(path.to_path_buf()));
        }
        let conn = Connection::open_with_flags(
            path.as_path(),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        ensure_obsidian_tables(&conn)?;
        f(&conn)
    })
    .await
    .map_err(|e| ApiError::Internal(format!("worker: {e}")))?
}

/// Databases built before the Obsidian status existed have no
/// obsidian_status table: give this (read-only) connection empty temporary
/// ones, so queries can always join it.
pub(crate) fn ensure_obsidian_tables(conn: &Connection) -> rusqlite::Result<()> {
    let have: i64 = conn.query_row(
        "SELECT COUNT(*) FROM main.sqlite_master WHERE type = 'table' AND name = 'obsidian_status'",
        [],
        |r| r.get(0),
    )?;
    if have == 0 {
        conn.execute_batch(
            "CREATE TEMP TABLE obsidian_status (frn TEXT PRIMARY KEY, status TEXT NOT NULL,
                 firm_count INTEGER NOT NULL, active_adviser_count INTEGER NOT NULL, first_signed_up TEXT);
             CREATE TEMP TABLE obsidian_unmatched (frn TEXT PRIMARY KEY, status TEXT NOT NULL,
                 firm_count INTEGER NOT NULL, active_adviser_count INTEGER NOT NULL, first_signed_up TEXT);",
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
