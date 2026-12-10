//! Which firms already use Obsidian: the Metabase question "Onboarded firms
//! by FRN", read through one of three sources chosen by `ONBOARDED_SOURCE`:
//!
//! - `mock`: the generated mock list (`ONBOARDED_MOCK_FILE`, default
//!   [`DEFAULT_MOCK_FILE`]) served by the in-process mock Metabase
//!   ([`mock`]) and read with the same HTTP client as `metabase`;
//! - `file`: a JSON or CSV file in the same columns (`ONBOARDED_FILE`);
//! - `metabase`: the real Metabase, `POST {METABASE_URL}/api/card/{METABASE_CARD_ID}/query/json`
//!   with the `x-api-key` header (`METABASE_API_KEY`).
//!
//! The API key is never logged or stored: [`Source`]'s Debug and
//! [`Source::label`] leave it out.

pub mod mock;

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};

pub const DEFAULT_MOCK_FILE: &str = "data/metabase-mock/out/metabase/onboarded-firms.json";
/// Long enough for the question to run (the mock waits 1-2 s).
pub const TIMEOUT: Duration = Duration::from_secs(60);

pub const STATUS_CUSTOMER: &str = "CUSTOMER";
pub const STATUS_SIGNING_UP: &str = "SIGNING_UP";
pub const STATUS_FORMER: &str = "FORMER";
/// Stored for firms with no row in the list.
pub const STATUS_NONE: &str = "NONE";
/// Stored for every firm when the list couldn't be loaded and no previous
/// build had one: not known, so never treated as "not a customer".
pub const STATUS_UNKNOWN: &str = "UNKNOWN";
pub const STATUSES: [&str; 3] = [STATUS_CUSTOMER, STATUS_SIGNING_UP, STATUS_FORMER];

/// One row of the question's reply: exactly its five fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardedRow {
    /// Kept as sent (untrimmed); the join trims it.
    #[serde(deserialize_with = "string_or_number")]
    pub frn: String,
    pub obsidian_status: String,
    pub firm_count: i64,
    pub active_adviser_count: i64,
    pub first_signed_up: String,
}

/// The FRN as text even if a source sends a number: compare FRNs as
/// trimmed strings, never as numbers.
fn string_or_number<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Number(n) => Ok(n.to_string()),
        other => Err(serde::de::Error::custom(format!(
            "frn must be a string, got {other}"
        ))),
    }
}

/// Where the onboarded list comes from.
#[derive(Clone, PartialEq, Eq)]
pub enum Source {
    Mock {
        file: PathBuf,
    },
    File {
        path: PathBuf,
    },
    Metabase {
        url: String,
        card_id: String,
        api_key: String,
    },
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never the key.
        write!(f, "Source({})", self.label())
    }
}

impl Source {
    /// Reads `ONBOARDED_SOURCE` and its settings through `get` (the
    /// environment, after `.env`). Unset or empty: `Ok(None)`.
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Result<Option<Source>, String> {
        let val = |k: &str| {
            get(k)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let Some(kind) = val("ONBOARDED_SOURCE") else {
            return Ok(None);
        };
        let need =
            |k: &str| val(k).ok_or_else(|| format!("ONBOARDED_SOURCE={kind} needs {k} in .env"));
        match kind.to_ascii_lowercase().as_str() {
            "none" | "off" => Ok(None),
            "mock" => Ok(Some(Source::Mock {
                file: PathBuf::from(
                    val("ONBOARDED_MOCK_FILE").unwrap_or_else(|| DEFAULT_MOCK_FILE.into()),
                ),
            })),
            "file" => Ok(Some(Source::File {
                path: PathBuf::from(need("ONBOARDED_FILE")?),
            })),
            "metabase" => Ok(Some(Source::Metabase {
                url: need("METABASE_URL")?,
                card_id: need("METABASE_CARD_ID")?,
                api_key: need("METABASE_API_KEY")?,
            })),
            other => Err(format!(
                "ONBOARDED_SOURCE must be mock, file or metabase (got {other:?})"
            )),
        }
    }

    /// For logs and build_stat: the kind and file, never the key or URL.
    pub fn label(&self) -> String {
        match self {
            Source::Mock { file } => format!("mock ({})", file.display()),
            Source::File { path } => format!("file ({})", path.display()),
            Source::Metabase { card_id, .. } => format!("metabase (card {card_id})"),
        }
    }

    pub fn is_mock(&self) -> bool {
        matches!(self, Source::Mock { .. })
    }

    /// Fetch the whole list once.
    pub async fn fetch(&self) -> Result<Vec<OnboardedRow>, FetchError> {
        match self {
            Source::File { path } => read_file(path),
            Source::Metabase {
                url,
                card_id,
                api_key,
            } => query(url, card_id, api_key).await,
            Source::Mock { file } => {
                let server = mock::MockServer::start(file, mock::Config::default())
                    .await
                    .map_err(FetchError::Mock)?;
                let rows = query(&server.url(), mock::MOCK_CARD_ID, mock::MOCK_API_KEY).await;
                server.stop();
                rows
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum FetchError {
    /// No answer (server off, bad host, timeout).
    Unreachable(String),
    /// 401/403: the API key was refused.
    NotAuthorised,
    /// 404: no such card.
    CardNotFound(String),
    /// Any other HTTP status.
    Http(u16),
    /// The reply or file isn't the expected list.
    Parse(String),
    /// The file couldn't be read.
    File(String),
    /// The in-process mock couldn't start.
    Mock(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let lead = "couldn't load the onboarded list";
        match self {
            FetchError::Unreachable(e) => write!(f, "{lead}: no answer from Metabase ({e})"),
            FetchError::NotAuthorised => write!(
                f,
                "{lead}: not authorised (Metabase refused the API key; check METABASE_API_KEY)"
            ),
            FetchError::CardNotFound(id) => write!(
                f,
                "{lead}: question (card) {id} not found (check METABASE_CARD_ID)"
            ),
            FetchError::Http(s) => write!(f, "{lead}: Metabase answered HTTP {s}"),
            FetchError::Parse(e) => write!(f, "{lead}: unexpected reply: {e}"),
            FetchError::File(e) => write!(f, "{lead}: {e}"),
            FetchError::Mock(e) => write!(f, "{lead}: mock Metabase didn't start: {e}"),
        }
    }
}

impl std::error::Error for FetchError {}

fn query_url(base: &str, card_id: &str) -> String {
    format!(
        "{}/api/card/{}/query/json",
        base.trim_end_matches('/'),
        card_id.trim()
    )
}

/// `POST {base}/api/card/{card_id}/query/json` with `x-api-key`: used for
/// both the mock and the real Metabase.
pub async fn query(
    base: &str,
    card_id: &str,
    api_key: &str,
) -> Result<Vec<OnboardedRow>, FetchError> {
    query_with_timeout(base, card_id, api_key, TIMEOUT).await
}

pub async fn query_with_timeout(
    base: &str,
    card_id: &str,
    api_key: &str,
    timeout: Duration,
) -> Result<Vec<OnboardedRow>, FetchError> {
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| FetchError::Unreachable(e.to_string()))?;
    let resp = client
        .post(query_url(base, card_id))
        .header("x-api-key", api_key)
        .send()
        .await
        // Without the URL: reqwest's error text includes it.
        .map_err(|e| FetchError::Unreachable(describe(e)))?;
    match resp.status().as_u16() {
        200 => {}
        401 | 403 => return Err(FetchError::NotAuthorised),
        404 => return Err(FetchError::CardNotFound(card_id.trim().to_string())),
        s => return Err(FetchError::Http(s)),
    }
    let body = resp
        .bytes()
        .await
        .map_err(|e| FetchError::Unreachable(describe(e)))?;
    parse_json(&body)
}

fn describe(e: reqwest::Error) -> String {
    if e.is_timeout() {
        "timed out".into()
    } else if e.is_connect() {
        "connection refused or host not found: is the server running?".into()
    } else {
        e.without_url().to_string()
    }
}

pub fn parse_json(bytes: &[u8]) -> Result<Vec<OnboardedRow>, FetchError> {
    serde_json::from_slice(bytes).map_err(|e| FetchError::Parse(e.to_string()))
}

/// A JSON (array of rows) or CSV (header row with the five columns) file.
pub fn read_file(path: &Path) -> Result<Vec<OnboardedRow>, FetchError> {
    let bytes = std::fs::read(path)
        .map_err(|e| FetchError::File(format!("reading {}: {e}", path.display())))?;
    let is_csv = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"));
    if !is_csv {
        return parse_json(&bytes);
    }
    // Read every column as text, so an FRN like "012345" keeps its zero.
    let bad = |e: String| FetchError::Parse(format!("{}: {e}", path.display()));
    let mut rdr = csv::Reader::from_reader(bytes.as_slice());
    let headers = rdr.headers().map_err(|e| bad(e.to_string()))?.clone();
    let col = |name: &str| {
        headers
            .iter()
            .position(|h| h.trim() == name)
            .ok_or_else(|| bad(format!("no {name} column")))
    };
    let cols = [
        col("frn")?,
        col("obsidian_status")?,
        col("firm_count")?,
        col("active_adviser_count")?,
        col("first_signed_up")?,
    ];
    let mut rows = Vec::new();
    for (i, rec) in rdr.records().enumerate() {
        let rec = rec.map_err(|e| bad(e.to_string()))?;
        let get = |c: usize| rec.get(cols[c]).unwrap_or("");
        let num = |c: usize| {
            get(c)
                .trim()
                .parse::<i64>()
                .map_err(|_| bad(format!("row {}: {:?} isn't a number", i + 1, get(c))))
        };
        rows.push(OnboardedRow {
            frn: get(0).to_string(),
            obsidian_status: get(1).to_string(),
            firm_count: num(2)?,
            active_adviser_count: num(3)?,
            first_signed_up: get(4).to_string(),
        });
    }
    Ok(rows)
}

#[cfg(test)]
mod tests;
