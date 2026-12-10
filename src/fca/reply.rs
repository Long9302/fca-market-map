//! Parsing FCA Register API V0.1 replies.
//!
//! Every reply is `{Status, ResultInfo, Message, Data}`. `Data` is an array
//! for most endpoints, an object for `/AR` and `/Permissions`, and null for
//! an unknown FRN or IRN. Every value is a string: numbers ("12"), booleans
//! ("true"), dates ("dd/MM/yyyy", or "dd/MM/yyyy HH:mm") and "" for empty,
//! which these helpers turn into `None`. Paging follows `ResultInfo.Next`.
//! Shapes follow tests/fixtures/fca (the kit's samples).

use serde_json::{Map, Value};

/// The register's own prefix for API paths; `Next` URLs carry it.
const VERSION_PATH: &str = "/services/V0.1/";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResultInfo {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub total_count: Option<u64>,
    /// `Next` as given (an absolute URL on the register).
    pub next: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub status: Option<String>,
    pub message: Option<String>,
    pub info: ResultInfo,
    pub data: Value,
}

/// Parse a reply body. `None` if it isn't a JSON object.
pub fn parse(body: &str) -> Option<Reply> {
    let v: Value = serde_json::from_str(body).ok()?;
    let o = v.as_object()?;
    let info = o.get("ResultInfo").map(result_info).unwrap_or_default();
    Some(Reply {
        status: text(o.get("Status")),
        message: text(o.get("Message")),
        info,
        data: o.get("Data").cloned().unwrap_or(Value::Null),
    })
}

fn result_info(v: &Value) -> ResultInfo {
    ResultInfo {
        page: number(v.get("page")).and_then(|n| u32::try_from(n).ok()),
        per_page: number(v.get("per_page")).and_then(|n| u32::try_from(n).ok()),
        total_count: number(v.get("total_count")).and_then(|n| u64::try_from(n).ok()),
        next: text(v.get("Next")),
    }
}

impl Reply {
    /// Data's records: the array, or nothing (null or an object).
    pub fn records(&self) -> &[Value] {
        self.data.as_array().map(Vec::as_slice).unwrap_or(&[])
    }

    /// Data as an object (/AR, /Permissions).
    pub fn object(&self) -> Option<&Map<String, Value>> {
        self.data.as_object()
    }

    /// No data: null, an empty array, or an object whose values are all
    /// null or empty (an /AR page with both lists null, like firm-ar-08).
    pub fn is_empty(&self) -> bool {
        is_blank(&self.data)
    }

    /// The path (relative to the API base, e.g. "Firm/1/AR?pgnp=2") of the
    /// next page, if there is one and this page had data. The register's
    /// host in `Next` is dropped, so paging stays on the base URL in use.
    pub fn next_path(&self) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        api_path(self.info.next.as_deref()?)
    }
}

pub fn is_blank(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.values().all(is_blank),
        _ => false,
    }
}

/// The part of a register URL after "/services/V0.1/", with its query.
pub fn api_path(url: &str) -> Option<String> {
    let i = url.find(VERSION_PATH)?;
    let rest = &url[i + VERSION_PATH.len()..];
    (!rest.is_empty()).then(|| rest.to_string())
}

/// Whether a paged reply is the last page: not a 200, not a reply, no data,
/// or no `ResultInfo.Next`. Returns the next page's path otherwise.
pub fn next_page(status: u16, body: &str) -> Option<String> {
    if status != 200 {
        return None;
    }
    parse(body)?.next_path()
}

// ---------- values ----------

/// A trimmed string; "" (or only spaces), null and missing are `None`.
/// Numbers and booleans become their text.
pub fn text(v: Option<&Value>) -> Option<String> {
    let s = match v? {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => return None,
    };
    (!s.is_empty()).then_some(s)
}

/// A field of a record (see [`text`]).
pub fn field(rec: &Value, key: &str) -> Option<String> {
    text(rec.get(key))
}

/// A whole number, from "12" or 12.
pub fn number(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// A yes/no, from "true"/"false", "Yes"/"No", "Y"/"N" or a JSON boolean.
pub fn flag(v: Option<&Value>) -> Option<bool> {
    match v? {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" | "y" => Some(true),
            "false" | "no" | "n" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// "dd/MM/yyyy" (optionally followed by a time) as ISO "yyyy-mm-dd".
/// Anything else is `None`.
pub fn date(v: Option<&Value>) -> Option<String> {
    iso_date(&text(v)?)
}

pub fn iso_date(s: &str) -> Option<String> {
    let day_part = s.split_whitespace().next()?;
    let mut it = day_part.split('/');
    let (d, m, y) = (it.next()?, it.next()?, it.next()?);
    if it.next().is_some() || d.len() > 2 || m.len() > 2 || y.len() != 4 {
        return None;
    }
    let (d, m, y): (u32, u32, u32) = (d.parse().ok()?, m.parse().ok()?, y.parse().ok()?);
    if !(1..=31).contains(&d) || !(1..=12).contains(&m) || y < 1800 {
        return None;
    }
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

// ---------- endpoints ----------

/// `Firm/{FRN}`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FirmDetails {
    pub frn: Option<String>,
    pub name: Option<String>,
    pub status: Option<String>,
    pub business_type: Option<String>,
    pub companies_house_number: Option<String>,
    /// "Status Effective Date", ISO.
    pub status_effective_date: Option<String>,
    pub client_money_permission: Option<String>,
}

/// The firm in a `Firm/{FRN}` reply; `None` for an unknown FRN.
pub fn firm_details(r: &Reply) -> Option<FirmDetails> {
    let rec = r.records().first()?;
    Some(FirmDetails {
        frn: field(rec, "FRN"),
        name: field(rec, "Organisation Name"),
        status: field(rec, "Status"),
        business_type: field(rec, "Business Type"),
        companies_house_number: field(rec, "Companies House Number"),
        status_effective_date: date(rec.get("Status Effective Date")),
        client_money_permission: field(rec, "Client Money Permission"),
    })
}

/// One of a firm's addresses (`Firm/{FRN}/Address`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Address {
    pub address_type: Option<String>,
    /// Address Line 1..4, non-empty ones.
    pub lines: Vec<String>,
    pub town: Option<String>,
    pub county: Option<String>,
    pub postcode: Option<String>,
    pub country: Option<String>,
    pub phone: Option<String>,
    /// As given: usually without a scheme ("www.example.co.uk").
    pub website: Option<String>,
}

pub const PRINCIPAL_PLACE: &str = "Principal Place of Business";

pub fn addresses(r: &Reply) -> Vec<Address> {
    r.records()
        .iter()
        .map(|rec| Address {
            address_type: field(rec, "Address Type"),
            lines: (1..=4)
                .filter_map(|i| field(rec, &format!("Address Line {i}")))
                .collect(),
            town: field(rec, "Town"),
            county: field(rec, "County"),
            postcode: field(rec, "Postcode"),
            country: field(rec, "Country"),
            phone: field(rec, "Phone Number"),
            website: field(rec, "Website Address"),
        })
        .collect()
}

/// A permission and its limitations (`Firm/{FRN}/Permissions`: Data is an
/// object of permission name to a list of `{label: [values]}`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Permission {
    pub name: String,
    pub customer_types: Vec<String>,
    pub investment_types: Vec<String>,
    /// Other `{label: [values]}` entries, as "label: value".
    pub other: Vec<String>,
}

pub fn permissions(r: &Reply) -> Vec<Permission> {
    let Some(o) = r.object() else {
        return Vec::new();
    };
    o.iter()
        .filter(|(name, _)| !name.trim().is_empty())
        .map(|(name, detail)| {
            let mut p = Permission {
                name: name.trim().to_string(),
                ..Default::default()
            };
            for entry in detail.as_array().into_iter().flatten() {
                for (label, values) in entry.as_object().into_iter().flatten() {
                    let values: Vec<String> = match values {
                        Value::Array(a) => a.iter().filter_map(|v| text(Some(v))).collect(),
                        v => text(Some(v)).into_iter().collect(),
                    };
                    match label.as_str() {
                        "Customer Type" => p.customer_types.extend(values),
                        "Investment Type" => p.investment_types.extend(values),
                        _ => p
                            .other
                            .extend(values.into_iter().map(|v| format!("{label}: {v}"))),
                    }
                }
            }
            p
        })
        .collect()
}

/// A current or previous name (`Firm/{FRN}/Names`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FirmName {
    pub name: String,
    /// "Trading", "Registered", ...
    pub status: Option<String>,
    pub effective_from: Option<String>,
    pub effective_to: Option<String>,
    pub current: bool,
}

/// Data: `[{"Current Names": [...], "Previous Names": [...]}]`; flat
/// records with a Name are read too.
pub fn names(r: &Reply) -> Vec<FirmName> {
    let read = |rec: &Value, current: bool| {
        field(rec, "Name").map(|name| FirmName {
            name,
            status: field(rec, "Status"),
            effective_from: date(rec.get("Effective From")),
            effective_to: date(rec.get("Effective To")),
            current,
        })
    };
    let mut out = Vec::new();
    for rec in r.records() {
        let grouped = ["Current Names", "Previous Names"]
            .iter()
            .any(|k| rec.get(*k).is_some());
        if grouped {
            for (key, current) in [("Current Names", true), ("Previous Names", false)] {
                for n in rec.get(key).and_then(Value::as_array).into_iter().flatten() {
                    out.extend(read(n, current));
                }
            }
        } else {
            out.extend(read(rec, field(rec, "Effective To").is_none()));
        }
    }
    out
}

/// A person on a firm's list (`Firm/{FRN}/Individuals`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListedPerson {
    pub irn: String,
    pub name: Option<String>,
    /// e.g. "Approved by regulator".
    pub status: Option<String>,
}

pub fn individuals(r: &Reply) -> Vec<ListedPerson> {
    r.records()
        .iter()
        .filter_map(|rec| {
            Some(ListedPerson {
                irn: field(rec, "IRN")?,
                name: field(rec, "Name"),
                status: field(rec, "Status"),
            })
        })
        .collect()
}

/// An appointed representative on a principal's list (`Firm/{FRN}/AR`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppointedRep {
    pub frn: String,
    pub name: Option<String>,
    pub principal_frn: Option<String>,
    pub effective_from: Option<String>,
    /// Termination Date, for previous ARs.
    pub effective_to: Option<String>,
    pub current: bool,
    pub record_sub_type: Option<String>,
    pub tied_agent: Option<bool>,
    pub insurance_distribution: Option<bool>,
}

pub fn appointed_reps(r: &Reply) -> Vec<AppointedRep> {
    let Some(o) = r.object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, current) in [
        ("CurrentAppointedRepresentatives", true),
        ("PreviousAppointedRepresentatives", false),
    ] {
        for rec in o.get(key).and_then(Value::as_array).into_iter().flatten() {
            let Some(frn) = field(rec, "FRN") else {
                continue;
            };
            out.push(AppointedRep {
                frn,
                name: field(rec, "Name"),
                principal_frn: field(rec, "Principal FRN"),
                effective_from: date(rec.get("Effective Date")),
                effective_to: date(rec.get("Termination Date")),
                current,
                record_sub_type: field(rec, "RecordSubType"),
                tied_agent: flag(rec.get("Tied Agent")),
                insurance_distribution: flag(rec.get("[NotinUse] Insurance Distribution")),
            });
        }
    }
    out
}

/// `Individuals/{IRN}`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Individual {
    pub irn: Option<String>,
    pub full_name: Option<String>,
    pub commonly_used_name: Option<String>,
    pub status: Option<String>,
    /// "Workplace Location 1": the firm the register places them at.
    pub workplace_firm: Option<String>,
    pub workplace_location: Option<String>,
}

/// The person in an `Individuals/{IRN}` reply; `None` for an unknown IRN.
pub fn individual(r: &Reply) -> Option<Individual> {
    let rec = r.records().first()?;
    let details = rec.get("Details").unwrap_or(&Value::Null);
    let work = rec.get("Workplace Location 1").unwrap_or(&Value::Null);
    Some(Individual {
        irn: field(details, "IRN"),
        full_name: field(details, "Full Name"),
        commonly_used_name: field(details, "Commonly Used Name"),
        status: field(details, "Status"),
        workplace_firm: field(work, "Firm Name"),
        workplace_location: field(work, "Location 1"),
    })
}

#[cfg(test)]
mod tests;
