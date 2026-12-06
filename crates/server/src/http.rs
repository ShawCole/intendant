//! The HTTP transport: a small JSON API over the domain, plus
//! static serving of the shared UI build.
//!
//! The transport holds no domain truth. Every API call derives
//! an actor context from the presented access token and the
//! workspace header, then calls the same domain operations the
//! protocol exposes. Errors cross the wire in the protocol's
//! shape ({class, message}) with the matching HTTP status.

use intendant_core_domain::inbox::InboxView;
use intendant_core_domain::{
    ActorContext, Classification, CollectionView, Domain, DomainError, Id, SearchQuery,
};
use intendant_core_store::{BlobStore, Store};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

pub struct App<S: Store + BlobStore> {
    pub domain: Domain<S>,
    /// Directory holding the built UI (index.html + assets). API
    /// routes take precedence; other GET paths serve files from
    /// here, falling back to index.html for the shell's routes.
    pub dist: PathBuf,
}

struct Request {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
    fn query_param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
    fn json(&self) -> Result<serde_json::Value, (u16, String)> {
        serde_json::from_slice(&self.body).map_err(|e| (400, format!("invalid JSON body: {e}")))
    }
}

fn url_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => out.push(b),
                    Err(_) => out.push(bytes[i]),
                }
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_request(stream: &mut std::net::TcpStream) -> Option<Request> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 1_048_576 {
            return None;
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let raw_path = parts.next()?.to_string();
    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let (k, v) = (k.trim().to_string(), v.trim().to_string());
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.parse().unwrap_or(0);
            }
            headers.push((k, v));
        }
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    let (path, query) = match raw_path.split_once('?') {
        Some((p, q)) => {
            let pairs = q
                .split('&')
                .filter(|s| !s.is_empty())
                .map(|pair| {
                    let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                    (url_decode(k), url_decode(v))
                })
                .collect();
            (url_decode(p), pairs)
        }
        None => (url_decode(&raw_path), Vec::new()),
    };
    Some(Request {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

struct Response {
    status: u16,
    content_type: String,
    body: Vec<u8>,
}

impl Response {
    fn json(status: u16, value: serde_json::Value) -> Response {
        Response {
            status,
            content_type: "application/json".to_string(),
            body: serde_json::to_vec(&value).unwrap_or_default(),
        }
    }
    fn error(status: u16, class: &str, message: &str) -> Response {
        Response::json(
            status,
            serde_json::json!({ "error": { "class": class, "message": message } }),
        )
    }
}

fn status_for(class: &str) -> u16 {
    match class {
        "validation" => 400,
        "unauthorised" => 401,
        "not_found" => 404,
        "unprocessable" => 422,
        "reauth_required" => 403,
        "rate_limited" => 429,
        "conflict" => 409,
        _ => 503,
    }
}

fn domain_error(e: DomainError) -> Response {
    Response::error(status_for(e.class()), e.class(), e.message())
}

type ApiResult = Result<Response, Response>;

fn ok(value: serde_json::Value) -> ApiResult {
    Ok(Response::json(200, value))
}

impl<S: Store + BlobStore> App<S> {
    fn ctx(&self, req: &Request) -> Result<ActorContext, Response> {
        let token = req
            .header("authorization")
            .and_then(|h| h.strip_prefix("Bearer "))
            .ok_or_else(|| Response::error(401, "unauthorised", "missing access token"))?;
        let workspace = req
            .header("x-workspace-id")
            .ok_or_else(|| Response::error(400, "validation", "missing workspace header"))?;
        let workspace_id = Id::parse(workspace)
            .ok_or_else(|| Response::error(400, "validation", "malformed workspace id"))?;
        self.domain
            .actor_context(token, workspace_id)
            .map_err(domain_error)
    }

    fn route(&self, req: &Request) -> ApiResult {
        let path = req.path.as_str();
        let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        match (req.method.as_str(), segments.as_slice()) {
            // ---- auth (development sign-in surface: this
            // deployment has no mail transport, so the code is
            // returned to the caller; a production deployment
            // delivers it by mail and never returns it) ----
            ("POST", ["api", "auth", "code"]) => {
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let email = body["email"].as_str().unwrap_or("");
                let code = self
                    .domain
                    .request_sign_in_code(email)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "code": code }))
            }
            ("POST", ["api", "auth", "redeem"]) => {
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let (user, tokens) = self
                    .domain
                    .redeem_sign_in_code(
                        body["email"].as_str().unwrap_or(""),
                        body["code"].as_str().unwrap_or(""),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "user": user,
                    "access_token": tokens.access_token,
                    "refresh_token": tokens.refresh_token,
                    "access_expires_at": tokens.access_expires_at,
                }))
            }
            ("POST", ["api", "workspaces"]) => {
                let token = req
                    .header("authorization")
                    .and_then(|h| h.strip_prefix("Bearer "))
                    .ok_or_else(|| Response::error(401, "unauthorised", "missing access token"))?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let ws = self
                    .domain
                    .create_workspace(token, body["name"].as_str().unwrap_or("Workspace"), false)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "id": ws.id.to_hex(),
                    "name": ws.name,
                }))
            }
            ("GET", ["api", "session"]) => {
                let ctx = self.ctx(req)?;
                ok(serde_json::json!({
                    "user_id": ctx.user_id.to_hex(),
                    "workspace_id": ctx.workspace_id.to_hex(),
                    "membership_id": ctx.membership_id.to_hex(),
                    "role": format!("{:?}", ctx.role),
                }))
            }
            // ---- inbox ----
            ("POST", ["api", "inbox", "pump"]) => {
                let ctx = self.ctx(req)?;
                let n = self
                    .domain
                    .pump_inbox_events(ctx.workspace_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "processed": n }))
            }
            ("GET", ["api", "inbox", "counts"]) => {
                let ctx = self.ctx(req)?;
                let counts = self.domain.inbox_counts(&ctx).map_err(domain_error)?;
                let mut map = serde_json::Map::new();
                for (view, n) in counts {
                    map.insert(format!("{view:?}").to_lowercase(), serde_json::json!(n));
                }
                ok(serde_json::Value::Object(map))
            }
            ("GET", ["api", "inbox"]) => {
                let ctx = self.ctx(req)?;
                let view = match req.query_param("view").unwrap_or("default") {
                    "signal" => InboxView::Signal,
                    "noise" => InboxView::Noise,
                    "snoozed" => InboxView::Snoozed,
                    "done" => InboxView::Done,
                    _ => InboxView::Default,
                };
                let page: usize = req
                    .query_param("page")
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(0);
                let entries = self
                    .domain
                    .list_inbox(&ctx, view, req.query_param("kind"), page)
                    .map_err(domain_error)?;
                let mut out = Vec::new();
                for entry in entries {
                    let item = self.domain.item_by_id(entry.target_item_id).ok().flatten();
                    out.push(serde_json::json!({
                        "id": entry.id.to_hex(),
                        "target_item_id": entry.target_item_id.to_hex(),
                        "target_title": item.as_ref().map(|i| i.title.clone()),
                        "target_type": item.as_ref().map(|i| i.item_type.clone()),
                        "reasons": entry.reasons.iter().filter(|r| r.live).map(|r| format!("{:?}", r.reason)).collect::<Vec<_>>(),
                        "triage": format!("{:?}", entry.triage),
                        "seen": format!("{:?}", entry.seen),
                        "classification": format!("{:?}", entry.classification),
                        "activity_at": entry.activity_at,
                        "snooze_wake_at": entry.snooze_wake_at,
                    }));
                }
                ok(serde_json::json!({ "entries": out }))
            }
            ("POST", ["api", "inbox", id, "done"]) => {
                let ctx = self.ctx(req)?;
                let entry_id = parse_id(id)?;
                let outcome = self
                    .domain
                    .mark_inbox_done(&ctx, entry_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "outcome": format!("{outcome:?}") }))
            }
            ("POST", ["api", "inbox", id, "snooze"]) => {
                let ctx = self.ctx(req)?;
                let entry_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let wake_at = body["wake_at"].as_i64().unwrap_or(0);
                let outcome = self
                    .domain
                    .snooze_inbox_entry(&ctx, entry_id, wake_at)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "outcome": format!("{outcome:?}") }))
            }
            ("POST", ["api", "inbox", id, "reopen"]) => {
                let ctx = self.ctx(req)?;
                let entry_id = parse_id(id)?;
                let outcome = self
                    .domain
                    .reopen_inbox_entry(&ctx, entry_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "outcome": format!("{outcome:?}") }))
            }
            ("POST", ["api", "inbox", id, "reclassify"]) => {
                let ctx = self.ctx(req)?;
                let entry_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let classification = match body["classification"].as_str().unwrap_or("") {
                    "Noise" => Classification::Noise,
                    _ => Classification::Signal,
                };
                let with_rule = body["with_rule"].as_bool().unwrap_or(false);
                let outcome = self
                    .domain
                    .reclassify_inbox_entry(&ctx, entry_id, classification, with_rule)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "outcome": format!("{outcome:?}") }))
            }
            // ---- search and commands ----
            ("GET", ["api", "search"]) => {
                let ctx = self.ctx(req)?;
                let text = req.query_param("text").unwrap_or("").to_string();
                let response = self
                    .domain
                    .search(
                        &ctx,
                        &SearchQuery {
                            text,
                            ..Default::default()
                        },
                    )
                    .map_err(domain_error)?;
                let results: Vec<serde_json::Value> = response
                    .results
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "item_id": r.item.id.to_hex(),
                            "title": r.item.title,
                            "item_type": r.item.item_type,
                            "snippet": r.snippet,
                            "related": r.related,
                            "matched_field": r.matched_field,
                        })
                    })
                    .collect();
                ok(serde_json::json!({ "results": results }))
            }
            ("GET", ["api", "commands"]) => {
                let ctx = self.ctx(req)?;
                let menu = self
                    .domain
                    .command_menu(&ctx, req.query_param("filter").unwrap_or(""))
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "commands": menu.commands.iter().map(|c| serde_json::json!({
                        "id": c.id, "label": c.label, "enabled": c.enabled
                    })).collect::<Vec<_>>(),
                    "recent": menu.recent.iter().map(|i| serde_json::json!({
                        "item_id": i.id.to_hex(), "title": i.title, "item_type": i.item_type
                    })).collect::<Vec<_>>(),
                    "people": menu.people.iter().map(|p| serde_json::json!({
                        "user_id": p.user_id.to_hex(), "display_name": p.display_name, "email": p.email
                    })).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "items"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let item = self
                    .domain
                    .create_item(
                        &ctx,
                        body["item_type"].as_str().unwrap_or(""),
                        body["title"].as_str().unwrap_or(""),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "id": item.id.to_hex(),
                    "title": item.title,
                    "item_type": item.item_type,
                }))
            }
            // ---- layout ----
            ("GET", ["api", "layout"]) => {
                let ctx = self.ctx(req)?;
                let class = req.query_param("class").unwrap_or("desktop");
                let layout = self.domain.get_layout(&ctx, class).map_err(domain_error)?;
                ok(serde_json::json!({
                    "document": layout.document,
                    "updated_at": layout.updated_at,
                }))
            }
            ("PUT", ["api", "layout"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let class = body["class"].as_str().unwrap_or("desktop");
                let layout = self
                    .domain
                    .save_layout(&ctx, class, body["document"].clone())
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "document": layout.document,
                    "updated_at": layout.updated_at,
                }))
            }
            // ---- files ----
            ("GET", ["api", "files"]) => {
                let ctx = self.ctx(req)?;
                let view = match req.query_param("view").unwrap_or("default") {
                    "mail_attachments" => CollectionView::MailAttachments,
                    "owned" => CollectionView::Owned,
                    "shared" => CollectionView::SharedWithMe,
                    _ => CollectionView::Default,
                };
                let files = self
                    .domain
                    .list_collection(&ctx, view, None, 0)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "files": files }))
            }
            ("POST", ["api", "files"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let bytes = base64_decode(body["content_base64"].as_str().unwrap_or(""))
                    .ok_or_else(|| Response::error(400, "validation", "invalid base64 content"))?;
                let record = self
                    .domain
                    .upload_file(
                        &ctx,
                        body["name"].as_str().unwrap_or("file"),
                        None,
                        body["content_type"]
                            .as_str()
                            .unwrap_or("application/octet-stream"),
                        &bytes,
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "file": record }))
            }
            ("GET", ["api", "files", id, "download"]) => {
                let ctx = self.ctx(req)?;
                let file_id = parse_id(id)?;
                let (record, bytes) = self
                    .domain
                    .download_file(&ctx, file_id)
                    .map_err(domain_error)?;
                Ok(Response {
                    status: 200,
                    content_type: record.content_type.clone(),
                    body: bytes,
                })
            }
            _ => Err(Response::error(404, "not_found", "no such route")),
        }
    }

    fn serve_static(&self, req: &Request) -> Response {
        let rel = req.path.trim_start_matches('/');
        let candidate = if rel.is_empty() {
            self.dist.join("index.html")
        } else {
            self.dist.join(rel)
        };
        let file = if candidate.is_file() {
            candidate
        } else {
            self.dist.join("index.html")
        };
        match std::fs::read(&file) {
            Ok(bytes) => Response {
                status: 200,
                content_type: content_type_for(&file),
                body: bytes,
            },
            Err(_) => Response::error(404, "not_found", "ui build not found"),
        }
    }
}

fn parse_id(text: &str) -> Result<Id, Response> {
    Id::parse(text).ok_or_else(|| Response::error(400, "validation", "malformed id"))
}

fn content_type_for(path: &std::path::Path) -> String {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// Minimal base64 decoder (standard alphabet, padding optional).
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    fn value(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for group in clean.chunks(4) {
        if group.len() < 2 {
            return None;
        }
        let mut vals = [0u8; 4];
        let mut pad = 0;
        for (i, b) in group.iter().enumerate() {
            if *b == b'=' {
                pad += 1;
                vals[i] = 0;
            } else {
                vals[i] = value(*b)?;
            }
        }
        let n = ((vals[0] as u32) << 18)
            | ((vals[1] as u32) << 12)
            | ((vals[2] as u32) << 6)
            | vals[3] as u32;
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// Serve the app on an already-bound listener, one thread per
/// connection. Runs until the listener is dropped or the
/// process ends.
pub fn serve_listener<S: Store + BlobStore + 'static>(
    app: Arc<App<S>>,
    listener: TcpListener,
) -> std::io::Result<()> {
    for stream in listener.incoming() {
        let mut stream = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        let app = app.clone();
        std::thread::spawn(move || {
            if let Some(req) = parse_request(&mut stream) {
                let response = if req.path.starts_with("/api/") {
                    match app.route(&req) {
                        Ok(r) => r,
                        Err(r) => r,
                    }
                } else if req.method == "GET" {
                    app.serve_static(&req)
                } else {
                    Response::error(404, "not_found", "no such route")
                };
                let reason = match response.status {
                    200 => "OK",
                    400 => "Bad Request",
                    401 => "Unauthorized",
                    403 => "Forbidden",
                    404 => "Not Found",
                    409 => "Conflict",
                    422 => "Unprocessable Entity",
                    429 => "Too Many Requests",
                    _ => "Service Unavailable",
                };
                let head = format!(
                    "HTTP/1.1 {} {}\r\ncontent-type: {}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    response.status,
                    reason,
                    response.content_type,
                    response.body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&response.body);
                let _ = stream.flush();
            }
        });
    }
    Ok(())
}
