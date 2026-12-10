//! Mock Metabase (made-up test data): answers
//! `POST /api/card/{id}/query/json` with the generated onboarded list, on
//! 127.0.0.1 only. A missing or wrong `x-api-key` gets 401
//! `Unauthenticated`; any other card ID gets 404; a good request waits
//! 1-2 seconds first, as the real question takes a moment to run.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;

/// Localhost only, like `serve` and `mock-serve`.
pub const HOST: [u8; 4] = [127, 0, 0, 1];
pub const DEFAULT_PORT: u16 = 4020;
/// The mock's card ID and key: test values, not secrets.
pub const MOCK_CARD_ID: &str = "1";
pub const MOCK_API_KEY: &str = "mock-metabase-key";

#[derive(Debug, Clone)]
pub struct Config {
    pub card_id: String,
    pub api_key: String,
    /// The delay before a good reply is picked from this range.
    pub delay_min: Duration,
    pub delay_max: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            card_id: MOCK_CARD_ID.into(),
            api_key: MOCK_API_KEY.into(),
            delay_min: Duration::from_millis(1000),
            delay_max: Duration::from_millis(2000),
        }
    }
}

struct Mock {
    body: Vec<u8>,
    config: Config,
}

/// Reads and checks the list (a JSON array of rows) and routes it.
pub fn router(file: &Path, config: Config) -> Result<Router, String> {
    let body = std::fs::read(file).map_err(|e| {
        format!(
            "reading {}: {e} (run `make metabase-mock-data`)",
            file.display()
        )
    })?;
    super::parse_json(&body).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(Router::new()
        .route("/api/card/{id}/query/json", post(query))
        .with_state(Arc::new(Mock { body, config })))
}

fn delay(c: &Config) -> Duration {
    let span = c.delay_max.saturating_sub(c.delay_min).as_millis() as u64;
    if span == 0 {
        return c.delay_min;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    c.delay_min + Duration::from_millis(nanos % (span + 1))
}

async fn query(
    State(m): State<Arc<Mock>>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
) -> Response {
    let key_ok = headers
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|k| k == m.config.api_key);
    if !key_ok {
        return (StatusCode::UNAUTHORIZED, "Unauthenticated").into_response();
    }
    if id != m.config.card_id {
        return (StatusCode::NOT_FOUND, "Not found.").into_response();
    }
    tokio::time::sleep(delay(&m.config)).await;
    ([(header::CONTENT_TYPE, "application/json")], m.body.clone()).into_response()
}

/// A mock running in this process (for `ONBOARDED_SOURCE=mock` and tests).
pub struct MockServer {
    addr: SocketAddr,
    task: tokio::task::JoinHandle<()>,
}

impl MockServer {
    /// Starts on a free 127.0.0.1 port.
    pub async fn start(file: &Path, config: Config) -> Result<MockServer, String> {
        let app = router(file, config)?;
        let listener = tokio::net::TcpListener::bind(SocketAddr::from((HOST, 0)))
            .await
            .map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Ok(MockServer { addr, task })
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn stop(self) {
        self.task.abort();
    }
}

/// `fca-map mock-metabase`: serve until stopped.
pub async fn run(file: &Path, port: u16, config: Config) -> Result<(), Box<dyn std::error::Error>> {
    let card = config.card_id.clone();
    let app = router(file, config)?;
    let addr = SocketAddr::from((HOST, port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    // The key isn't printed: pass it with --api-key or use the mock default.
    println!(
        "Mock Metabase (made-up test data) on http://{addr}: POST /api/card/{card}/query/json serving {}",
        file.display()
    );
    axum::serve(listener, app).await?;
    Ok(())
}
