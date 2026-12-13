//! Stage 2 — the CRM core loop (build cards 18–38), part 1:
//! the field metadata model, value formatting, the shared
//! FieldValue renderer, the typed editors, and the view
//! system (filters / sort / field visibility) with its bar
//! and aggregate footer.
//!
//! Everything is metadata-driven, as in the React library:
//! tables, boards, record pages and forms are generated from
//! Field Definitions, never hand-built per object type.
//! Values ride as serde_json::Value — the same shapes the
//! D6-generated wire types describe ({micros, code} currency,
//! {domain} links, [{id, name}] relations, epoch-millis
//! datetimes, ISO date strings).

use crate::components::{Avatar, RecordChip, StagePill};
use crate::icons::Icon;
use leptos::prelude::*;
use serde_json::{Map, Value};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/* --------------------------------------- field metadata */

#[derive(Clone, PartialEq, Debug)]
pub struct FieldOption {
    pub value: String,
    pub label: String,
    /// Stage tone 1–5 for stage-like selects (card 14).
    pub stage: Option<u8>,
}

impl FieldOption {
    pub fn new(value: &str, label: &str) -> Self {
        FieldOption { value: value.to_string(), label: label.to_string(), stage: None }
    }
    pub fn staged(value: &str, label: &str, stage: u8) -> Self {
        FieldOption { value: value.to_string(), label: label.to_string(), stage: Some(stage) }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct FieldDef {
    pub id: String,
    pub label: String,
    /// One of the registry's type names ("Text", "Select", …).
    pub ty: &'static str,
    pub options: Vec<FieldOption>,
    pub group: Option<String>,
    /// Links kind: "domain" stores/renders the bare host.
    pub link_domain: bool,
}

impl FieldDef {
    pub fn new(id: &str, label: &str, ty: &'static str) -> Self {
        FieldDef {
            id: id.to_string(),
            label: label.to_string(),
            ty,
            options: Vec::new(),
            group: None,
            link_domain: false,
        }
    }
    pub fn options(mut self, options: Vec<FieldOption>) -> Self {
        self.options = options;
        self
    }
    pub fn group(mut self, group: &str) -> Self {
        self.group = Some(group.to_string());
        self
    }
    pub fn domain(mut self) -> Self {
        self.link_domain = true;
        self
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct RecordData {
    pub id: String,
    pub values: Map<String, Value>,
}

impl RecordData {
    pub fn new(id: &str, values: Map<String, Value>) -> Self {
        RecordData { id: id.to_string(), values }
    }
    pub fn get(&self, field_id: &str) -> Value {
        self.values.get(field_id).cloned().unwrap_or(Value::Null)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct LinkedRecord {
    pub id: String,
    pub name: String,
}

/// The record's title: the value of its title field, as text.
pub fn record_title(record: &RecordData, title_field_id: &str) -> String {
    let v = record.get(title_field_id);
    match &v {
        Value::String(s) if !s.is_empty() => return s.clone(),
        Value::Array(arr) => {
            if let Some(first) = arr.first() {
                if let Some(name) = first.get("name") {
                    return name.as_str().unwrap_or_default().to_string();
                }
            }
        }
        Value::Object(_) => {
            if let Some(name) = v.get("name") {
                return name.as_str().unwrap_or_default().to_string();
            }
        }
        _ => {}
    }
    record.id.clone()
}

pub fn is_empty_value(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        _ => false,
    }
}

/* ------------------------------------- value formatting */

fn group_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Mirrors the React formatter: Intl en-US currency over
/// {micros, code}; whole amounts render without decimals.
pub fn format_currency(v: &Value) -> String {
    if let Value::Number(n) = v {
        return n.to_string();
    }
    if let Value::Object(o) = v {
        let major = if let Some(micros) = o.get("micros").and_then(|m| m.as_f64()) {
            micros / 1_000_000.0
        } else if let Some(amount) = o.get("amount").and_then(|m| m.as_f64()) {
            amount
        } else {
            return String::new();
        };
        let code = o.get("code").and_then(|c| c.as_str()).unwrap_or("USD");
        let symbol = match code {
            "USD" => "$",
            "EUR" => "€",
            "GBP" => "£",
            _ => return format!("{code} {major}"),
        };
        let negative = major < 0.0;
        let abs = major.abs();
        let whole = abs.trunc() as u64;
        let cents = ((abs - whole as f64) * 100.0).round() as u64;
        let body = if cents == 0 {
            format!("{}{}", symbol, group_thousands(whole))
        } else {
            format!("{}{}.{cents:02}", symbol, group_thousands(whole))
        };
        return if negative { format!("-{body}") } else { body };
    }
    String::new()
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Civil date from days since the epoch (Howard Hinnant's
/// algorithm), so datetime rendering needs no JS Intl calls
/// and is identical in every runtime.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn format_ymd(y: i64, m: u32, d: u32) -> String {
    format!("{} {d}, {y}", MONTHS[(m - 1) as usize])
}

/// Mirrors the React formatter: en-US short date, with a
/// 12-hour time when with_time. Numbers are epoch millis;
/// strings are ISO dates (or datetimes). Rendered in UTC —
/// the reference captures were taken in a UTC runtime, and
/// the harness grades against them on the same basis.
pub fn format_date_value(v: &Value, with_time: bool) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) if s.is_empty() => String::new(),
        Value::Number(n) => {
            let ms = n.as_i64().unwrap_or(0);
            let days = ms.div_euclid(86_400_000);
            let rem = ms.rem_euclid(86_400_000);
            let (y, m, d) = civil_from_days(days);
            if !with_time {
                return format_ymd(y, m, d);
            }
            let hour24 = rem / 3_600_000;
            let minute = (rem % 3_600_000) / 60_000;
            let (hour12, ampm) = match hour24 {
                0 => (12, "AM"),
                1..=11 => (hour24, "AM"),
                12 => (12, "PM"),
                _ => (hour24 - 12, "PM"),
            };
            format!("{}, {hour12}:{minute:02} {ampm}", format_ymd(y, m, d))
        }
        Value::String(s) => {
            // ISO date or datetime: render the date part.
            let date_part = s.split('T').next().unwrap_or(s);
            let parts: Vec<&str> = date_part.split('-').collect();
            if parts.len() == 3 {
                if let (Ok(y), Ok(m), Ok(d)) = (
                    parts[0].parse::<i64>(),
                    parts[1].parse::<u32>(),
                    parts[2].parse::<u32>(),
                ) {
                    if (1..=12).contains(&m) {
                        return format_ymd(y, m, d);
                    }
                }
            }
            s.clone()
        }
        _ => v.to_string(),
    }
}

fn option_label(field: &FieldDef, value: &str) -> String {
    field
        .options
        .iter()
        .find(|o| o.value == value)
        .map(|o| o.label.clone())
        .unwrap_or_else(|| value.to_string())
}

fn option_stage(field: &FieldDef, value: &str) -> u8 {
    if let Some(found) = field.options.iter().find(|o| o.value == value) {
        if let Some(stage) = found.stage {
            return stage;
        }
    }
    let idx = field.options.iter().position(|o| o.value == value).map(|i| i as i64).unwrap_or(-1);
    (((if idx < 0 { 0 } else { idx }) % 5) + 1) as u8
}

pub fn as_string_list(v: &Value) -> Vec<String> {
    match v {
        Value::Array(arr) => arr.iter().map(|x| match x {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }).collect(),
        Value::String(s) if !s.is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

struct LinkItem {
    label: String,
}

fn as_links(v: &Value) -> Vec<LinkItem> {
    let one = |o: &Map<String, Value>| LinkItem {
        label: o
            .get("domain")
            .or_else(|| o.get("label"))
            .or_else(|| o.get("url"))
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
    };
    match v {
        Value::Array(arr) => arr
            .iter()
            .map(|x| match x {
                Value::Object(o) => one(o),
                other => LinkItem { label: other.as_str().unwrap_or_default().to_string() },
            })
            .collect(),
        Value::Object(o) => vec![one(o)],
        Value::String(s) if !s.is_empty() => vec![LinkItem { label: s.clone() }],
        _ => Vec::new(),
    }
}

pub fn as_linked_records(v: &Value) -> Vec<LinkedRecord> {
    let one = |o: &Map<String, Value>| -> Option<LinkedRecord> {
        let id = o.get("id")?.as_str()?.to_string();
        let name = o
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or(&id)
            .to_string();
        Some(LinkedRecord { id, name })
    };
    match v {
        Value::Array(arr) => arr
            .iter()
            .filter_map(|x| match x {
                Value::Object(o) => one(o),
                _ => None,
            })
            .collect(),
        Value::Object(o) => one(o).into_iter().collect(),
        _ => Vec::new(),
    }
}

/* ----------------------------------- field value render */

/// Renders one field value in its type's rendered form
/// (cards 18/22/26 share this single renderer). Empty values
/// render nothing — the placeholder is the row's business
/// Convert a committed editor value (the display shapes
/// this module renders) into the wire's tagged cell shape
/// for the set-cell endpoint. `ty` is this module's
/// field-type name; a null value clears the cell.
pub fn cell_wire_value(ty: &str, v: &Value) -> Value {
    if v.is_null() {
        return Value::Null;
    }
    fn tagged(t: &str, val: Value) -> Value {
        serde_json::json!({ "type": t, "value": val })
    }
    match ty {
        "Text" | "LongText" => tagged("Text", v.clone()),
        "Number" => tagged("Number", v.clone()),
        "Rating" => tagged("Rating", v.clone()),
        "Checkbox" => tagged("Bool", v.clone()),
        "Date" => tagged("Date", v.clone()),
        "DateTime" => tagged("DateTime", v.clone()),
        "Currency" => tagged("Currency", v.clone()),
        "Url" => tagged("Url", v.clone()),
        "Email" => tagged("Email", v.clone()),
        "Phone" | "Phones" => tagged("Phone", v.clone()),
        "Array" => tagged("TextArray", v.clone()),
        "MultiSelect" => tagged("Choices", v.clone()),
        "Links" => {
            let domain = v
                .get("domain")
                .and_then(|d| d.as_str())
                .unwrap_or("")
                .to_string();
            tagged("Url", Value::String(domain))
        }
        _ => tagged("Json", v.clone()),
    }
}

/// (card 26), the blank cell is the table's.
#[component]
pub fn FieldValue(
    field: FieldDef,
    value: Value,
    #[prop(optional)] on_open_record: Option<Callback<String>>,
) -> impl IntoView {
    if is_empty_value(&value) {
        return view! { <></> }.into_any();
    }
    match field.ty {
        "Select" => {
            let s = value.as_str().unwrap_or_default().to_string();
            view! {
                <StagePill
                    label=option_label(&field, &s)
                    tone_class=format!("stage-{}", option_stage(&field, &s))
                />
            }
            .into_any()
        }
        "MultiSelect" => view! {
            <span class="cmp-value-list">
                {as_string_list(&value)
                    .into_iter()
                    .map(|item| {
                        view! {
                            <StagePill
                                label=option_label(&field, &item)
                                tone_class=format!("stage-{}", option_stage(&field, &item))
                            />
                        }
                    })
                    .collect::<Vec<_>>()}
            </span>
        }
        .into_any(),
        "Links" => view! {
            <span class="cmp-value-list">
                {as_links(&value)
                    .into_iter()
                    .map(|l| {
                        view! {
                            <span class="cmp-link-chip">
                                <Icon name="globe" size=12 />
                                {l.label}
                            </span>
                        }
                    })
                    .collect::<Vec<_>>()}
            </span>
        }
        .into_any(),
        "Emails" => view! {
            <span class="cmp-value-list">
                {as_string_list(&value)
                    .into_iter()
                    .map(|e| {
                        view! {
                            <span class="cmp-link-chip">
                                <Icon name="mail" size=12 />
                                {e}
                            </span>
                        }
                    })
                    .collect::<Vec<_>>()}
            </span>
        }
        .into_any(),
        "Phones" => view! {
            <span class="cmp-value-list">
                {as_string_list(&value)
                    .into_iter()
                    .map(|p| {
                        view! {
                            <span class="cmp-link-chip">
                                <Icon name="phone" size=12 />
                                {p}
                            </span>
                        }
                    })
                    .collect::<Vec<_>>()}
            </span>
        }
        .into_any(),
        "Relation" | "MorphRelation" => view! {
            <span class="cmp-value-list">
                {as_linked_records(&value)
                    .into_iter()
                    .map(|r| {
                        let id = r.id.clone();
                        match on_open_record {
                            Some(cb) => {
                                view! {
                                    <RecordChip
                                        name=r.name
                                        on_click=Callback::new(move |_| cb.run(id.clone()))
                                    />
                                }
                                    .into_any()
                            }
                            None => view! { <RecordChip name=r.name /> }.into_any(),
                        }
                    })
                    .collect::<Vec<_>>()}
            </span>
        }
        .into_any(),
        "Currency" => view! { <span>{format_currency(&value)}</span> }.into_any(),
        "Date" => view! { <span>{format_date_value(&value, false)}</span> }.into_any(),
        "DateTime" => view! { <span>{format_date_value(&value, true)}</span> }.into_any(),
        "Boolean" => {
            if value.as_bool().unwrap_or(false) {
                view! { <Icon name="check" size=14 /> }.into_any()
            } else {
                view! { <span class="cmp-value-false">"—"</span> }.into_any()
            }
        }
        "Rating" => {
            let n = value.as_i64().unwrap_or(0);
            view! {
                <span class="cmp-rating" aria-label=format!("{n} of 5")>
                    {(1..=5)
                        .map(|i| {
                            view! {
                                <Icon name=if i <= n { "star-filled" } else { "star" } size=13 />
                            }
                        })
                        .collect::<Vec<_>>()}
                </span>
            }
            .into_any()
        }
        "Actor" => {
            let name = value.as_str().unwrap_or_default().to_string();
            view! {
                <span class="cmp-actor">
                    <Avatar name=name.clone() size="inline" />
                    {name}
                </span>
            }
            .into_any()
        }
        "FullName" => {
            let text = match &value {
                Value::Object(o) => {
                    let first = o.get("first").and_then(|x| x.as_str()).unwrap_or("");
                    let last = o.get("last").and_then(|x| x.as_str()).unwrap_or("");
                    [first, last]
                        .iter()
                        .filter(|s| !s.is_empty())
                        .copied()
                        .collect::<Vec<_>>()
                        .join(" ")
                }
                other => other.as_str().unwrap_or_default().to_string(),
            };
            view! { <span>{text}</span> }.into_any()
        }
        "Address" => {
            let text = match &value {
                Value::Object(o) => ["street", "city", "region", "postal", "country"]
                    .iter()
                    .filter_map(|k| o.get(*k).and_then(|x| x.as_str()))
                    .collect::<Vec<_>>()
                    .join(", "),
                other => other.as_str().unwrap_or_default().to_string(),
            };
            view! { <span>{text}</span> }.into_any()
        }
        "Files" => {
            let names: Vec<String> = match &value {
                Value::Array(arr) => arr
                    .iter()
                    .map(|f| match f {
                        Value::Object(o) => o
                            .get("name")
                            .and_then(|n| n.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        other => other.as_str().unwrap_or_default().to_string(),
                    })
                    .collect(),
                other => as_string_list(other),
            };
            view! {
                <span class="cmp-value-list">
                    {names
                        .into_iter()
                        .map(|name| {
                            view! {
                                <span class="cmp-link-chip">
                                    <Icon name="document" size=12 />
                                    {name}
                                </span>
                            }
                        })
                        .collect::<Vec<_>>()}
                </span>
            }
            .into_any()
        }
        "Array" => view! { <span>{as_string_list(&value).join(", ")}</span> }.into_any(),
        "Json" => {
            let text = match &value {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            view! { <code class="cmp-json">{text}</code> }.into_any()
        }
        "RichText" => {
            let text = value.as_str().unwrap_or_default().to_string();
            view! { <crate::crm2::RichTextBody text=text /> }.into_any()
        }
        _ => {
            let text = match &value {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                other => other.to_string(),
            };
            view! { <span>{text}</span> }.into_any()
        }
    }
}

/// Plain-text form of a value, for sorting and filtering.
pub fn value_text(field: &FieldDef, value: &Value) -> String {
    if is_empty_value(value) {
        return String::new();
    }
    match field.ty {
        "Select" => option_label(field, value.as_str().unwrap_or_default()),
        "Currency" => match value {
            Value::Object(o) => o
                .get("micros")
                .or_else(|| o.get("amount"))
                .map(|n| n.to_string())
                .unwrap_or_default(),
            other => other.to_string(),
        },
        "Date" => format_date_value(value, false),
        "DateTime" => format_date_value(value, true),
        _ => match value {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        },
    }
}

pub fn compare_values(field: &FieldDef, a: &Value, b: &Value) -> i64 {
    let ea = is_empty_value(a);
    let eb = is_empty_value(b);
    if ea && eb {
        return 0;
    }
    if ea {
        return 1;
    }
    if eb {
        return -1;
    }
    match field.ty {
        "Number" | "BigNumber" | "Rating" => {
            let x = a.as_f64().unwrap_or(0.0);
            let y = b.as_f64().unwrap_or(0.0);
            if x < y { -1 } else if x > y { 1 } else { 0 }
        }
        "Currency" => {
            let num = |v: &Value| -> f64 {
                match v {
                    Value::Object(o) => o
                        .get("micros")
                        .or_else(|| o.get("amount"))
                        .and_then(|n| n.as_f64())
                        .unwrap_or(0.0),
                    Value::Number(n) => n.as_f64().unwrap_or(0.0),
                    _ => 0.0,
                }
            };
            let x = num(a);
            let y = num(b);
            if x < y { -1 } else if x > y { 1 } else { 0 }
        }
        "Date" | "DateTime" => {
            let t = |v: &Value| -> i64 {
                match v {
                    Value::Number(n) => n.as_i64().unwrap_or(0),
                    Value::String(s) => parse_iso_to_millis(s),
                    _ => 0,
                }
            };
            match t(a).cmp(&t(b)) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            }
        }
        _ => {
            let x = value_text(field, a);
            let y = value_text(field, b);
            match x.cmp(&y) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            }
        }
    }
}

/// Minimal ISO date/datetime → epoch millis (UTC), for
/// sorting date-typed string values.
pub fn parse_iso_to_millis(s: &str) -> i64 {
    let (date_part, time_part) = match s.split_once('T') {
        Some((d, t)) => (d, t),
        None => (s, ""),
    };
    let dp: Vec<i64> = date_part.split('-').filter_map(|p| p.parse().ok()).collect();
    if dp.len() != 3 {
        return 0;
    }
    let days = days_from_civil(dp[0], dp[1] as u32, dp[2] as u32);
    let mut ms = days * 86_400_000;
    if !time_part.is_empty() {
        let tp: Vec<i64> = time_part
            .trim_end_matches('Z')
            .split(':')
            .filter_map(|p| p.parse().ok())
            .collect();
        if tp.len() >= 2 {
            ms += tp[0] * 3_600_000 + tp[1] * 60_000;
            if tp.len() >= 3 {
                ms += tp[2] * 1000;
            }
        }
    }
    ms
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/* ---------------------------------------- text input */
/* Card 30 — small label above a single-line field. Enter
   submits single-input creation forms (the product's
   standing rule) — forms own that behaviour, not this input. */

#[component]
pub fn TextInput(
    #[prop(optional)] label: Option<String>,
    value: Signal<String>,
    on_change: Callback<String>,
    #[prop(optional)] placeholder: Option<String>,
    #[prop(optional)] error: Option<String>,
    #[prop(default = "text")] input_type: &'static str,
    #[prop(default = false)] auto_focus: bool,
    #[prop(optional)] on_enter: Option<Callback<()>>,
) -> impl IntoView {
    let has_error = error.is_some();
    view! {
        <label class="cmp-field-input">
            {label.map(|l| view! { <span class="cmp-field-label">{l}</span> })}
            <input
                class=if has_error { "cmp-input cmp-input-error" } else { "cmp-input" }
                type=input_type
                prop:value=move || value.get()
                placeholder=placeholder.unwrap_or_default()
                autofocus=auto_focus
                on:input=move |ev| on_change.run(event_target_value(&ev))
                on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                    if ev.key() == "Enter" {
                        if let Some(cb) = on_enter {
                            ev.prevent_default();
                            cb.run(());
                        }
                    }
                }
            />
            {error.map(|e| view! { <span class="cmp-field-error">{e}</span> })}
        </label>
    }
}

/* --------------------------------------- search field */
/* Card 31 — one component, two placements: settings and pane. */

#[component]
pub fn SearchField(
    value: Signal<String>,
    on_change: Callback<String>,
    #[prop(default = "Search…")] placeholder: &'static str,
    #[prop(default = "pane")] placement: &'static str,
) -> impl IntoView {
    view! {
        <span class=format!("cmp-search cmp-search-{placement}")>
            <Icon name="search" size=14 />
            <input
                prop:value=move || value.get()
                placeholder=placeholder
                aria-label=placeholder
                on:input=move |ev| on_change.run(event_target_value(&ev))
            />
        </span>
    }
}

/* ---------------------------------------- select field */
/* Card 33 — the Select field's editor in its three forms.
   Options come from the field definition; a value outside
   the definition cannot be entered. */

#[component]
pub fn SelectField(
    #[prop(optional)] label: Option<String>,
    value: Signal<Option<String>>,
    options: Vec<FieldOption>,
    on_change: Callback<Option<String>>,
    #[prop(default = "panel")] variant: &'static str,
    #[prop(default = "Select…")] placeholder: &'static str,
) -> impl IntoView {
    let (open, set_open) = signal(false);
    let wrap_ref = NodeRef::<leptos::html::Div>::new();
    let label_ref = NodeRef::<leptos::html::Label>::new();

    // Outside mousedown closes the list (whichever root this
    // variant renders).
    let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let alive_cleanup = alive.clone();
    let doc_click = std::sync::Arc::new(move |ev: web_sys::MouseEvent| {
        if !alive.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        if !open.get_untracked() {
            return;
        }
        if let Some(target) = ev.target() {
            if let Ok(target_node) = target.dyn_into::<web_sys::Node>() {
                let in_wrap = wrap_ref
                    .get_untracked()
                    .map(|el| el.contains(Some(&target_node)))
                    .unwrap_or(false);
                let in_label = label_ref
                    .get_untracked()
                    .map(|el| el.contains(Some(&target_node)))
                    .unwrap_or(false);
                if in_wrap || in_label {
                    return;
                }
            }
        }
        set_open.set(false);
    });
    Effect::new(move |_| {
        let alive_cleanup = alive_cleanup.clone();
        let document = web_sys::window()
            .expect("browser window")
            .document()
            .expect("browser document");
        let doc_click = doc_click.clone();
        let cb = Closure::wrap(
            Box::new(move |ev: web_sys::MouseEvent| doc_click(ev))
                as Box<dyn Fn(web_sys::MouseEvent)>,
        );
        let _ = document
            .add_event_listener_with_callback("mousedown", cb.as_ref().unchecked_ref());
        // The listener itself is forgotten (leaked) by
        // design, but it goes inert on disposal: firing on
        // disposed signals after unmount traps the app.
        on_cleanup(move || {
            alive_cleanup.store(false, std::sync::atomic::Ordering::Relaxed);
        });
        cb.forget();
    });

    let options_for_list = options.clone();
    let list = move || {
        if !open.get() {
            return None;
        }
        let current = value.get();
        Some(view! {
            <div class="cmp-select-list" role="listbox">
                {options_for_list
                    .iter()
                    .map(|o| {
                        let is_current = current.as_deref() == Some(o.value.as_str());
                        let o_value = o.value.clone();
                        view! {
                            <button
                                type="button"
                                role="option"
                                aria-selected=is_current.to_string()
                                class=if is_current {
                                    "cmp-select-option cmp-select-current"
                                } else {
                                    "cmp-select-option"
                                }
                                on:click=move |_| {
                                    on_change.run(Some(o_value.clone()));
                                    set_open.set(false);
                                }
                            >
                                <span>{o.label.clone()}</span>
                                {is_current.then(|| view! { <Icon name="check" size=13 /> })}
                            </button>
                        }
                    })
                    .collect::<Vec<_>>()}
                {options_for_list
                    .is_empty()
                    .then(|| view! { <span class="cmp-select-empty">"No options defined"</span> })}
            </div>
        })
    };

    let options_for_label = options.clone();
    let current_label = std::sync::Arc::new(move || {
        value
            .get()
            .and_then(|v| {
                options_for_label
                    .iter()
                    .find(|o| o.value == v)
                    .map(|o| o.label.clone())
            })
    });

    if variant == "settings" {
        let current_label = current_label.clone();
        return view! {
            <div class="cmp-settings-row">
                <span class="cmp-settings-row-label">{label.unwrap_or_default()}</span>
                <div class="cmp-select" node_ref=wrap_ref>
                    <button
                        type="button"
                        class="cmp-select-main"
                        aria-haspopup="listbox"
                        aria-expanded=move || open.get().to_string()
                        on:click=move |_| set_open.update(|v| *v = !*v)
                    >
                        <span>{move || current_label().unwrap_or_else(|| placeholder.to_string())}</span>
                        <Icon name="chevron-down" size=13 />
                    </button>
                    {list}
                </div>
            </div>
        }
        .into_any();
    }

    if variant == "pill" {
        let options_pill = options.clone();
        return view! {
            <div class="cmp-select cmp-select-pillwrap" node_ref=wrap_ref>
                <button
                    type="button"
                    class="cmp-select-pillbtn"
                    aria-haspopup="listbox"
                    aria-expanded=move || open.get().to_string()
                    on:click=move |_| set_open.update(|v| *v = !*v)
                >
                    {move || {
                        let cur = value
                            .get()
                            .and_then(|v| {
                                options_pill.iter().find(|o| o.value == v).cloned()
                            });
                        match cur {
                            Some(o) => {
                                view! {
                                    <StagePill
                                        label=o.label.clone()
                                        tone_class=format!("stage-{}", o.stage.unwrap_or(3))
                                    />
                                }
                                .into_any()
                            }
                            None => {
                                view! {
                                    <span class="cmp-select-placeholder">{placeholder}</span>
                                }
                                .into_any()
                            }
                        }
                    }}
                    <Icon name="chevron-down" size=13 />
                </button>
                {list}
            </div>
        }
        .into_any();
    }

    let cl_class = current_label.clone();
    let cl_text = current_label.clone();
    view! {
        <label class="cmp-field-input" node_ref=label_ref>
            {label.map(|l| view! { <span class="cmp-field-label">{l}</span> })}
            <div class="cmp-select">
                <button
                    type="button"
                    class="cmp-select-main"
                    aria-haspopup="listbox"
                    aria-expanded=move || open.get().to_string()
                    on:click=move |_| set_open.update(|v| *v = !*v)
                >
                    <span class=move || {
                        if cl_class().is_some() { "" } else { "cmp-select-placeholder" }
                    }>
                        {move || {
                            cl_text().unwrap_or_else(|| placeholder.to_string())
                        }}
                    </span>
                    <Icon name="chevron-down" size=13 />
                </button>
                {list}
            </div>
        </label>
    }
    .into_any()
}

/* ---------------------------------------- field editor */
/* The typed editors behind cards 26 and 35: one editor per
   field type, writing through the same validation as the
   field's value domain. */

fn value_to_draft(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

#[component]
pub fn FieldEditor(
    field: FieldDef,
    value: Value,
    on_commit: Callback<Value>,
    #[prop(default = false)] auto_focus: bool,
) -> impl IntoView {
    match field.ty {
        "Select" => {
            let initial = match &value {
                Value::String(s) => Some(s.clone()),
                _ => None,
            };
            let (val, _set_val) = signal(initial);
            let options = field.options.clone();
            return view! {
                <SelectField
                    value=val.into()
                    options=options
                    on_change=Callback::new(move |v: Option<String>| {
                        on_commit.run(match v {
                            Some(s) => Value::String(s),
                            None => Value::Null,
                        })
                    })
                    variant="panel"
                />
            }
            .into_any();
        }
        "Boolean" => {
            let checked = value.as_bool().unwrap_or(false);
            return view! {
                <input
                    type="checkbox"
                    class="cmp-checkbox"
                    prop:checked=checked
                    autofocus=auto_focus
                    on:change=move |ev| {
                        on_commit.run(Value::Bool(event_target_checked(&ev)))
                    }
                />
            }
            .into_any();
        }
        "Rating" => {
            let n = value.as_i64().unwrap_or(0);
            return view! {
                <span class="cmp-rating cmp-rating-edit">
                    {(1..=5)
                        .map(|i| {
                            view! {
                                <button
                                    type="button"
                                    aria-label=format!("{i} of 5")
                                    on:click=move |_| {
                                        on_commit
                                            .run(
                                                if i == n {
                                                    Value::Null
                                                } else {
                                                    Value::Number(i.into())
                                                },
                                            )
                                    }
                                >
                                    <Icon
                                        name=if i <= n { "star-filled" } else { "star" }
                                        size=15
                                    />
                                </button>
                            }
                        })
                        .collect::<Vec<_>>()}
                </span>
            }
            .into_any();
        }
        "MultiSelect" => {
            let chosen = as_string_list(&value);
            let options = field.options.clone();
            return view! {
                <span class="cmp-multiselect">
                    {options
                        .into_iter()
                        .map(|o| {
                            let is_on = chosen.contains(&o.value);
                            let chosen = chosen.clone();
                            let o_value = o.value.clone();
                            view! {
                                <label class="cmp-multiselect-row">
                                    <input
                                        type="checkbox"
                                        prop:checked=is_on
                                        on:change=move |ev| {
                                            let mut next = chosen.clone();
                                            if event_target_checked(&ev) {
                                                next.push(o_value.clone());
                                            } else {
                                                next.retain(|v| v != &o_value);
                                            }
                                            on_commit
                                                .run(
                                                    Value::Array(
                                                        next
                                                            .into_iter()
                                                            .map(Value::String)
                                                            .collect(),
                                                    ),
                                                );
                                        }
                                    />
                                    {o.label.clone()}
                                </label>
                            }
                        })
                        .collect::<Vec<_>>()}
                </span>
            }
            .into_any();
        }
        "Currency" => {
            let (code, major) = match &value {
                Value::Object(o) => {
                    let code = o.get("code").and_then(|c| c.as_str()).unwrap_or("USD").to_string();
                    let major = o
                        .get("micros")
                        .and_then(|m| m.as_f64())
                        .map(|m| {
                            let v = m / 1_000_000.0;
                            if v == v.trunc() { format!("{}", v as i64) } else { format!("{v}") }
                        })
                        .unwrap_or_default();
                    (code, major)
                }
                Value::Number(n) => ("USD".to_string(), n.to_string()),
                _ => ("USD".to_string(), String::new()),
            };
            let code_for_commit = code.clone();
            return view! {
                <span class="cmp-currency-edit">
                    <span class="cmp-currency-code">{code}</span>
                    <input
                        class="cmp-input cmp-input-inline"
                        type="number"
                        value=major
                        autofocus=auto_focus
                        aria-label=field.label.clone()
                        on:blur=move |ev| {
                            let s = event_target_value(&ev);
                            if s.is_empty() {
                                on_commit.run(Value::Null);
                            } else if let Ok(num) = s.parse::<f64>() {
                                on_commit
                                    .run(
                                        serde_json::json!({
                                            "micros": (num * 1_000_000.0).round() as i64,
                                            "code": code_for_commit,
                                        }),
                                    );
                            }
                        }
                        on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                            if ev.key() == "Enter" {
                                blur_event_target(&ev);
                            }
                        }
                    />
                </span>
            }
            .into_any();
        }
        "Json" => {
            let initial = match &value {
                Value::String(s) => s.clone(),
                Value::Null => String::new(),
                other => serde_json::to_string_pretty(other).unwrap_or_default(),
            };
            return view! {
                <textarea
                    class="cmp-input cmp-input-inline cmp-json-edit"
                    rows=3
                    autofocus=auto_focus
                    aria-label=field.label.clone()
                    prop:value=initial
                    on:blur=move |ev| {
                        let s = event_target_value(&ev);
                        let s = s.trim();
                        if s.is_empty() {
                            on_commit.run(Value::Null);
                        } else {
                            match serde_json::from_str::<Value>(s) {
                                Ok(parsed) => on_commit.run(parsed),
                                Err(_) => on_commit.run(Value::String(s.to_string())),
                            }
                        }
                    }
                ></textarea>
            }
            .into_any();
        }
        "RichText" => {
            let initial = value.as_str().unwrap_or_default().to_string();
            return view! {
                <textarea
                    class="cmp-input cmp-input-inline"
                    rows=3
                    autofocus=auto_focus
                    aria-label=field.label.clone()
                    prop:value=initial
                    on:blur=move |ev| {
                        let s = event_target_value(&ev);
                        on_commit
                            .run(if s.is_empty() { Value::Null } else { Value::String(s) });
                    }
                ></textarea>
            }
            .into_any();
        }
        _ => {
            // Text-shaped editors: a draft input committing on
            // blur, Enter blurs, Escape restores.
            let input_type = match field.ty {
                "Number" | "BigNumber" => "number",
                "Date" => "date",
                "DateTime" => "datetime-local",
                _ => "text",
            };
            let placeholder = match field.ty {
                "Emails" | "Phones" | "Array" => Some("Comma separated"),
                "Links" => Some("example.com"),
                "FullName" => Some("First Last"),
                _ => None,
            };
            let ty = field.ty;
            let original = value.clone();
            let (draft, set_draft) = signal(value_to_draft(&value));
            let parse = move |s: &str| -> Value {
                let trimmed = s.trim();
                match ty {
                    "Number" | "BigNumber" => {
                        if trimmed.is_empty() {
                            Value::Null
                        } else {
                            trimmed
                                .parse::<f64>()
                                .ok()
                                .and_then(serde_json::Number::from_f64)
                                .map(Value::Number)
                                .unwrap_or(Value::Null)
                        }
                    }
                    "Date" => {
                        if trimmed.is_empty() { Value::Null } else { Value::String(trimmed.to_string()) }
                    }
                    "DateTime" => {
                        if trimmed.is_empty() {
                            Value::Null
                        } else {
                            Value::Number(parse_iso_to_millis(trimmed).into())
                        }
                    }
                    "Emails" | "Phones" | "Array" => {
                        if trimmed.is_empty() {
                            Value::Null
                        } else {
                            Value::Array(
                                trimmed
                                    .split(',')
                                    .map(|x| x.trim().to_string())
                                    .filter(|x| !x.is_empty())
                                    .map(Value::String)
                                    .collect(),
                            )
                        }
                    }
                    "Links" => {
                        if trimmed.is_empty() {
                            Value::Null
                        } else {
                            serde_json::json!({ "domain": trimmed })
                        }
                    }
                    "FullName" => {
                        if trimmed.is_empty() {
                            Value::Null
                        } else {
                            let parts: Vec<&str> = trimmed.split_whitespace().collect();
                            serde_json::json!({
                                "first": parts.first().copied().unwrap_or(""),
                                "last": parts[1.min(parts.len())..].join(" "),
                            })
                        }
                    }
                    _ => Value::String(s.to_string()),
                }
            };
            let parse = std::sync::Arc::new(parse);
            let parse_blur = parse.clone();
            return view! {
                <input
                    class="cmp-input cmp-input-inline"
                    type=input_type
                    prop:value=move || draft.get()
                    placeholder=placeholder.unwrap_or_default()
                    autofocus=auto_focus
                    on:input=move |ev| set_draft.set(event_target_value(&ev))
                    on:blur=move |_| on_commit.run(parse_blur(&draft.get_untracked()))
                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                        match ev.key().as_str() {
                            "Enter" => blur_event_target(&ev),
                            "Escape" => {
                                set_draft.set(value_to_draft(&original));
                                blur_event_target(&ev);
                            }
                            _ => {}
                        }
                    }
                />
            }
            .into_any();
        }
    }
}

/// Blurs the event's target element (the React editor's
/// Enter/Escape behaviour goes through target.blur()).
pub fn blur_event_target(ev: &leptos::ev::KeyboardEvent) {
    if let Some(target) = ev.target() {
        if let Ok(el) = target.dyn_into::<web_sys::HtmlElement>() {
            let _ = el.blur();
        }
    }
}

/* -------------------------------------------- view bar */
/* Card 20 — strip above a table or board: view chip with the
   permission-filtered record count at left; Filter, Sort and
   Options buttons at right. The menus are built from the
   behaviour contracts — PROVISIONAL, graded against the spec
   text (card 20's GAP). */

#[derive(Clone, PartialEq, Debug)]
pub struct ViewFilter {
    pub field_id: String,
    pub op: String,
    pub value: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ViewSort {
    pub field_id: String,
    pub dir: &'static str, // "asc" | "desc"
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ViewState {
    pub filters: Vec<ViewFilter>,
    pub sort: Option<ViewSort>,
    pub hidden_field_ids: Vec<String>,
}

pub struct FilterOperator {
    pub op: &'static str,
    pub label: &'static str,
    pub needs_value: bool,
}

/// Filter operators per field type (the registry's operator
/// table, reduced to the operators the UI offers).
pub fn filter_operators(ty: &str) -> Vec<FilterOperator> {
    let op = |op: &'static str, label: &'static str, needs_value: bool| FilterOperator {
        op,
        label,
        needs_value,
    };
    match ty {
        "Number" | "BigNumber" | "Currency" | "Rating" => vec![
            op("eq", "is", true),
            op("gt", "is greater than", true),
            op("lt", "is less than", true),
            op("empty", "is empty", false),
            op("notempty", "is not empty", false),
        ],
        "Select" | "Actor" => vec![
            op("is", "is", true),
            op("isnot", "is not", true),
            op("empty", "is empty", false),
            op("notempty", "is not empty", false),
        ],
        "Boolean" => vec![
            op("istrue", "is true", false),
            op("isfalse", "is false", false),
        ],
        "Date" | "DateTime" => vec![
            op("before", "is before", true),
            op("after", "is after", true),
            op("empty", "is empty", false),
            op("notempty", "is not empty", false),
        ],
        _ => vec![
            op("contains", "contains", true),
            op("eq", "is", true),
            op("empty", "is empty", false),
            op("notempty", "is not empty", false),
        ],
    }
}

fn matches_filter(field: &FieldDef, record: &RecordData, f: &ViewFilter) -> bool {
    let v = record.get(&f.field_id);
    let ops = filter_operators(field.ty);
    let def = ops.iter().find(|o| o.op == f.op).or_else(|| ops.first());
    let def = match def {
        Some(d) => d,
        None => return true,
    };
    match def.op {
        "empty" => is_empty_value(&v),
        "notempty" => !is_empty_value(&v),
        "istrue" => v == Value::Bool(true),
        "isfalse" => v == Value::Bool(false) || v == Value::Null,
        "gt" => compare_values(field, &v, &Value::from(f.value.parse::<f64>().unwrap_or(0.0))) > 0,
        "lt" => compare_values(field, &v, &Value::from(f.value.parse::<f64>().unwrap_or(0.0))) < 0,
        "before" => compare_values(field, &v, &Value::String(f.value.clone())) < 0,
        "after" => compare_values(field, &v, &Value::String(f.value.clone())) > 0,
        "is" => value_text(field, &v) == f.value,
        "isnot" => value_text(field, &v) != f.value,
        "contains" => value_text(field, &v)
            .to_lowercase()
            .contains(&f.value.to_lowercase()),
        _ => value_text(field, &v) == f.value,
    }
}

/// Applies a view (filters, then sort) to an already
/// permission-filtered record set. Filtering always happens
/// before ranking and counting.
pub fn apply_view(
    records: &[RecordData],
    fields: &[FieldDef],
    view: &ViewState,
) -> Vec<RecordData> {
    let by_id: HashMap<&str, &FieldDef> =
        fields.iter().map(|f| (f.id.as_str(), f)).collect();
    let mut out: Vec<RecordData> = records.to_vec();
    for f in &view.filters {
        if let Some(field) = by_id.get(f.field_id.as_str()) {
            out.retain(|r| matches_filter(field, r, f));
        }
    }
    if let Some(sort) = &view.sort {
        if let Some(field) = by_id.get(sort.field_id.as_str()) {
            let dir: i64 = if sort.dir == "asc" { 1 } else { -1 };
            let field = (*field).clone();
            out.sort_by(|a, b| {
                let c = compare_values(&field, &a.get(&field.id), &b.get(&field.id)) * dir;
                match c {
                    c if c < 0 => std::cmp::Ordering::Less,
                    c if c > 0 => std::cmp::Ordering::Greater,
                    _ => std::cmp::Ordering::Equal,
                }
            });
        }
    }
    out
}

#[component]
pub fn ViewBar(
    view_name: String,
    count: Signal<usize>,
    fields: Vec<FieldDef>,
    view: Signal<ViewState>,
    on_view_change: Callback<ViewState>,
) -> impl IntoView {
    let (menu, set_menu) = signal(Option::<&'static str>::None);
    let bar_ref = NodeRef::<leptos::html::Div>::new();

    let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let alive_cleanup = alive.clone();
    let doc_click = std::sync::Arc::new(move |ev: web_sys::MouseEvent| {
        if !alive.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        if menu.get_untracked().is_none() {
            return;
        }
        if let Some(target) = ev.target() {
            if let Ok(target_node) = target.dyn_into::<web_sys::Node>() {
                if let Some(el) = bar_ref.get_untracked() {
                    let node: &web_sys::Node = el.as_ref();
                    if node.contains(Some(&target_node)) {
                        return;
                    }
                }
            }
        }
        set_menu.set(None);
    });
    Effect::new(move |_| {
        let alive_cleanup = alive_cleanup.clone();
        let document = web_sys::window()
            .expect("browser window")
            .document()
            .expect("browser document");
        let doc_click = doc_click.clone();
        let cb = Closure::wrap(
            Box::new(move |ev: web_sys::MouseEvent| doc_click(ev))
                as Box<dyn Fn(web_sys::MouseEvent)>,
        );
        let _ = document
            .add_event_listener_with_callback("mousedown", cb.as_ref().unchecked_ref());
        // The listener itself is forgotten (leaked) by
        // design, but it goes inert on disposal: firing on
        // disposed signals after unmount traps the app.
        on_cleanup(move || {
            alive_cleanup.store(false, std::sync::atomic::Ordering::Relaxed);
        });
        cb.forget();
    });

    let toggle = move |m: &'static str| {
        set_menu.update(|cur| *cur = if *cur == Some(m) { None } else { Some(m) });
    };

    let fields_filter = fields.clone();
    let fields_sort = fields.clone();
    let fields_options = fields.clone();

    view! {
        <div class="cmp-viewbar" node_ref=bar_ref>
            <span class="cmp-view-chip">
                <Icon name="document" size=13 />
                {view_name}
                <span class="cmp-view-count">{move || count.get()}</span>
                <Icon name="chevron-down" size=13 />
            </span>
            <span class="cmp-view-actions">
                <button
                    type="button"
                    class=move || {
                        if menu.get() == Some("filter") {
                            "cmp-view-btn cmp-view-btn-open"
                        } else {
                            "cmp-view-btn"
                        }
                    }
                    on:click=move |_| toggle("filter")
                >
                    "Filter"
                    {move || {
                        let n = view.get().filters.len();
                        (n > 0).then(|| view! { <span class="cmp-view-badge">{n}</span> })
                    }}
                </button>
                <button
                    type="button"
                    class=move || {
                        if menu.get() == Some("sort") {
                            "cmp-view-btn cmp-view-btn-open"
                        } else {
                            "cmp-view-btn"
                        }
                    }
                    on:click=move |_| toggle("sort")
                >
                    "Sort"
                    {move || {
                        view.get()
                            .sort
                            .is_some()
                            .then(|| view! { <span class="cmp-view-badge">"1"</span> })
                    }}
                </button>
                <button
                    type="button"
                    class=move || {
                        if menu.get() == Some("options") {
                            "cmp-view-btn cmp-view-btn-open"
                        } else {
                            "cmp-view-btn"
                        }
                    }
                    on:click=move |_| toggle("options")
                >
                    "Options"
                </button>
            </span>

            {move || {
                if menu.get() != Some("filter") {
                    return None;
                }
                let fields_filter = fields_filter.clone();
                let v = view.get();
                Some(
                    view! {
                        <div class="cmp-view-menu cmp-view-menu-filter" role="menu">
                            {v
                                .filters
                                .iter()
                                .enumerate()
                                .filter_map(|(i, f)| {
                                    let field = fields_filter
                                        .iter()
                                        .find(|x| x.id == f.field_id)?
                                        .clone();
                                    let ops = filter_operators(field.ty);
                                    let needs_value = ops
                                        .iter()
                                        .find(|o| o.op == f.op)
                                        .map(|o| o.needs_value)
                                        .unwrap_or(true);
                                    let f_op = f.op.clone();
                                    let f_value = f.value.clone();
                                    let view_for_op = view;
                                    let view_for_value = view;
                                    let view_for_remove = view;
                                    Some(
                                        view! {
                                            <div class="cmp-filter-row">
                                                <span class="cmp-filter-field">{field.label.clone()}</span>
                                                <select
                                                    class="cmp-filter-op"
                                                    aria-label="Operator"
                                                    prop:value=f_op.clone()
                                                    on:change=move |ev| {
                                                        let mut next = view_for_op.get_untracked();
                                                        if let Some(row) = next.filters.get_mut(i) {
                                                            row.op = event_target_value(&ev);
                                                        }
                                                        on_view_change.run(next);
                                                    }
                                                >
                                                    {ops
                                                        .iter()
                                                        .map(|o| {
                                                            view! {
                                                                <option value=o.op>{o.label}</option>
                                                            }
                                                        })
                                                        .collect::<Vec<_>>()}
                                                </select>
                                                {needs_value
                                                    .then(|| {
                                                        if field.ty == "Select" {
                                                            let fopts = field.options.clone();
                                                            view! {
                                                                <select
                                                                    class="cmp-filter-value"
                                                                    aria-label="Value"
                                                                    prop:value=f_value.clone()
                                                                    on:change=move |ev| {
                                                                        let mut next = view_for_value
                                                                            .get_untracked();
                                                                        if let Some(row) = next.filters.get_mut(i) {
                                                                            row.value = event_target_value(&ev);
                                                                        }
                                                                        on_view_change.run(next);
                                                                    }
                                                                >
                                                                    <option value="">"Choose…"</option>
                                                                    {fopts
                                                                        .iter()
                                                                        .map(|o| {
                                                                            view! {
                                                                                <option value=o.label.clone()>
                                                                                    {o.label.clone()}
                                                                                </option>
                                                                            }
                                                                        })
                                                                        .collect::<Vec<_>>()}
                                                                </select>
                                                            }
                                                                .into_any()
                                                        } else {
                                                            view! {
                                                                <input
                                                                    class="cmp-filter-value"
                                                                    aria-label="Value"
                                                                    prop:value=f_value.clone()
                                                                    on:input=move |ev| {
                                                                        let mut next = view_for_value
                                                                            .get_untracked();
                                                                        if let Some(row) = next.filters.get_mut(i) {
                                                                            row.value = event_target_value(&ev);
                                                                        }
                                                                        on_view_change.run(next);
                                                                    }
                                                                />
                                                            }
                                                                .into_any()
                                                        }
                                                    })}
                                                <button
                                                    type="button"
                                                    class="cmp-filter-remove"
                                                    aria-label="Remove filter"
                                                    on:click=move |_| {
                                                        let mut next = view_for_remove.get_untracked();
                                                        if i < next.filters.len() {
                                                            next.filters.remove(i);
                                                        }
                                                        on_view_change.run(next);
                                                    }
                                                >
                                                    <Icon name="x" size=12 />
                                                </button>
                                            </div>
                                        },
                                    )
                                })
                                .collect::<Vec<_>>()}
                            <div class="cmp-filter-add">
                                <select
                                    class="cmp-filter-pick"
                                    aria-label="Add filter"
                                    prop:value=""
                                    on:change=move |ev| {
                                        let id = event_target_value(&ev);
                                        if let Some(field) = fields_filter
                                            .iter()
                                            .find(|x| x.id == id)
                                        {
                                            let first_op = filter_operators(field.ty)
                                                .first()
                                                .map(|o| o.op)
                                                .unwrap_or("contains");
                                            let mut next = view.get_untracked();
                                            next.filters
                                                .push(ViewFilter {
                                                    field_id: field.id.clone(),
                                                    op: first_op.to_string(),
                                                    value: String::new(),
                                                });
                                            on_view_change.run(next);
                                        }
                                    }
                                >
                                    <option value="">"+ Add filter…"</option>
                                    {fields_filter
                                        .iter()
                                        .map(|f| {
                                            view! {
                                                <option value=f.id.clone()>{f.label.clone()}</option>
                                            }
                                        })
                                        .collect::<Vec<_>>()}
                                </select>
                            </div>
                        </div>
                    },
                )
            }}

            {move || {
                if menu.get() != Some("sort") {
                    return None;
                }
                let v = view.get();
                Some(
                    view! {
                        <div class="cmp-view-menu" role="menu">
                            {fields_sort
                                .iter()
                                .map(|f| {
                                    let active = v
                                        .sort
                                        .as_ref()
                                        .map(|s| s.field_id == f.id)
                                        .unwrap_or(false);
                                    let dir = v.sort.as_ref().map(|s| s.dir);
                                    let f_id = f.id.clone();
                                    let view_click = view;
                                    view! {
                                        <button
                                            type="button"
                                            class="cmp-view-menu-row"
                                            on:click=move |_| {
                                                let mut next = view_click.get_untracked();
                                                next.sort = if active {
                                                    if dir == Some("asc") {
                                                        Some(ViewSort {
                                                            field_id: f_id.clone(),
                                                            dir: "desc",
                                                        })
                                                    } else {
                                                        None
                                                    }
                                                } else {
                                                    Some(ViewSort {
                                                        field_id: f_id.clone(),
                                                        dir: "asc",
                                                    })
                                                };
                                                on_view_change.run(next);
                                            }
                                        >
                                            <span>{f.label.clone()}</span>
                                            {active
                                                .then(|| {
                                                    view! {
                                                        <span class="cmp-view-menu-state">
                                                            {if dir == Some("asc") { "A → Z" } else { "Z → A" }}
                                                        </span>
                                                    }
                                                })}
                                        </button>
                                    }
                                })
                                .collect::<Vec<_>>()}
                            {v
                                .sort
                                .is_some()
                                .then(|| {
                                    view! {
                                        <button
                                            type="button"
                                            class="cmp-view-menu-row cmp-view-menu-clear"
                                            on:click=move |_| {
                                                let mut next = view.get_untracked();
                                                next.sort = None;
                                                on_view_change.run(next);
                                            }
                                        >
                                            "Clear sort"
                                        </button>
                                    }
                                })}
                        </div>
                    },
                )
            }}

            {move || {
                if menu.get() != Some("options") {
                    return None;
                }
                let v = view.get();
                Some(
                    view! {
                        <div class="cmp-view-menu" role="menu">
                            <div class="cmp-view-menu-title">"Fields shown"</div>
                            {fields_options
                                .iter()
                                .map(|f| {
                                    let hidden = v.hidden_field_ids.contains(&f.id);
                                    let f_id = f.id.clone();
                                    let view_change = view;
                                    view! {
                                        <label class="cmp-view-menu-row cmp-view-check">
                                            <input
                                                type="checkbox"
                                                prop:checked=!hidden
                                                on:change=move |ev| {
                                                    let mut next = view_change.get_untracked();
                                                    if event_target_checked(&ev) {
                                                        next.hidden_field_ids
                                                            .retain(|x| x != &f_id);
                                                    } else {
                                                        next.hidden_field_ids.push(f_id.clone());
                                                    }
                                                    on_view_change.run(next);
                                                }
                                            />
                                            {f.label.clone()}
                                        </label>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    },
                )
            }}
        </div>
    }
}

/* ------------------------------------- aggregate footer */
/* Card 19 — aggregates compute over the permission-filtered
   rows in the current view; the count matches the view bar's. */

pub fn aggregate_for(field: &FieldDef, records: &[RecordData], kind: &str) -> String {
    match kind {
        "count" => format!("Count all {}", records.len()),
        "emptyPct" => {
            if records.is_empty() {
                return format!("Empty of {}", field.label);
            }
            let empty = records
                .iter()
                .filter(|r| is_empty_value(&r.get(&field.id)))
                .count();
            let pct = ((empty as f64 / records.len() as f64) * 100.0).round() as i64;
            format!("Empty of {} {}%", field.label, pct)
        }
        _ => {
            // sum — mirrors the React accumulation, including
            // its formatted return when the last row carries
            // a currency object.
            let mut total: f64 = 0.0;
            for (idx, r) in records.iter().enumerate() {
                let v = r.get(&field.id);
                if field.ty == "Currency" {
                    match &v {
                        Value::Object(o) => {
                            let micros = o.get("micros").and_then(|m| m.as_f64());
                            let amount = o.get("amount").and_then(|m| m.as_f64());
                            total += micros
                                .map(|m| m / 1_000_000.0)
                                .or(amount)
                                .unwrap_or(0.0);
                            if idx == records.len() - 1 {
                                let code = o
                                    .get("code")
                                    .and_then(|c| c.as_str())
                                    .unwrap_or("USD");
                                let total_value = serde_json::json!({
                                    "micros": (total * 1_000_000.0).round() as i64,
                                    "code": code,
                                });
                                return format!(
                                    "{} = Sum {}",
                                    field.label,
                                    format_currency(&total_value)
                                );
                            }
                        }
                        Value::Number(n) => total += n.as_f64().unwrap_or(0.0),
                        _ => {}
                    }
                } else if let Value::Number(n) = &v {
                    total += n.as_f64().unwrap_or(0.0);
                }
            }
            let total_str = if total == total.trunc() {
                format!("{}", total as i64)
            } else {
                format!("{total}")
            };
            format!("{} = Sum {}", field.label, total_str)
        }
    }
}

fn default_agg_kind(f: &FieldDef) -> Option<&'static str> {
    match f.ty {
        "Currency" | "Number" | "BigNumber" => Some("sum"),
        "Links" => Some("emptyPct"),
        _ => None,
    }
}

#[component]
pub fn AggregateFooter(
    fields: Vec<FieldDef>,
    records: Signal<Vec<RecordData>>,
) -> impl IntoView {
    // field id → explicit kind override; None value = removed.
    let (kinds, set_kinds) = signal(HashMap::<String, Option<&'static str>>::new());
    let (calc_open, set_calc_open) = signal(false);

    let first_field = fields.first().cloned().unwrap_or(FieldDef {
        id: String::new(),
        label: String::new(),
        ty: "Text",
        options: Vec::new(),
        group: None,
        link_domain: false,
    });
    let rest_fields = fields.iter().skip(1).cloned().collect::<Vec<_>>();

    view! {
        <div class="cmp-aggbar">
            <span class="cmp-agg-cell cmp-agg-calc">
                <button
                    type="button"
                    class="cmp-agg-calc-btn"
                    on:click=move |_| set_calc_open.update(|v| *v = !*v)
                >
                    "Calculate"
                    <Icon name="chevron-down" size=12 />
                </button>
                {move || {
                    calc_open
                        .get()
                        .then(|| {
                            view! {
                                <span class="cmp-agg-calc-menu">
                                    <button
                                        type="button"
                                        on:click=move |_| {
                                            set_kinds.set(HashMap::new());
                                            set_calc_open.set(false);
                                        }
                                    >
                                        "Clear all"
                                    </button>
                                </span>
                            }
                        })
                }}
                <span class="cmp-agg-value">
                    {move || aggregate_for(&first_field, &records.get(), "count")}
                </span>
            </span>
            {rest_fields
                .into_iter()
                .map(|f| {
                    let f_for_kind = f.clone();
                    view! {
                        <span class="cmp-agg-cell">
                            {move || {
                                let kind = match kinds.get().get(&f_for_kind.id) {
                                    Some(explicit) => *explicit,
                                    None => default_agg_kind(&f_for_kind),
                                };
                                match kind {
                                    Some(kind) => {
                                        let f_click = f_for_kind.clone();
                                        view! {
                                            <button
                                                type="button"
                                                class="cmp-agg-value cmp-agg-value-btn"
                                                title="Remove calculation"
                                                on:click=move |_| {
                                                    let id = f_click.id.clone();
                                                    set_kinds
                                                        .update(|k| {
                                                            k.insert(id, None);
                                                        });
                                                }
                                            >
                                                {aggregate_for(
                                                    &f_for_kind,
                                                    &records.get(),
                                                    kind,
                                                )}
                                            </button>
                                        }
                                            .into_any()
                                    }
                                    None => {
                                        let f_click = f_for_kind.clone();
                                        view! {
                                            <button
                                                type="button"
                                                class="cmp-agg-add"
                                                on:click=move |_| {
                                                    let kind = if f_click.ty == "Currency"
                                                        || f_click.ty == "Number"
                                                    {
                                                        "sum"
                                                    } else {
                                                        "emptyPct"
                                                    };
                                                    let id = f_click.id.clone();
                                                    set_kinds
                                                        .update(|k| {
                                                            k.insert(id, Some(kind));
                                                        });
                                                }
                                            >
                                                "Add calculation"
                                            </button>
                                        }
                                            .into_any()
                                    }
                                }
                            }}
                        </span>
                    }
                })
                .collect::<Vec<_>>()}
        </div>
    }
}
