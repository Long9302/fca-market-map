//! Seed JSON (data/gtm-firms-firm-only.json) records.
//!
//! Every scalar field is read leniently: strings, numbers, null or a missing
//! key are all accepted, and blank strings become `None` via [`non_empty`].

use serde::{Deserialize, Deserializer};
use serde_json::Value;

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SeedFirm {
    #[serde(deserialize_with = "flex")]
    pub regulatory_number: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub name: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub regulatory_status: Option<String>,
    pub network: Option<SeedNetwork>,
    #[serde(deserialize_with = "flex")]
    pub fca_url: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub address: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub city: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub postcode: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub latitude: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub longitude: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub phone: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub website: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub linked_in: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub year_founded: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub employee_count: Option<String>,
    #[serde(deserialize_with = "flex_list")]
    pub services: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SeedNetwork {
    #[serde(deserialize_with = "flex")]
    pub name: Option<String>,
    #[serde(deserialize_with = "flex")]
    pub regulatory_number: Option<String>,
}

/// The one place blank strings become NULL: trims, and returns `None` if empty.
pub fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn scalar(v: Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => non_empty(&s),
        Value::Number(n) => Some(n.to_string()),
        other => non_empty(&other.to_string()),
    }
}

fn flex<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<Value>::deserialize(d)?.and_then(scalar))
}

fn flex_list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match Option::<Value>::deserialize(d)? {
        Some(Value::Array(items)) => items.into_iter().filter_map(scalar).collect(),
        Some(v) => scalar(v).into_iter().collect(),
        None => Vec::new(),
    })
}
