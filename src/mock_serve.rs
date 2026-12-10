//! `mock-serve` command: serve the generated mock FCA Register
//! (data/mock-fca, from `make mock-data`) on 127.0.0.1 only, routing by its
//! wiremock stub mappings, so no Java wiremock is needed.
//!
//! Supported from the wiremock mapping format (what the generator writes):
//! `priority` (lower wins; default 5), `request.method`, `request.urlPath`
//! (exact) or `request.urlPathPattern` (regex over the whole path),
//! `request.queryParameters` with `equalTo` (and `caseInsensitive`), and
//! `response.status`, `response.bodyFileName` (under `__files/`),
//! `response.jsonBody` and `response.headers`. Extra query parameters are
//! ignored, as in wiremock. A request no mapping matches gets a 404.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use regex::Regex;
use serde_json::Value;

/// Localhost only, like `serve`.
pub const HOST: [u8; 4] = [127, 0, 0, 1];
pub const DEFAULT_PORT: u16 = 4010;
/// wiremock's default priority.
const DEFAULT_PRIORITY: i64 = 5;

#[derive(Debug)]
enum PathMatch {
    Exact(String),
    Pattern(Regex),
}

#[derive(Debug)]
struct QueryMatch {
    name: String,
    equal_to: String,
    case_insensitive: bool,
}

#[derive(Debug)]
enum MockBody {
    File(String),
    Json(Value),
    Empty,
}

#[derive(Debug)]
struct Mapping {
    priority: i64,
    method: Option<String>,
    path: PathMatch,
    query: Vec<QueryMatch>,
    status: u16,
    body: MockBody,
    headers: Vec<(String, String)>,
}

impl Mapping {
    fn matches(&self, method: &Method, query: &[(String, String)]) -> bool {
        if let Some(m) = &self.method
            && m != "ANY"
            && !m.eq_ignore_ascii_case(method.as_str())
        {
            return false;
        }
        self.query.iter().all(|q| {
            query.iter().any(|(k, v)| {
                k == &q.name
                    && if q.case_insensitive {
                        v.to_lowercase() == q.equal_to.to_lowercase()
                    } else {
                        v == &q.equal_to
                    }
            })
        })
    }
}

/// The mappings, indexed by exact path; patterns are checked in turn.
#[derive(Debug, Default)]
pub struct Mappings {
    exact: HashMap<String, Vec<Mapping>>,
    patterns: Vec<Mapping>,
}

impl Mappings {
    pub fn len(&self) -> usize {
        self.exact.values().map(Vec::len).sum::<usize>() + self.patterns.len()
    }

    /// Read every `*.json` in `dir`: `{"mappings": [...]}` or one mapping.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| format!("reading {}: {e}", dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        let mut out = Mappings::default();
        for file in files {
            let text = std::fs::read_to_string(&file)
                .map_err(|e| format!("reading {}: {e}", file.display()))?;
            let v: Value = serde_json::from_str(&text)
                .map_err(|e| format!("parsing {}: {e}", file.display()))?;
            let list = match v.get("mappings") {
                Some(Value::Array(a)) => a.clone(),
                _ => vec![v],
            };
            for m in list {
                out.add(parse_mapping(&m).map_err(|e| format!("{}: {e}", file.display()))?);
            }
        }
        Ok(out)
    }

    fn add(&mut self, m: Mapping) {
        match &m.path {
            PathMatch::Exact(p) => self.exact.entry(p.clone()).or_default().push(m),
            PathMatch::Pattern(_) => self.patterns.push(m),
        }
    }

    /// The matching mapping with the lowest priority number (the first one
    /// loaded on a tie).
    fn find(&self, method: &Method, path: &str, query: &[(String, String)]) -> Option<&Mapping> {
        let exact = self.exact.get(path).into_iter().flatten();
        let patterns = self.patterns.iter().filter(|m| match &m.path {
            PathMatch::Pattern(re) => re.is_match(path),
            PathMatch::Exact(_) => false,
        });
        exact
            .chain(patterns)
            .filter(|m| m.matches(method, query))
            .min_by_key(|m| m.priority)
    }
}

fn parse_mapping(m: &Value) -> Result<Mapping, String> {
    let req = m.get("request").ok_or("mapping without request")?;
    let res = m.get("response").ok_or("mapping without response")?;
    let path = if let Some(p) = req.get("urlPath").and_then(Value::as_str) {
        PathMatch::Exact(p.to_string())
    } else if let Some(p) = req.get("urlPathPattern").and_then(Value::as_str) {
        PathMatch::Pattern(Regex::new(&format!("^(?:{p})$")).map_err(|e| e.to_string())?)
    } else {
        return Err("mapping needs urlPath or urlPathPattern".into());
    };
    let mut query = Vec::new();
    if let Some(Value::Object(qs)) = req.get("queryParameters") {
        for (name, rule) in qs {
            let equal_to = rule
                .get("equalTo")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("query parameter {name}: only equalTo is supported"))?;
            query.push(QueryMatch {
                name: name.clone(),
                equal_to: equal_to.to_string(),
                case_insensitive: rule
                    .get("caseInsensitive")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            });
        }
    }
    let body = if let Some(f) = res.get("bodyFileName").and_then(Value::as_str) {
        MockBody::File(f.to_string())
    } else if let Some(j) = res.get("jsonBody") {
        MockBody::Json(j.clone())
    } else {
        MockBody::Empty
    };
    let headers = res
        .get("headers")
        .and_then(Value::as_object)
        .map(|h| {
            h.iter()
                .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                .collect()
        })
        .unwrap_or_default();
    Ok(Mapping {
        priority: m
            .get("priority")
            .and_then(Value::as_i64)
            .unwrap_or(DEFAULT_PRIORITY),
        method: req.get("method").and_then(Value::as_str).map(String::from),
        path,
        query,
        status: res.get("status").and_then(Value::as_u64).unwrap_or(200) as u16,
        body,
        headers,
    })
}

#[derive(Clone)]
struct MockState {
    files: Arc<PathBuf>,
    mappings: Arc<Mappings>,
}

/// A body file path, kept inside `__files`.
fn body_path(files: &Path, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel);
    rel.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then(|| files.join(rel))
}

async fn handle(
    State(st): State<MockState>,
    method: Method,
    uri: Uri,
    Query(query): Query<Vec<(String, String)>>,
) -> Response {
    let Some(m) = st.mappings.find(&method, uri.path(), &query) else {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "no mock mapping for this request" })),
        )
            .into_response();
    };
    let body = match &m.body {
        MockBody::Empty => Vec::new(),
        MockBody::Json(v) => serde_json::to_vec_pretty(v).unwrap_or_default(),
        MockBody::File(rel) => {
            let Some(path) = body_path(&st.files, rel) else {
                return (StatusCode::INTERNAL_SERVER_ERROR, "bad bodyFileName").into_response();
            };
            match tokio::fs::read(&path).await {
                Ok(b) => b,
                Err(e) => {
                    tracing::error!("{}: {e}", path.display());
                    return (StatusCode::INTERNAL_SERVER_ERROR, "mock body file missing")
                        .into_response();
                }
            }
        }
    };
    let mut resp = Response::new(Body::from(body));
    *resp.status_mut() = StatusCode::from_u16(m.status).unwrap_or(StatusCode::OK);
    for (k, v) in &m.headers {
        if let (Ok(k), Ok(v)) = (HeaderName::try_from(k.as_str()), HeaderValue::from_str(v)) {
            resp.headers_mut().insert(k, v);
        }
    }
    resp
}

/// The router for a generated mock folder (`mappings/`, `__files/`).
pub fn router(dir: &Path) -> Result<(Router, usize), String> {
    let mappings = Mappings::load(&dir.join("mappings"))?;
    let n = mappings.len();
    let state = MockState {
        files: Arc::new(dir.join("__files")),
        mappings: Arc::new(mappings),
    };
    Ok((Router::new().fallback(handle).with_state(state), n))
}

pub async fn run(dir: PathBuf, port: u16) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.join("manifest.json").exists() {
        return Err(format!(
            "{} has no manifest.json: run `make mock-data` first",
            dir.display()
        )
        .into());
    }
    let (app, n) = router(&dir)?;
    let addr = SocketAddr::from((HOST, port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(
        "mock FCA Register (test data) from {}: {n} mappings on http://{addr}/services/V0.1/",
        dir.display()
    );
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A tiny mock folder: one firm with two AR pages, a search, fallbacks.
    fn mock_dir() -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "fca-mock-serve-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&d);
        let files = d.join("__files/services/V0.1");
        fs::create_dir_all(files.join("Firm/195351/AR")).unwrap();
        fs::create_dir_all(files.join("Search/firm")).unwrap();
        fs::create_dir_all(d.join("mappings")).unwrap();
        fs::write(
            files.join("Firm/195351.json"),
            r#"{"Data":[{"FRN":"195351"}]}"#,
        )
        .unwrap();
        fs::write(files.join("Firm/195351/AR/page-1.json"), r#"{"page":"1"}"#).unwrap();
        fs::write(files.join("Firm/195351/AR/page-2.json"), r#"{"page":"2"}"#).unwrap();
        fs::write(files.join("Search/firm/wealth.json"), r#"{"q":"wealth"}"#).unwrap();
        fs::write(d.join("manifest.json"), r#"{"mock":true}"#).unwrap();
        let file = |p: &str, f: &str, q: Value, prio: i64| {
            serde_json::json!({ "priority": prio,
                "request": { "method": "GET", "urlPath": p, "queryParameters": q },
                "response": { "status": 200, "bodyFileName": f,
                              "headers": { "Content-Type": "application/json" } } })
        };
        let mappings = serde_json::json!({ "mappings": [
            file("/services/V0.1/Firm/195351", "services/V0.1/Firm/195351.json", serde_json::json!({}), 1),
            file("/services/V0.1/Firm/195351/AR", "services/V0.1/Firm/195351/AR/page-1.json",
                 serde_json::json!({ "pgnp": { "equalTo": "1" } }), 1),
            file("/services/V0.1/Firm/195351/AR", "services/V0.1/Firm/195351/AR/page-2.json",
                 serde_json::json!({ "pgnp": { "equalTo": "2" } }), 1),
            file("/services/V0.1/Firm/195351/AR", "services/V0.1/Firm/195351/AR/page-1.json",
                 serde_json::json!({}), 5),
            file("/services/V0.1/Search", "services/V0.1/Search/firm/wealth.json",
                 serde_json::json!({ "q": { "equalTo": "Wealth", "caseInsensitive": true },
                                     "type": { "equalTo": "firm" } }), 1),
        ]});
        fs::write(d.join("mappings/firms.json"), mappings.to_string()).unwrap();
        let fallbacks = serde_json::json!({ "mappings": [
            { "priority": 100, "request": { "method": "GET", "urlPathPattern": "/services/V0\\.1/Firm/[^/]+(/.*)?" },
              "response": { "status": 200, "jsonBody": { "Status": "FSR-API-02-01-00", "Data": null } } },
            { "priority": 100, "request": { "method": "GET", "urlPath": "/services/V0.1/Search" },
              "response": { "status": 404, "jsonBody": { "Data": null } } },
        ]});
        fs::write(d.join("mappings/fallbacks.json"), fallbacks.to_string()).unwrap();
        d
    }

    /// Serve `app` on a free local port; returns its base URL.
    async fn start(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind(SocketAddr::from((HOST, 0)))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    async fn get(base: &str, uri: &str) -> (u16, String) {
        let resp = reqwest::get(format!("{base}{uri}")).await.unwrap();
        (resp.status().as_u16(), resp.text().await.unwrap())
    }

    #[test]
    fn binds_localhost_only() {
        assert_eq!(
            std::net::Ipv4Addr::from(HOST),
            std::net::Ipv4Addr::LOCALHOST
        );
    }

    #[tokio::test]
    async fn routes_by_path_and_query() {
        let d = mock_dir();
        let (app, n) = router(&d).unwrap();
        assert_eq!(n, 7);
        let app = start(app).await;
        assert_eq!(
            get(&app, "/services/V0.1/Firm/195351").await,
            (200, r#"{"Data":[{"FRN":"195351"}]}"#.into())
        );
        // pgnp picks the page; no pgnp is page 1; extra parameters ignored.
        assert_eq!(
            get(&app, "/services/V0.1/Firm/195351/AR?pgnp=2").await.1,
            r#"{"page":"2"}"#
        );
        assert_eq!(
            get(&app, "/services/V0.1/Firm/195351/AR?pgnp=1").await.1,
            r#"{"page":"1"}"#
        );
        assert_eq!(
            get(&app, "/services/V0.1/Firm/195351/AR").await.1,
            r#"{"page":"1"}"#
        );
        assert_eq!(
            get(&app, "/services/V0.1/Firm/195351/AR?pgnp=2&x=1")
                .await
                .1,
            r#"{"page":"2"}"#
        );
        // q is case-insensitive; type must match.
        assert_eq!(
            get(&app, "/services/V0.1/Search?q=wealth&type=firm")
                .await
                .0,
            200
        );
        assert_eq!(
            get(&app, "/services/V0.1/Search?type=firm&q=WEALTH")
                .await
                .0,
            200
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[tokio::test]
    async fn unknown_numbers_are_null_and_unmatched_searches_404() {
        let d = mock_dir();
        let app = start(router(&d).unwrap().0).await;
        // Unknown FRN, and a page past the end: 200 with Data null.
        for uri in [
            "/services/V0.1/Firm/000000",
            "/services/V0.1/Firm/000000/Address",
            "/services/V0.1/Firm/195351/AR?pgnp=9",
        ] {
            let (status, body) = get(&app, uri).await;
            assert_eq!(status, 200, "{uri}");
            let v: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(v["Data"], Value::Null, "{uri}");
        }
        assert_eq!(
            get(&app, "/services/V0.1/Search?q=zzzz&type=firm").await.0,
            404
        );
        assert_eq!(
            get(&app, "/services/V0.1/Search?q=wealth&type=individual")
                .await
                .0,
            404
        );
        // Nothing maps it at all.
        assert_eq!(get(&app, "/elsewhere").await.0, 404);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn body_files_stay_inside_files() {
        let f = Path::new("/x/__files");
        assert!(body_path(f, "services/V0.1/Firm/1.json").is_some());
        assert!(body_path(f, "../secret.json").is_none());
        assert!(body_path(f, "/etc/passwd").is_none());
    }
}
