//! The CalDAV calendar adapter behind the WP14 port
//! (Phase E, item 33): the calendar sibling of the IMAP
//! adapter, hand-rolled over the same TLS transport.
//! Reads are PROPFIND (Depth: 1, etags) plus GET of each
//! changed resource; events parse from iCalendar with
//! TZID times resolved through the domain's tz database
//! (item 34). A stream's checkpoint is the serialized
//! resource map — href to {etag, last payload} — so a
//! deletion can re-emit the last known event as a
//! cancellation instead of blanking it.
//!
//! Credentials follow the mail rule: a connection's
//! credential_ref names an environment prefix —
//! CALDAV_<REF>_URL, _USER, _PASS, _TLS — read from the
//! server process environment. A stream's
//! external_object_id is the collection path under that
//! base URL.
//!
//! Stated limits: recurring events are ingested as
//! their master record only (no expansion — the domain
//! has its own series machinery, and expansion is a
//! separate decision); submissions are refused, because
//! no domain path submits on a calendar connection in
//! this build (bookings write domain events directly).

use intendant_core_domain::syncprov::{
    BackfillPage, ProviderChange, ProviderConnection, ProviderPort, SubmitOutcome, SyncStream,
};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};

use crate::imap_provider::{base64_encode, connect};

// ------------------------------------------------------------ config

struct CalDavConfig {
    host: String,
    port: u16,
    tls: bool,
    base_path: String,
    user: String,
    pass: String,
}

fn parse_base_url(url: &str) -> Result<(String, u16, bool, String), String> {
    let (tls, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err("CALDAV URL must start with http:// or https://".to_string());
    };
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match hostport.rfind(':') {
        Some(i) => (
            hostport[..i].to_string(),
            hostport[i + 1..]
                .parse()
                .map_err(|_| "bad port in CALDAV URL".to_string())?,
        ),
        None => (hostport.to_string(), if tls { 443 } else { 80 }),
    };
    Ok((host, port, tls, path))
}

fn config_for(connection: &ProviderConnection) -> Result<CalDavConfig, String> {
    let reference = connection
        .credential_ref
        .clone()
        .ok_or_else(|| "connection has no credential_ref".to_string())?;
    let prefix = format!("CALDAV_{}", reference.to_uppercase().replace('-', "_"));
    let get = |key: &str| {
        std::env::var(format!("{prefix}_{key}"))
            .ok()
            .filter(|v| !v.is_empty())
    };
    let base_url = get("URL").ok_or_else(|| format!("{prefix}_URL is not set"))?;
    let (host, port, tls_from_url, base_path) = parse_base_url(&base_url)?;
    let tls = get("TLS").map(|v| v != "off").unwrap_or(tls_from_url);
    Ok(CalDavConfig {
        host,
        port,
        tls,
        base_path,
        user: get("USER").unwrap_or_else(|| connection.external_account.clone()),
        pass: get("PASS").ok_or_else(|| format!("{prefix}_PASS is not set"))?,
    })
}

// ------------------------------------------------------------ HTTP

struct HttpResponse {
    status: u16,
    body: Vec<u8>,
}

fn http_request(
    config: &CalDavConfig,
    method: &str,
    path: &str,
    extra_headers: &[(&str, String)],
    body: Option<&[u8]>,
) -> Result<HttpResponse, String> {
    let mut stream = connect(&config.host, config.port, config.tls)?;
    let auth = base64_encode(format!("{}:{}", config.user, config.pass).as_bytes());
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: Basic {auth}\r\nConnection: close\r\n",
        config.host
    );
    for (name, value) in extra_headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(bytes) = body {
        request.push_str(&format!("Content-Length: {}\r\n", bytes.len()));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .and_then(|_| {
            if let Some(bytes) = body {
                stream.write_all(bytes)?;
            }
            stream.flush()
        })
        .map_err(|e| format!("http write: {e}"))?;
    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .map_err(|e| format!("http read: {e}"))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("bad http status line: {status_line}"))?;
    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 || line == "\r\n" {
            break;
        }
        let lower = line.to_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            content_length = v.trim().parse().ok();
        }
        if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
            chunked = true;
        }
    }
    let mut body_bytes = Vec::new();
    if chunked {
        loop {
            let mut size_line = String::new();
            reader
                .read_line(&mut size_line)
                .map_err(|e| e.to_string())?;
            let size = usize::from_str_radix(size_line.trim().split(';').next().unwrap_or("0"), 16)
                .unwrap_or(0);
            if size == 0 {
                break;
            }
            let mut chunk = vec![0u8; size];
            reader.read_exact(&mut chunk).map_err(|e| e.to_string())?;
            body_bytes.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            reader.read_exact(&mut crlf).ok();
        }
    } else if let Some(len) = content_length {
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
        body_bytes = buf;
    } else {
        reader
            .read_to_end(&mut body_bytes)
            .map_err(|e| e.to_string())?;
    }
    Ok(HttpResponse {
        status,
        body: body_bytes,
    })
}

// ------------------------------------------------------------ PROPFIND

/// (href, etag) pairs from a PROPFIND multistatus body.
/// String scanning, namespace-agnostic: servers vary
/// their prefixes, the element names do not vary.
fn parse_propfind(xml: &str, collection_path: &str) -> Vec<(String, String)> {
    let lower = xml.to_lowercase();
    let mut out = Vec::new();
    for block in lower.split("response>").collect::<Vec<_>>().iter() {
        let href = extract_between(block, "href>", "</");
        let etag = extract_between(block, "getetag>", "</");
        if let (Some(href), Some(etag)) = (href, etag) {
            // The collection itself is not a resource.
            if href.trim_end_matches('/') == collection_path.trim_end_matches('/') {
                continue;
            }
            if block.contains("<collection") || block.contains(":collection") {
                continue;
            }
            out.push((href, etag.trim_matches('"').to_string()));
        }
    }
    out
}

fn extract_between(text: &str, open: &str, close: &str) -> Option<String> {
    let start = text.find(open)? + open.len();
    let end = text[start..].find(close)? + start;
    Some(text[start..end].trim().to_string())
}

// ------------------------------------------------------------ iCalendar

fn unfold_ical(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.replace("\r\n", "\n").split('\n') {
        if (raw.starts_with(' ') || raw.starts_with('\t')) && !lines.is_empty() {
            let last = lines.last_mut().unwrap();
            last.push_str(&raw[1..]);
        } else if !raw.is_empty() {
            lines.push(raw.to_string());
        }
    }
    lines
}

fn ical_unescape(value: &str) -> String {
    value
        .replace("\\n", "\n")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
}

/// Parse an iCalendar date-time value to epoch millis.
/// Forms: YYYYMMDD (all-day date), ...T......Z (UTC),
/// ...T...... with a TZID parameter (through the tz
/// database), or floating (read as UTC — stated limit).
fn parse_ical_datetime(value: &str, tzid: Option<&str>) -> Option<(i64, bool)> {
    let value = value.trim();
    if !value.contains('T') {
        // Date only: an all-day event's day, at UTC
        // midnight (the domain's all-day handling works
        // in UTC days).
        let (y, m, d) = (
            value.get(0..4)?.parse::<i64>().ok()?,
            value.get(4..6)?.parse::<u32>().ok()?,
            value.get(6..8)?.parse::<u32>().ok()?,
        );
        return Some((
            intendant_core_domain::tz::days_from_civil(y, m, d) * 86_400_000,
            true,
        ));
    }
    let (date, time) = value.split_once('T')?;
    let (y, m, d) = (
        date.get(0..4)?.parse::<i64>().ok()?,
        date.get(4..6)?.parse::<u32>().ok()?,
        date.get(6..8)?.parse::<u32>().ok()?,
    );
    let utc = time.ends_with('Z');
    let time = time.trim_end_matches('Z');
    let (hh, mm, ss) = (
        time.get(0..2)?.parse::<i64>().ok()?,
        time.get(2..4)?.parse::<i64>().ok()?,
        time.get(4..6)?.parse::<i64>().ok()?,
    );
    let local_ms = intendant_core_domain::tz::days_from_civil(y, m, d) * 86_400_000
        + (hh * 3600 + mm * 60 + ss) * 1000;
    if utc {
        return Some((local_ms, false));
    }
    if let Some(zone_name) = tzid {
        if let Some(zone) = intendant_core_domain::tz::load_zone(zone_name) {
            return Some((
                intendant_core_domain::tz::local_to_utc_ms(&zone, local_ms),
                false,
            ));
        }
    }
    Some((local_ms, false))
}

fn parse_vevents(ics: &str, calendar_id: &str) -> Vec<ProviderChange> {
    let lines = unfold_ical(ics);
    let mut changes = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut in_event = false;
    for line in &lines {
        if line == "BEGIN:VEVENT" {
            in_event = true;
            current = Vec::new();
        } else if line == "END:VEVENT" {
            in_event = false;
            if let Some(change) = vevent_change(&current, calendar_id) {
                changes.push(change);
            }
        } else if in_event {
            current.push(line.clone());
        }
    }
    changes
}

fn vevent_change(lines: &[String], calendar_id: &str) -> Option<ProviderChange> {
    let mut uid = String::new();
    let mut summary = String::new();
    let mut description = String::new();
    let mut start: Option<(i64, bool)> = None;
    let mut end: Option<(i64, bool)> = None;
    let mut organizer = String::new();
    let mut attendees: Vec<serde_json::Value> = Vec::new();
    let mut cancelled = false;
    let mut transparent = false;
    let mut sequence: u64 = 0;
    for line in lines {
        let (head, value) = match line.split_once(':') {
            Some(pair) => pair,
            None => continue,
        };
        let mut name = head;
        let mut tzid: Option<&str> = None;
        if let Some((n, params)) = head.split_once(';') {
            name = n;
            for param in params.split(';') {
                if let Some(z) = param.strip_prefix("TZID=") {
                    tzid = Some(z.trim_matches('"'));
                }
            }
        }
        let value = value.trim();
        match name {
            "UID" => uid = value.to_string(),
            "SUMMARY" => summary = ical_unescape(value),
            "DESCRIPTION" => description = ical_unescape(value),
            "DTSTART" => start = parse_ical_datetime(value, tzid),
            "DTEND" => end = parse_ical_datetime(value, tzid),
            "ORGANIZER" => {
                organizer = value
                    .trim_start_matches("mailto:")
                    .trim_start_matches("MAILTO:")
                    .to_string();
            }
            "ATTENDEE" => {
                let response = if head.contains("PARTSTAT=ACCEPTED") {
                    "accepted"
                } else if head.contains("PARTSTAT=DECLINED") {
                    "declined"
                } else if head.contains("PARTSTAT=TENTATIVE") {
                    "tentative"
                } else {
                    "pending"
                };
                attendees.push(serde_json::json!({
                    "email": value.trim_start_matches("mailto:").trim_start_matches("MAILTO:"),
                    "response": response,
                }));
            }
            "STATUS" => cancelled = value == "CANCELLED",
            "TRANSP" => transparent = value == "TRANSPARENT",
            "SEQUENCE" => sequence = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    if uid.is_empty() {
        return None;
    }
    let (start_ms, all_day) = start?;
    let end_ms = end.map(|(ms, _)| ms).unwrap_or(start_ms);
    let payload = serde_json::json!({
        "event_id": uid,
        "version": sequence,
        "title": summary,
        "description": description,
        "start_at": start_ms,
        "end_at": end_ms,
        "all_day": all_day,
        "free": transparent,
        "organizer_email": organizer,
        "attendees": attendees,
        "cancelled": cancelled,
    });
    Some(ProviderChange {
        external_object_id: calendar_id.to_string(),
        external_id: uid,
        version: sequence,
        checkpoint: String::new(),
        payload,
    })
}

// ------------------------------------------------------------ resource map

type ResourceMap = BTreeMap<String, ResourceEntry>;

#[derive(Debug, Clone)]
struct ResourceEntry {
    etag: String,
    payloads: Vec<serde_json::Value>,
}

fn map_to_checkpoint(map: &ResourceMap) -> String {
    let obj: serde_json::Map<String, serde_json::Value> = map
        .iter()
        .map(|(href, entry)| {
            (
                href.clone(),
                serde_json::json!({ "etag": entry.etag, "payloads": entry.payloads }),
            )
        })
        .collect();
    serde_json::Value::Object(obj).to_string()
}

fn map_from_checkpoint(checkpoint: &str) -> ResourceMap {
    let mut map = ResourceMap::new();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(checkpoint) {
        if let Some(obj) = value.as_object() {
            for (href, entry) in obj {
                let etag = entry["etag"].as_str().unwrap_or("").to_string();
                let payloads = entry["payloads"].as_array().cloned().unwrap_or_default();
                map.insert(href.clone(), ResourceEntry { etag, payloads });
            }
        }
    }
    map
}

fn collection_path(config: &CalDavConfig, stream: &SyncStream) -> String {
    let base = if config.base_path.ends_with('/') {
        config.base_path.clone()
    } else {
        format!("{}/", config.base_path)
    };
    format!(
        "{base}{}",
        stream.external_object_id.trim_start_matches('/')
    )
}

fn list_resources(config: &CalDavConfig, path: &str) -> Result<Vec<(String, String)>, String> {
    let body = br#"<?xml version="1.0" encoding="utf-8"?><propfind xmlns="DAV:"><prop><getetag/><resourcetype/></prop></propfind>"#;
    let response = http_request(
        config,
        "PROPFIND",
        path,
        &[
            ("Depth", "1".to_string()),
            ("Content-Type", "application/xml; charset=utf-8".to_string()),
        ],
        Some(body),
    )?;
    if response.status != 207 {
        return Err(format!("caldav propfind: status {}", response.status));
    }
    let xml = String::from_utf8_lossy(&response.body).to_string();
    Ok(parse_propfind(&xml, path))
}

fn fetch_entry(
    config: &CalDavConfig,
    calendar_id: &str,
    href: &str,
    etag: &str,
) -> Result<(ResourceEntry, Vec<ProviderChange>), String> {
    let response = http_request(config, "GET", href, &[], None)?;
    if response.status != 200 {
        return Err(format!("caldav get {href}: status {}", response.status));
    }
    let ics = String::from_utf8_lossy(&response.body).to_string();
    let changes = parse_vevents(&ics, calendar_id);
    let payloads: Vec<serde_json::Value> = changes.iter().map(|c| c.payload.clone()).collect();
    Ok((
        ResourceEntry {
            etag: etag.to_string(),
            payloads,
        },
        changes,
    ))
}

// ------------------------------------------------------------ the port

pub struct CalDavProvider;

const PAGE_SIZE: usize = 50;

impl ProviderPort for CalDavProvider {
    fn fetch_backfill_page(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
        cursor: Option<&str>,
    ) -> Result<BackfillPage, String> {
        let config = config_for(connection)?;
        let path = collection_path(&config, stream);
        let resources = list_resources(&config, &path)?;
        let after = cursor.unwrap_or("");
        let pending: Vec<&(String, String)> = resources
            .iter()
            .filter(|(href, _)| href.as_str() > after)
            .collect();
        let mut map = ResourceMap::new();
        // Rebuild the progressive map for everything up to
        // the cursor from a fresh listing is too costly;
        // the backfill checkpoint is only consumed by
        // head_checkpoint at completion, which rebuilds
        // the full map. Page checkpoints therefore carry
        // the entries served so far in this run.
        let mut changes = Vec::new();
        let mut last = after.to_string();
        for (href, etag) in pending.iter().take(PAGE_SIZE) {
            let (entry, mut entry_changes) =
                fetch_entry(&config, &stream.external_object_id, href, etag)?;
            map.insert(href.clone(), entry);
            for change in &mut entry_changes {
                change.checkpoint = map_to_checkpoint(&map);
            }
            changes.extend(entry_changes);
            last = href.clone();
        }
        let done = pending.len() <= PAGE_SIZE;
        Ok(BackfillPage {
            next_cursor: if done { None } else { Some(last) },
            changes,
            done,
        })
    }

    fn fetch_changes(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
        checkpoint: &str,
    ) -> Result<Vec<ProviderChange>, String> {
        let config = config_for(connection)?;
        let path = collection_path(&config, stream);
        let mut map = map_from_checkpoint(checkpoint);
        let resources = list_resources(&config, &path)?;
        let current: BTreeMap<String, String> = resources.into_iter().collect();
        let mut changes = Vec::new();
        // New and changed resources.
        for (href, etag) in &current {
            let stale = map.get(href).map(|e| e.etag != *etag).unwrap_or(true);
            if stale {
                let (entry, mut entry_changes) =
                    fetch_entry(&config, &stream.external_object_id, href, etag)?;
                map.insert(href.clone(), entry);
                for change in &mut entry_changes {
                    change.checkpoint = map_to_checkpoint(&map);
                }
                changes.extend(entry_changes);
            }
        }
        // Vanished resources: re-emit the last payloads as
        // cancellations.
        let vanished: Vec<String> = map
            .keys()
            .filter(|href| !current.contains_key(*href))
            .cloned()
            .collect();
        for href in vanished {
            if let Some(entry) = map.remove(&href) {
                for payload in &entry.payloads {
                    let mut cancelled = payload.clone();
                    cancelled["cancelled"] = serde_json::json!(true);
                    changes.push(ProviderChange {
                        external_object_id: stream.external_object_id.clone(),
                        external_id: payload["event_id"].as_str().unwrap_or("").to_string(),
                        version: payload["version"].as_u64().unwrap_or(0),
                        checkpoint: map_to_checkpoint(&map),
                        payload: cancelled,
                    });
                }
            }
        }
        Ok(changes)
    }

    fn head_checkpoint(
        &self,
        connection: &ProviderConnection,
        stream: &SyncStream,
    ) -> Result<String, String> {
        let config = config_for(connection)?;
        let path = collection_path(&config, stream);
        let resources = list_resources(&config, &path)?;
        let mut map = ResourceMap::new();
        for (href, etag) in &resources {
            let (entry, _) = fetch_entry(&config, &stream.external_object_id, href, etag)?;
            map.insert(href.clone(), entry);
        }
        Ok(map_to_checkpoint(&map))
    }

    fn submit(
        &self,
        _connection: &ProviderConnection,
        kind: &str,
        _idempotency_key: &str,
        _payload: &serde_json::Value,
    ) -> SubmitOutcome {
        SubmitOutcome::Rejected(format!(
            "calendar connections do not accept submissions in this build (kind {kind})"
        ))
    }

    fn revoke(&self, _connection: &ProviderConnection) -> Result<(), String> {
        Ok(())
    }
}
