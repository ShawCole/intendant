//! The HTTP transport: a small JSON API over the domain, plus
//! static serving of the shared UI build.
//!
//! The transport holds no domain truth. Every API call derives
//! an actor context from the presented access token and the
//! workspace header, then calls the same domain operations the
//! protocol exposes. Errors cross the wire in the protocol's
//! shape ({class, message}) with the matching HTTP status.

use intendant_core_domain::databases::{
    CellValue, FieldSpec, FieldType, QuerySource, SelectOption, ViewKind, ViewScope,
};
use intendant_core_domain::documents::Placement;
use intendant_core_domain::inbox::InboxView;
use intendant_core_domain::messaging::{ChannelVisibility, NotificationPreference, SendMessage};
use intendant_core_domain::richtext::{Inline, RichText};
use intendant_core_domain::tasks::{
    AssigneeKind, CreateTask, GroupBy, Priority, TaskSort, TaskStatus, TaskViewKind,
};
use intendant_core_domain::{
    ActorContext, Classification, CollectionView, Domain, DomainError, Id, SearchQuery,
};

fn field_type_from_json(text: &str) -> Option<FieldType> {
    Some(match text {
        "text" => FieldType::Text,
        "long_text" => FieldType::LongText,
        "number" => FieldType::Number,
        "checkbox" => FieldType::Checkbox,
        "date" => FieldType::Date,
        "date_time" => FieldType::DateTime,
        "select" => FieldType::Select,
        "multi_select" => FieldType::MultiSelect,
        "currency" => FieldType::Currency,
        "rating" => FieldType::Rating,
        "url" => FieldType::Url,
        "email" => FieldType::Email,
        "phone" => FieldType::Phone,
        "text_array" => FieldType::TextArray,
        "json" => FieldType::Json,
        "files" => FieldType::FilesRef,
        "formula" => FieldType::Formula,
        "relation" => FieldType::Relation,
        _ => return None,
    })
}

fn field_spec_from_json(body: &serde_json::Value) -> Result<FieldSpec, Response> {
    let field_type = body["type"]
        .as_str()
        .and_then(field_type_from_json)
        .ok_or_else(|| Response::error(400, "validation", "unknown field type"))?;
    let mut spec = FieldSpec::new(
        body["name"].as_str().unwrap_or(""),
        body["label"].as_str().unwrap_or(""),
        field_type,
    );
    if let Some(options) = body["options"].as_array() {
        spec.options = options
            .iter()
            .map(|o| {
                let value = o
                    .get("value")
                    .and_then(|v| v.as_str())
                    .unwrap_or_else(|| o.as_str().unwrap_or(""))
                    .to_string();
                SelectOption {
                    label: o
                        .get("label")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&value)
                        .to_string(),
                    value,
                    active: o.get("active").and_then(|v| v.as_bool()).unwrap_or(true),
                }
            })
            .collect();
    }
    spec.searchable = body["searchable"].as_bool().unwrap_or(false);
    spec.unique = body["unique"].as_bool().unwrap_or(false);
    spec.formula = body["formula"].as_str().map(|f| f.to_string());
    Ok(spec)
}

fn cell_from_json(body: &serde_json::Value) -> Result<Option<CellValue>, Response> {
    if body.is_null() {
        return Ok(None);
    }
    serde_json::from_value(body.clone())
        .map(Some)
        .map_err(|_| Response::error(400, "validation", "invalid cell value"))
}

fn row_view_json(view: &intendant_core_domain::databases::RowView) -> serde_json::Value {
    serde_json::json!({
        "id": view.record.id.to_hex(),
        "label": view.label,
        "values": view.values.iter().map(|(k, v)| (k.clone(), serde_json::to_value(v).unwrap_or(serde_json::Value::Null))).collect::<serde_json::Map<String, serde_json::Value>>(),
        "relations": serde_json::to_value(&view.relations).unwrap_or(serde_json::Value::Null),
        "broken_formulas": view.broken_formulas.iter().map(|f| f.to_hex()).collect::<Vec<_>>(),
        "position": view.record.position,
        "created_at": view.record.created_at,
        "updated_at": view.record.updated_at,
    })
}

fn database_json(object: &intendant_core_domain::databases::ObjectDefinition) -> serde_json::Value {
    serde_json::json!({
        "id": object.id.to_hex(),
        "name": object.name,
        "label_field_id": object.label_field_id.to_hex(),
        "created_at": object.created_at,
    })
}

fn field_json(field: &intendant_core_domain::databases::FieldDefinition) -> serde_json::Value {
    serde_json::json!({
        "id": field.id.to_hex(),
        "name": field.name,
        "label": field.label,
        "type": format!("{:?}", field.field_type),
        "options": field.options.iter().map(|o| serde_json::json!({
            "value": o.value, "label": o.label, "active": o.active,
        })).collect::<Vec<_>>(),
        "searchable": field.searchable,
        "unique": field.unique,
        "state": format!("{:?}", field.state),
        "system": field.system,
    })
}

fn task_json(task: &intendant_core_domain::tasks::Task) -> serde_json::Value {
    serde_json::json!({
        "id": task.id.to_hex(),
        "title": task.title,
        "description_text": task.description.plain_text(),
        "status": task.status.label(),
        "priority": task.priority.map(|p| p.label()),
        "assignees": task.assignees.iter().map(|a| serde_json::json!({
            "actor_id": a.actor_id.to_hex(),
            "kind": format!("{:?}", a.kind),
        })).collect::<Vec<_>>(),
        "creator_id": task.creator_id.to_hex(),
        "project_id": task.project_id.map(|p| p.to_hex()),
        "team_shared": task.team_shared,
        "deleted_at": task.deleted_at,
        "created_at": task.created_at,
        "updated_at": task.updated_at,
    })
}

fn document_json(document: &intendant_core_domain::documents::DocumentRecord) -> serde_json::Value {
    serde_json::json!({
        "id": document.id.to_hex(),
        "name": document.name,
        "body_text": document.body.plain_text(),
        "folder_id": document.folder_id.map(|f| f.to_hex()),
        "owner_id": document.owner_id.to_hex(),
        "forked_from": document.forked_from.map(|(src, ord)| serde_json::json!({
            "document_id": src.to_hex(), "version": ord,
        })),
        "created_at": document.created_at,
        "updated_at": document.updated_at,
    })
}

fn project_json(project: &intendant_core_domain::tasks::Project) -> serde_json::Value {
    serde_json::json!({
        "id": project.id.to_hex(),
        "name": project.name,
        "description_text": project.description.plain_text(),
        "status": project.status.label(),
        "priority": project.priority.map(|p| p.label()),
        "creator_id": project.creator_id.to_hex(),
        "team_shared": project.team_shared,
        "created_at": project.created_at,
        "updated_at": project.updated_at,
    })
}

fn space_json(space: &intendant_core_domain::messaging::MessagingSpace) -> serde_json::Value {
    serde_json::json!({
        "id": space.space_id.to_hex(),
        "kind": format!("{:?}", space.kind),
        "visibility": space.visibility.map(|v| format!("{v:?}")),
        "name": space.name,
        "picture": space.picture,
        "archived": space.archived,
        "created_by": space.created_by.to_hex(),
        "created_at": space.created_at,
    })
}

fn message_json(view: &intendant_core_domain::messaging::MessageView) -> serde_json::Value {
    let message = &view.message;
    serde_json::json!({
        "id": message.id.to_hex(),
        "space_id": message.space_id.to_hex(),
        "author_id": message.author_id.to_hex(),
        "author_kind": format!("{:?}", message.author_kind),
        "text": message.visible_text(),
        "thread_root": message.thread_root.map(|r| r.to_hex()),
        "position": message.position,
        "edited_at": message.edited_at,
        "deleted": message.deleted,
        "created_at": message.created_at,
        "reply_count": view.reply_count,
        "collapsed_count": view.collapsed_count,
        "inline_replies": view.inline_replies.iter().map(|r| serde_json::json!({
            "id": r.id.to_hex(),
            "author_id": r.author_id.to_hex(),
            "text": r.visible_text(),
            "position": r.position,
            "created_at": r.created_at,
        })).collect::<Vec<_>>(),
        "reactions": view.reactions.iter().map(|r| serde_json::json!({
            "symbol": r.symbol,
            "count": r.count,
            "mine": r.mine,
        })).collect::<Vec<_>>(),
    })
}

/// Build a message body from the wire shape: plain text plus
/// optional mention identifier arrays (member and item).
fn message_body(body: &serde_json::Value) -> RichText {
    let text = body["text"].as_str().unwrap_or("");
    let mut inlines = vec![Inline::plain(text)];
    if let Some(members) = body["mention_member_ids"].as_array() {
        for member in members {
            if let Some(id) = member.as_str().and_then(Id::parse) {
                inlines.push(Inline::mention_member(
                    id,
                    format!(" @{}", &id.to_hex()[..8]),
                ));
            }
        }
    }
    if let Some(items) = body["mention_item_ids"].as_array() {
        for item in items {
            if let Some(id) = item.as_str().and_then(Id::parse) {
                inlines.push(Inline::mention_item(
                    id,
                    format!(" [{}]", &id.to_hex()[..8]),
                ));
            }
        }
    }
    RichText {
        blocks: vec![intendant_core_domain::richtext::Block::Paragraph { inlines }],
    }
}

fn id_array(body: &serde_json::Value, key: &str) -> Vec<Id> {
    body[key]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|v| v.as_str().and_then(Id::parse))
                .collect()
        })
        .unwrap_or_default()
}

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
    /// The deployment's provider adapter behind the WP14 port.
    /// This build wires the faithful simulated provider; a
    /// deployment with real provider adapters replaces it here
    /// (ledger entry 138).
    pub provider: std::sync::Arc<intendant_core_domain::syncprov::SimulatedProvider>,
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
        if let Some(result) = self.route_m5(req, &segments) {
            return result;
        }
        if let Some(result) = self.route_m3(req, &segments) {
            return result;
        }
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
            // ---- tasks & projects (S12) ----
            ("POST", ["api", "tasks"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let priority = match body["priority"].as_str() {
                    Some(text) => Some(Priority::parse(text).ok_or_else(|| {
                        Response::error(400, "validation", "priority outside the verified set")
                    })?),
                    None => None,
                };
                let project_id = match body["project_id"].as_str() {
                    Some(text) => Some(parse_id(text)?),
                    None => None,
                };
                let created = self
                    .domain
                    .create_task(
                        &ctx,
                        CreateTask {
                            title: body["title"].as_str().unwrap_or("").to_string(),
                            description: body["description_text"]
                                .as_str()
                                .map(RichText::from_plain)
                                .unwrap_or_default(),
                            priority,
                            project_id,
                            team_shared: body["team_shared"].as_bool(),
                            team_context: body["team_context"].as_bool().unwrap_or(true),
                            ..Default::default()
                        },
                    )
                    .map_err(domain_error)?;
                ok(task_json(&created))
            }
            ("GET", ["api", "tasks"]) => {
                let ctx = self.ctx(req)?;
                let kind = match req.query_param("view").unwrap_or("all") {
                    "my" => TaskViewKind::MyTasks,
                    "created" => TaskViewKind::CreatedByMe,
                    _ => TaskViewKind::AllTasks,
                };
                let group_by = match req.query_param("group_by").unwrap_or("none") {
                    "priority" => GroupBy::Priority,
                    "status" => GroupBy::Status,
                    "assignee" => GroupBy::Assignee,
                    _ => GroupBy::None,
                };
                let page = self
                    .domain
                    .query_tasks(&ctx, kind, None, group_by, TaskSort::UpdatedDesc, None, 200)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "total": page.total,
                    "groups": page.groups.iter().map(|g| serde_json::json!({
                        "label": g.label,
                        "tasks": g.tasks.iter().map(task_json).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                }))
            }
            ("GET", ["api", "tasks", id]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let found = self.domain.get_task(&ctx, task_id).map_err(domain_error)?;
                ok(task_json(&found))
            }
            ("POST", ["api", "tasks", id, "status"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let status = body["status"]
                    .as_str()
                    .and_then(TaskStatus::parse)
                    .ok_or_else(|| {
                        Response::error(400, "validation", "status outside the verified set")
                    })?;
                let updated = self
                    .domain
                    .set_task_status(&ctx, task_id, status)
                    .map_err(domain_error)?;
                ok(task_json(&updated))
            }
            ("POST", ["api", "tasks", id, "assign"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let actor_id = parse_id(body["actor_id"].as_str().unwrap_or(""))?;
                let kind = match body["kind"].as_str().unwrap_or("Member") {
                    "Agent" => AssigneeKind::Agent,
                    _ => AssigneeKind::Member,
                };
                let updated = self
                    .domain
                    .assign_task(&ctx, task_id, actor_id, kind)
                    .map_err(domain_error)?;
                ok(task_json(&updated))
            }
            ("POST", ["api", "tasks", id, "delete"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let deleted = self
                    .domain
                    .delete_task(&ctx, task_id)
                    .map_err(domain_error)?;
                ok(task_json(&deleted))
            }
            ("POST", ["api", "tasks", id, "restore"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let restored = self
                    .domain
                    .restore_task(&ctx, task_id)
                    .map_err(domain_error)?;
                ok(task_json(&restored))
            }
            ("GET", ["api", "tasks", id, "comments"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let comments = self
                    .domain
                    .list_discussion(&ctx, task_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "comments": comments.iter().map(|c| serde_json::json!({
                        "id": c.id.to_hex(),
                        "author_id": c.author_id.to_hex(),
                        "text": c.body.plain_text(),
                        "system_ref": c.system_ref,
                        "created_at": c.created_at,
                        "edited_at": c.edited_at,
                    })).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "tasks", id, "comments"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let comment = self
                    .domain
                    .add_discussion_comment(
                        &ctx,
                        task_id,
                        RichText::from_plain(body["text"].as_str().unwrap_or("")),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "id": comment.id.to_hex(),
                    "text": comment.body.plain_text(),
                    "created_at": comment.created_at,
                }))
            }
            ("POST", ["api", "tasks", "bulk-from-checklist"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let document_id = parse_id(body["document_id"].as_str().unwrap_or(""))?;
                let items: Vec<String> = body["items"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let outcome = self
                    .domain
                    .create_tasks_bulk_from_checklist(&ctx, document_id, &items, true)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "created": outcome.created.iter().map(task_json).collect::<Vec<_>>(),
                    "skipped": outcome.skipped.iter().map(|(i, text)| serde_json::json!({
                        "index": i, "text": text,
                    })).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "projects"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let priority = match body["priority"].as_str() {
                    Some(text) => Some(Priority::parse(text).ok_or_else(|| {
                        Response::error(400, "validation", "priority outside the verified set")
                    })?),
                    None => None,
                };
                let created = self
                    .domain
                    .create_project(
                        &ctx,
                        body["name"].as_str().unwrap_or(""),
                        body["description_text"]
                            .as_str()
                            .map(RichText::from_plain)
                            .unwrap_or_default(),
                        priority,
                        vec![],
                        None,
                        body["team_shared"].as_bool().unwrap_or(true),
                    )
                    .map_err(domain_error)?;
                ok(project_json(&created))
            }
            ("GET", ["api", "projects"]) => {
                let ctx = self.ctx(req)?;
                let projects = self.domain.list_projects(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({
                    "projects": projects.iter().map(project_json).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "projects", id, "delete"]) => {
                let ctx = self.ctx(req)?;
                let project_id = parse_id(id)?;
                self.domain
                    .delete_project(&ctx, project_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "deleted": true }))
            }
            // ---- documents (S13) ----
            ("POST", ["api", "documents"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let placement = match body["folder_id"].as_str() {
                    Some(text) => Placement::Folder(parse_id(text)?),
                    None => Placement::Root,
                };
                let created = self
                    .domain
                    .create_document(
                        &ctx,
                        body["name"].as_str().unwrap_or(""),
                        placement,
                        body["body_text"]
                            .as_str()
                            .map(RichText::from_plain)
                            .unwrap_or_default(),
                    )
                    .map_err(domain_error)?;
                ok(document_json(&created))
            }
            ("GET", ["api", "documents"]) => {
                let ctx = self.ctx(req)?;
                let documents = self.domain.list_documents(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({
                    "documents": documents.iter().map(document_json).collect::<Vec<_>>(),
                }))
            }
            ("GET", ["api", "documents", id]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let read = self
                    .domain
                    .read_document(&ctx, document_id, &self.domain)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "document": document_json(&read.document),
                    "embedded": read.embedded.iter().map(|r| match r {
                        intendant_core_domain::documents::EmbeddedResolution::Live { target_id, kind, summary } =>
                            serde_json::json!({ "state": "live", "target_id": target_id.to_hex(), "kind": format!("{kind:?}"), "summary": summary }),
                        intendant_core_domain::documents::EmbeddedResolution::Inaccessible { target_id, kind } =>
                            serde_json::json!({ "state": "inaccessible", "target_id": target_id.to_hex(), "kind": format!("{kind:?}") }),
                        intendant_core_domain::documents::EmbeddedResolution::Unavailable { target_id, kind } =>
                            serde_json::json!({ "state": "unavailable", "target_id": target_id.to_hex(), "kind": format!("{kind:?}") }),
                    }).collect::<Vec<_>>(),
                    "discussion": read.discussion.iter().map(|c| serde_json::json!({
                        "id": c.id.to_hex(),
                        "author_id": c.author_id.to_hex(),
                        "text": c.body.plain_text(),
                        "created_at": c.created_at,
                    })).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "documents", id, "edit"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let updated = self
                    .domain
                    .edit_body(
                        &ctx,
                        document_id,
                        body["body_text"]
                            .as_str()
                            .map(RichText::from_plain)
                            .unwrap_or_default(),
                    )
                    .map_err(domain_error)?;
                ok(document_json(&updated))
            }
            ("GET", ["api", "documents", id, "comments"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let comments = self
                    .domain
                    .list_comments(&ctx, document_id, true)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "comments": comments.iter().map(|c| serde_json::json!({
                        "id": c.id.to_hex(),
                        "author_id": c.author_id.to_hex(),
                        "text": c.body.plain_text(),
                        "resolved": c.resolved,
                        "anchor": match &c.anchor {
                            intendant_core_domain::documents::CommentAnchor::Document => serde_json::json!({ "kind": "document" }),
                            intendant_core_domain::documents::CommentAnchor::Selection { start, len, detached, .. } =>
                                serde_json::json!({ "kind": "selection", "start": start, "len": len, "detached": detached }),
                        },
                        "created_at": c.created_at,
                    })).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "documents", id, "comments"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let selection = match (
                    body["selection_start"].as_u64(),
                    body["selection_end"].as_u64(),
                ) {
                    (Some(start), Some(end)) => Some((start as usize, end as usize)),
                    _ => None,
                };
                let comment = self
                    .domain
                    .add_comment(
                        &ctx,
                        document_id,
                        RichText::from_plain(body["text"].as_str().unwrap_or("")),
                        selection,
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "id": comment.id.to_hex(),
                    "text": comment.body.plain_text(),
                    "created_at": comment.created_at,
                }))
            }
            ("GET", ["api", "documents", id, "history"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let versions = self
                    .domain
                    .list_versions(&ctx, document_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "versions": versions.iter().map(|v| serde_json::json!({
                        "ordinal": v.ordinal,
                        "name": v.name,
                        "body_text": v.body.plain_text(),
                        "primary_editor": v.primary_editor.to_hex(),
                        "restored_from": v.restored_from,
                        "created_at": v.created_at,
                    })).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "documents", id, "restore"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let ordinal = body["ordinal"].as_u64().unwrap_or(0);
                let outcome = self
                    .domain
                    .restore_version(&ctx, document_id, ordinal)
                    .map_err(domain_error)?;
                match outcome {
                    intendant_core_domain::documents::RestoreOutcome::Restored(v) => {
                        ok(serde_json::json!({
                            "restored": true, "ordinal": v.ordinal,
                        }))
                    }
                    intendant_core_domain::documents::RestoreOutcome::AlreadyCurrent => {
                        ok(serde_json::json!({
                            "restored": false, "already_current": true,
                        }))
                    }
                }
            }
            ("POST", ["api", "documents", id, "fork"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let ordinal = body["ordinal"].as_u64().unwrap_or(0);
                let fork = self
                    .domain
                    .fork_version(&ctx, document_id, ordinal)
                    .map_err(domain_error)?;
                ok(document_json(&fork))
            }
            ("GET", ["api", "documents", id, "export"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let markdown = self
                    .domain
                    .export_markdown(&ctx, document_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "markdown": markdown }))
            }
            ("POST", ["api", "documents", id, "convert-checklist"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let outcome = self
                    .domain
                    .convert_checklist_to_tasks(&ctx, document_id, None, true)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "created": outcome.created.iter().map(task_json).collect::<Vec<_>>(),
                    "skipped": outcome.skipped.iter().map(|(i, text)| serde_json::json!({
                        "index": i, "text": text,
                    })).collect::<Vec<_>>(),
                }))
            }

            // ---- messaging (S11) ----
            ("POST", ["api", "messaging", "channels"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let visibility = match body["visibility"].as_str().unwrap_or("team") {
                    "private" => ChannelVisibility::Private,
                    _ => ChannelVisibility::TeamVisible,
                };
                let created = self
                    .domain
                    .create_channel(
                        &ctx,
                        body["name"].as_str().unwrap_or(""),
                        visibility,
                        body["picture"].as_str().map(|s| s.to_string()),
                        &id_array(&body, "participant_ids"),
                    )
                    .map_err(domain_error)?;
                ok(space_json(&created))
            }
            ("GET", ["api", "messaging", "directory"]) => {
                let ctx = self.ctx(req)?;
                let spaces = self.domain.channel_directory(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({
                    "spaces": spaces.iter().map(space_json).collect::<Vec<_>>(),
                }))
            }
            ("GET", ["api", "messaging", "spaces"]) => {
                let ctx = self.ctx(req)?;
                let spaces = self.domain.list_my_spaces(&ctx).map_err(domain_error)?;
                let mut out = Vec::new();
                for space in &spaces {
                    let mut entry = space_json(space);
                    entry["unread_count"] = serde_json::json!(self
                        .domain
                        .unread_count(&ctx, space.space_id)
                        .unwrap_or(0));
                    out.push(entry);
                }
                ok(serde_json::json!({ "spaces": out }))
            }
            ("POST", ["api", "messaging", "dm"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let other = parse_id(body["user_id"].as_str().unwrap_or(""))?;
                let space = self
                    .domain
                    .open_direct_message(&ctx, other)
                    .map_err(domain_error)?;
                ok(space_json(&space))
            }
            ("POST", ["api", "messaging", "groups"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let space = self
                    .domain
                    .create_group_conversation(
                        &ctx,
                        body["name"].as_str(),
                        &id_array(&body, "participant_ids"),
                    )
                    .map_err(domain_error)?;
                ok(space_json(&space))
            }
            ("POST", ["api", "messaging", "spaces", id, "join"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let space = self
                    .domain
                    .join_channel(&ctx, space_id)
                    .map_err(domain_error)?;
                ok(space_json(&space))
            }
            ("POST", ["api", "messaging", "spaces", id, "leave"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                self.domain
                    .leave_messaging_space(&ctx, space_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "left": true }))
            }
            ("POST", ["api", "messaging", "spaces", id, "archive"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let space = self
                    .domain
                    .archive_space(&ctx, space_id)
                    .map_err(domain_error)?;
                ok(space_json(&space))
            }
            ("POST", ["api", "messaging", "spaces", id, "participants"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let user_id = parse_id(body["user_id"].as_str().unwrap_or(""))?;
                self.domain
                    .add_member_to_space(&ctx, space_id, user_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "added": true }))
            }
            ("POST", ["api", "messaging", "spaces", id, "read"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let position = self
                    .domain
                    .mark_space_read(&ctx, space_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "read_position": position }))
            }
            ("POST", ["api", "messaging", "spaces", id, "unread"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let at = body["message_id"].as_str().and_then(Id::parse);
                let position = self
                    .domain
                    .mark_space_unread(&ctx, space_id, at)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "read_position": position }))
            }
            ("POST", ["api", "messaging", "spaces", id, "preference"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let preference = match body["preference"].as_str().unwrap_or("") {
                    "mentions_only" => NotificationPreference::MentionsOnly,
                    "muted" => NotificationPreference::Muted,
                    "snoozed" => NotificationPreference::Snoozed,
                    _ => NotificationPreference::AllActivity,
                };
                let participant = self
                    .domain
                    .set_notification_preference(
                        &ctx,
                        space_id,
                        preference,
                        body["snooze_until"].as_i64(),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "preference": format!("{:?}", participant.preference),
                    "snooze_until": participant.snooze_until,
                }))
            }
            ("GET", ["api", "messaging", "spaces", id, "messages"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let cursor: Option<u64> = req.query_param("cursor").and_then(|c| c.parse().ok());
                let page = self
                    .domain
                    .list_history(&ctx, space_id, cursor)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "messages": page.messages.iter().map(message_json).collect::<Vec<_>>(),
                    "next_cursor": page.next_cursor,
                }))
            }
            ("POST", ["api", "messaging", "spaces", id, "messages"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let thread_root = body["thread_root"].as_str().and_then(Id::parse);
                let message = self
                    .domain
                    .send_message(
                        &ctx,
                        space_id,
                        SendMessage {
                            body: message_body(&body),
                            thread_root,
                            attachments: id_array(&body, "attachment_ids"),
                            composition_id: body["composition_id"].as_str().map(|s| s.to_string()),
                        },
                    )
                    .map_err(domain_error)?;
                let view = self
                    .domain
                    .get_message_view(&ctx, message.id)
                    .map_err(domain_error)?;
                ok(message_json(&view))
            }
            ("GET", ["api", "messaging", "messages", id, "thread"]) => {
                let ctx = self.ctx(req)?;
                let message_id = parse_id(id)?;
                let thread = self
                    .domain
                    .get_thread(&ctx, message_id)
                    .map_err(domain_error)?;
                let root_view = self
                    .domain
                    .get_message_view(&ctx, thread.root.id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "root": message_json(&root_view),
                    "replies": thread.replies.iter().map(|r| serde_json::json!({
                        "id": r.id.to_hex(),
                        "author_id": r.author_id.to_hex(),
                        "author_kind": format!("{:?}", r.author_kind),
                        "text": r.visible_text(),
                        "position": r.position,
                        "edited_at": r.edited_at,
                        "deleted": r.deleted,
                        "created_at": r.created_at,
                    })).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "messaging", "messages", id, "react"]) => {
                let ctx = self.ctx(req)?;
                let message_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let present = self
                    .domain
                    .toggle_reaction(&ctx, message_id, body["symbol"].as_str().unwrap_or(""))
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "present": present }))
            }
            ("POST", ["api", "messaging", "messages", id, "edit"]) => {
                let ctx = self.ctx(req)?;
                let message_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let message = self
                    .domain
                    .edit_message(&ctx, message_id, message_body(&body))
                    .map_err(domain_error)?;
                let view = self
                    .domain
                    .get_message_view(&ctx, message.id)
                    .map_err(domain_error)?;
                ok(message_json(&view))
            }
            ("POST", ["api", "messaging", "messages", id, "delete"]) => {
                let ctx = self.ctx(req)?;
                let message_id = parse_id(id)?;
                let message = self
                    .domain
                    .delete_message(&ctx, message_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "deleted": message.deleted }))
            }
            ("POST", ["api", "messaging", "messages", id, "task"]) => {
                let ctx = self.ctx(req)?;
                let message_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let task = self
                    .domain
                    .create_task_from_message(
                        &ctx,
                        message_id,
                        body["title"].as_str().unwrap_or("Task from message"),
                    )
                    .map_err(domain_error)?;
                ok(task_json(&task))
            }
            // ---- databases (S15, on the runtime-metadata schema model) ----
            ("GET", ["api", "databases"]) => {
                let ctx = self.ctx(req)?;
                let objects = self.domain.list_databases(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({
                    "databases": objects.iter().map(database_json).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "databases"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let mut specs = Vec::new();
                if let Some(fields) = body["fields"].as_array() {
                    for field in fields {
                        specs.push(field_spec_from_json(field)?);
                    }
                }
                let object = self
                    .domain
                    .create_database(&ctx, body["name"].as_str().unwrap_or("Database"), specs)
                    .map_err(domain_error)?;
                ok(database_json(&object))
            }
            ("GET", ["api", "databases", id]) => {
                let ctx = self.ctx(req)?;
                let object_id = parse_id(id)?;
                let object = self
                    .domain
                    .db_object(object_id)
                    .map_err(domain_error)?
                    .filter(|o| !o.deleted)
                    .ok_or_else(|| Response::error(404, "not_found", "database not found"))?;
                let fields = self.domain.db_fields(object_id).map_err(domain_error)?;
                let result = self
                    .domain
                    .evaluate_default_view(&ctx, object_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "database": database_json(&object),
                    "fields": fields.iter().map(field_json).collect::<Vec<_>>(),
                    "rows": result.rows.iter().map(row_view_json).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "databases", id, "fields"]) => {
                let ctx = self.ctx(req)?;
                let object_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let field = self
                    .domain
                    .create_field(&ctx, object_id, field_spec_from_json(&body)?)
                    .map_err(domain_error)?;
                ok(field_json(&field))
            }
            ("POST", ["api", "databases", id, "rows"]) => {
                let ctx = self.ctx(req)?;
                let object_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let mut values = Vec::new();
                if let Some(entries) = body["values"].as_array() {
                    for entry in entries {
                        let field_id = parse_id(entry["field_id"].as_str().unwrap_or(""))?;
                        if let Some(value) = cell_from_json(&entry["value"])? {
                            values.push((field_id, value));
                        }
                    }
                }
                let record = self
                    .domain
                    .create_row(&ctx, object_id, values)
                    .map_err(domain_error)?;
                let view = self
                    .domain
                    .read_row(&ctx, record.id)
                    .map_err(domain_error)?;
                ok(row_view_json(&view))
            }
            ("POST", ["api", "databases", "rows", id, "cells"]) => {
                let ctx = self.ctx(req)?;
                let record_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let field_id = parse_id(body["field_id"].as_str().unwrap_or(""))?;
                let value = cell_from_json(&body["value"])?;
                let record = self
                    .domain
                    .set_cell(&ctx, record_id, field_id, value)
                    .map_err(domain_error)?;
                let view = self
                    .domain
                    .read_row(&ctx, record.id)
                    .map_err(domain_error)?;
                ok(row_view_json(&view))
            }
            ("DELETE", ["api", "databases", "rows", id]) => {
                let ctx = self.ctx(req)?;
                let record_id = parse_id(id)?;
                self.domain
                    .delete_row(&ctx, record_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "deleted": true }))
            }
            ("POST", ["api", "databases", id, "views"]) => {
                let ctx = self.ctx(req)?;
                let object_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let kind = match body["kind"].as_str().unwrap_or("table") {
                    "board" => ViewKind::Board,
                    "timeline" => ViewKind::Timeline,
                    _ => ViewKind::Table,
                };
                let scope = match body["scope"].as_str().unwrap_or("team") {
                    "personal" => ViewScope::Personal,
                    _ => ViewScope::Team,
                };
                let group_field_id = match body["group_field_id"].as_str() {
                    Some(text) => Some(parse_id(text)?),
                    None => None,
                };
                let date_field_id = match body["date_field_id"].as_str() {
                    Some(text) => Some(parse_id(text)?),
                    None => None,
                };
                let view = self
                    .domain
                    .create_view(
                        &ctx,
                        object_id,
                        body["name"].as_str().unwrap_or("View"),
                        kind,
                        scope,
                        vec![],
                        None,
                        true,
                        group_field_id,
                        date_field_id,
                        false,
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "id": view.id.to_hex(),
                    "name": view.name,
                    "kind": format!("{:?}", view.kind),
                }))
            }
            ("GET", ["api", "databases", id, "views", vid]) => {
                let ctx = self.ctx(req)?;
                let _object_id = parse_id(id)?;
                let view_id = parse_id(vid)?;
                let result = self
                    .domain
                    .evaluate_view(&ctx, view_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "rows": result.rows.iter().map(row_view_json).collect::<Vec<_>>(),
                    "groups": result.groups.iter().map(|(g, ids)| serde_json::json!({
                        "group": g,
                        "row_ids": ids.iter().map(|i| i.to_hex()).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                    "unscheduled": result.unscheduled.iter().map(|i| i.to_hex()).collect::<Vec<_>>(),
                }))
            }
            ("POST", ["api", "database-queries"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let sources: Vec<QuerySource> = serde_json::from_value(body["sources"].clone())
                    .map_err(|_| Response::error(400, "validation", "invalid query sources"))?;
                let query = self
                    .domain
                    .create_saved_query(
                        &ctx,
                        body["name"].as_str().unwrap_or("Query"),
                        body["definition_text"].as_str().unwrap_or(""),
                        sources,
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "id": query.id.to_hex(), "name": query.name }))
            }
            ("GET", ["api", "database-queries", id, "run"]) => {
                let ctx = self.ctx(req)?;
                let query_id = parse_id(id)?;
                let result = self
                    .domain
                    .run_saved_query(&ctx, query_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "sources": result.rows_by_source.iter().map(|(source, rows)| serde_json::json!({
                        "source": source.to_hex(),
                        "rows": rows.iter().map(row_view_json).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                    "inaccessible_sources": result.inaccessible_sources.iter().map(|i| i.to_hex()).collect::<Vec<_>>(),
                    "unavailable_sources": result.unavailable_sources.iter().map(|i| i.to_hex()).collect::<Vec<_>>(),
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
    // ------------------------------------------------ M5 routes

    fn route_m5(&self, req: &Request, segments: &[&str]) -> Option<ApiResult> {
        match segments.get(1).copied() {
            Some("sync") | Some("presence") | Some("resolve") => {
                Some(self.route_m5_inner(req, segments))
            }
            // Only the restore path is M5's; the layout routes
            // proper belong to an earlier router and must fall
            // through.
            Some("layout") if segments.get(2).copied() == Some("restore") => {
                Some(self.route_m5_inner(req, segments))
            }
            _ => None,
        }
    }

    fn route_m5_inner(&self, req: &Request, segments: &[&str]) -> ApiResult {
        use intendant_core_sync::{LiveSubscription, SyncEngine};
        match (req.method.as_str(), segments) {
            // ---- deep-link resolution (WP31): the shell hands
            // the link to the domain; the answer is one of the
            // resolution shapes, with non-disclosure intact.
            ("GET", ["api", "resolve"]) => {
                let ctx = self.ctx(req)?;
                let link = req.query_param("link").unwrap_or_default().to_string();
                let resolution = self
                    .domain
                    .resolve_deep_link(&ctx, &link)
                    .map_err(domain_error)?;
                use intendant_core_domain::shell::DeepLinkResolution;
                let body = match resolution {
                    DeepLinkResolution::OpenItem {
                        item_id,
                        item_type,
                        title,
                    } => serde_json::json!({
                        "resolution": "open_item",
                        "item_id": item_id.to_hex(),
                        "item_type": item_type,
                        "title": title,
                    }),
                    DeepLinkResolution::OpenSurface { surface } => {
                        serde_json::json!({ "resolution": "open_surface", "surface": surface })
                    }
                    DeepLinkResolution::SwitchWorkspace { workspace_id } => {
                        serde_json::json!({
                            "resolution": "switch_workspace",
                            "workspace_id": workspace_id.to_hex(),
                        })
                    }
                    DeepLinkResolution::Indistinguishable => {
                        serde_json::json!({ "resolution": "indistinguishable" })
                    }
                    DeepLinkResolution::Malformed { notice } => {
                        serde_json::json!({ "resolution": "malformed", "notice": notice })
                    }
                };
                ok(body)
            }
            // ---- layout restore with the access re-check (WP31).
            ("GET", ["api", "layout", "restore"]) => {
                let ctx = self.ctx(req)?;
                let device = req.query_param("device").unwrap_or("desktop").to_string();
                let layout = self
                    .domain
                    .restore_layout(&ctx, &device)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "document": layout.document }))
            }
            // ---- realtime subscription (WP27): a long-poll over
            // the sync engine's live channel. The client passes
            // its checkpoint; the server answers with the next
            // events, waiting up to wait_ms for some to exist.
            ("GET", ["api", "sync", "poll"]) => {
                let ctx = self.ctx(req)?;
                let after: u64 = req
                    .query_param("after")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let wait_ms: u64 = req
                    .query_param("wait_ms")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0)
                    .min(25_000);
                let engine = SyncEngine::new(&self.domain);
                let mut sub = LiveSubscription::open(ctx.workspace_id, after);
                let started = std::time::Instant::now();
                loop {
                    let delivery = sub.poll(&engine).map_err(domain_error)?;
                    if !delivery.events.is_empty()
                        || started.elapsed().as_millis() as u64 >= wait_ms
                    {
                        return ok(serde_json::json!({
                            "events": delivery.events,
                            "next": delivery.next.after_seq,
                            "has_more": delivery.has_more,
                            "health": format!("{:?}", delivery.health).to_lowercase(),
                        }));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            }
            // ---- presence on the shared registry (WP27) ----
            ("POST", ["api", "presence", "heartbeat"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let item_id = body["item_id"]
                    .as_str()
                    .and_then(Id::parse)
                    .ok_or_else(|| Response::error(400, "validation", "malformed item id"))?;
                let roster = self
                    .domain
                    .presence_heartbeat(
                        &ctx,
                        item_id,
                        body["surface"].as_str().unwrap_or("shell"),
                        body["detail"].clone(),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "roster": roster }))
            }
            ("GET", ["api", "presence"]) => {
                let ctx = self.ctx(req)?;
                let item_id = req
                    .query_param("item_id")
                    .and_then(Id::parse)
                    .ok_or_else(|| Response::error(400, "validation", "malformed item id"))?;
                let roster = self
                    .domain
                    .presence_roster(&ctx, item_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "roster": roster }))
            }
            ("POST", ["api", "presence", "leave"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let item_id = body["item_id"]
                    .as_str()
                    .and_then(Id::parse)
                    .ok_or_else(|| Response::error(400, "validation", "malformed item id"))?;
                self.domain.presence_leave(&ctx, item_id);
                ok(serde_json::json!({}))
            }
            _ => Err(Response::error(404, "not_found", "no such route")),
        }
    }

    // ------------------------------------------------ M3 routes

    fn route_m3(&self, req: &Request, segments: &[&str]) -> Option<ApiResult> {
        match segments.get(1).copied() {
            Some(
                "provider-connections"
                | "streams"
                | "mail"
                | "calendar"
                | "booking"
                | "crm"
                | "imports"
                | "exports"
                | "plans"
                | "entitlements"
                | "admin",
            ) => Some(self.route_m3_inner(req, segments)),
            _ => None,
        }
    }

    fn route_m3_inner(&self, req: &Request, segments: &[&str]) -> ApiResult {
        use intendant_core_domain::syncprov::ProviderKind;
        let body = |req: &Request| -> Result<serde_json::Value, Response> {
            req.json()
                .map_err(|(s, m)| Response::error(s, "validation", &m))
        };
        let id_at = |index: usize| -> Result<Id, Response> {
            Id::parse(segments[index])
                .ok_or_else(|| Response::error(400, "validation", "malformed identifier"))
        };
        let strings = |value: &serde_json::Value| -> Vec<String> {
            value
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default()
        };
        let result: ApiResult = match (req.method.as_str(), segments) {
            // ---- provider connections (WP14) ----
            ("POST", ["api", "provider-connections"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let kind = match body["kind"].as_str() {
                    Some("calendar") => ProviderKind::Calendar,
                    _ => ProviderKind::Mail,
                };
                let owner = if body["workspace_owned"].as_bool().unwrap_or(false) {
                    None
                } else {
                    Some(ctx.user_id)
                };
                let connection = self
                    .domain
                    .connect_provider(
                        &ctx,
                        owner,
                        kind,
                        body["provider"].as_str().unwrap_or("simulated"),
                        body["account"].as_str().unwrap_or(""),
                        strings(&body["scope"]),
                        body["credential_ref"].as_str().map(|s| s.to_string()),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "connection": connection }))
            }
            ("GET", ["api", "provider-connections"]) => {
                let ctx = self.ctx(req)?;
                let connections = self
                    .domain
                    .list_provider_connections(&ctx)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "connections": connections }))
            }
            ("POST", ["api", "provider-connections", _id, "disconnect"]) => {
                let ctx = self.ctx(req)?;
                let connection = self
                    .domain
                    .disconnect_provider(&ctx, id_at(2)?, Some(&*self.provider))
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "connection": connection }))
            }
            ("POST", ["api", "provider-connections", _id, "reconnect"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let connection = self
                    .domain
                    .reconnect_provider(
                        &ctx,
                        id_at(2)?,
                        body["account"].as_str().unwrap_or(""),
                        body["credential_ref"].as_str().map(|s| s.to_string()),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "connection": connection }))
            }
            ("POST", ["api", "provider-connections", _id, "widen"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let connection = self
                    .domain
                    .widen_connection_scope(&ctx, id_at(2)?, strings(&body["objects"]))
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "connection": connection }))
            }
            ("GET", ["api", "provider-connections", _id, "streams"]) => {
                let _ctx = self.ctx(req)?;
                let streams = self
                    .domain
                    .connection_streams(id_at(2)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "streams": streams }))
            }
            ("POST", ["api", "streams", _id, "backfill"]) => {
                let ctx = self.ctx(req)?;
                let stream = self
                    .domain
                    .run_backfill(&ctx, id_at(2)?, &*self.provider)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "stream": stream }))
            }
            ("POST", ["api", "streams", _id, "sync"]) => {
                let ctx = self.ctx(req)?;
                let stream = self
                    .domain
                    .sync_stream_once(&ctx, id_at(2)?, &*self.provider)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "stream": stream }))
            }
            // ---- mail (WP15) ----

            // ---- plans, entitlements, export (WP19) ----
            ("GET", ["api", "plans"]) => {
                let _ctx = self.ctx(req)?;
                ok(serde_json::json!({
                    "plans": intendant_core_domain::distribution::plan_catalogue()
                }))
            }
            ("GET", ["api", "entitlements"]) => {
                let ctx = self.ctx(req)?;
                let status = self.domain.entitlement_status(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({ "status": status }))
            }
            ("POST", ["api", "plans", "assign"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let assignment = self
                    .domain
                    .assign_plan(
                        &ctx,
                        body["plan_id"].as_str().unwrap_or(""),
                        body["seats"].as_u64().unwrap_or(1),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "assignment": assignment }))
            }
            ("GET", ["api", "admin", "usage"]) => {
                let ctx = self.ctx(req)?;
                let usage = self.domain.workspace_usage(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({ "usage": usage }))
            }
            ("GET", ["api", "exports"]) => {
                let ctx = self.ctx(req)?;
                let exports = self.domain.list_exports(&ctx).map_err(domain_error)?;
                let exports: Vec<serde_json::Value> = exports
                    .iter()
                    .map(|e| {
                        serde_json::json!({
                            "item_id": e.item_id.to_hex(),
                            "state": e.state,
                            "as_of": e.as_of,
                            "manifest": e.manifest,
                            "failure_reason": e.failure_reason,
                            "created_at": e.created_at,
                        })
                    })
                    .collect();
                ok(serde_json::json!({ "exports": exports }))
            }
            ("POST", ["api", "exports"]) => {
                let ctx = self.ctx(req)?;
                let export = self.domain.create_export(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({
                    "export": {
                        "item_id": export.item_id.to_hex(),
                        "state": export.state,
                        "as_of": export.as_of,
                        "manifest": export.manifest,
                        "failure_reason": export.failure_reason,
                    }
                }))
            }
            ("GET", ["api", "exports", _id, "download"]) => {
                let ctx = self.ctx(req)?;
                let export = self
                    .domain
                    .export_record(id_at(2)?)
                    .map_err(domain_error)?
                    .filter(|e| e.workspace_id == ctx.workspace_id)
                    .ok_or_else(|| Response::error(404, "not_found", "export not found"))?;
                let artefact = export.artefact.clone().ok_or_else(|| {
                    Response::error(422, "unprocessable", "export has no artefact")
                })?;
                ok(serde_json::json!({ "artefact": artefact }))
            }
            ("POST", ["api", "exports", _id, "verify"]) => {
                let ctx = self.ctx(req)?;
                let verified = self
                    .domain
                    .verify_export(&ctx, id_at(2)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "verified": verified }))
            }
            ("POST", ["api", "exports", _id, "delete"]) => {
                let ctx = self.ctx(req)?;
                self.domain
                    .delete_export(&ctx, id_at(2)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "deleted": true }))
            }
            // ---- imports (WP18) ----
            ("POST", ["api", "imports", "plans"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let target = match body["target"]["kind"].as_str() {
                    Some("tasks") => intendant_core_domain::imports::ImportTarget::Tasks,
                    Some("documents") => intendant_core_domain::imports::ImportTarget::Documents,
                    _ => {
                        let object_id = body["target"]["id"]
                            .as_str()
                            .and_then(Id::parse)
                            .ok_or_else(|| {
                                Response::error(400, "validation", "target.id is required")
                            })?;
                        intendant_core_domain::imports::ImportTarget::Object(object_id)
                    }
                };
                let mapping: Vec<intendant_core_domain::imports::FieldMapping> = body["mapping"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .map(|m| intendant_core_domain::imports::FieldMapping {
                                source_field: m["source_field"].as_str().unwrap_or("").to_string(),
                                target: m["target"].as_str().unwrap_or("").to_string(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let defaults: Vec<(String, String)> = body["defaults"]
                    .as_object()
                    .map(|obj| {
                        obj.iter()
                            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let ignored_fields: Vec<String> = body["ignored_fields"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let objects: Vec<intendant_core_domain::imports::ImportObject> = body["objects"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .map(|o| intendant_core_domain::imports::ImportObject {
                                source_id: o["source_id"].as_str().unwrap_or("").to_string(),
                                fields: o["fields"]
                                    .as_object()
                                    .map(|obj| {
                                        obj.iter()
                                            .map(|(k, v)| {
                                                (k.clone(), v.as_str().unwrap_or("").to_string())
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let policy = match body["duplicate_policy"].as_str() {
                    Some("update") => intendant_core_domain::imports::DuplicatePolicy::Update,
                    _ => intendant_core_domain::imports::DuplicatePolicy::Skip,
                };
                let plan = self
                    .domain
                    .stage_import(
                        &ctx,
                        body["source_kind"].as_str().unwrap_or("custom"),
                        target,
                        mapping,
                        defaults,
                        ignored_fields,
                        body["timezone_offset_minutes"].as_i64().unwrap_or(0),
                        body["currency"].as_str().unwrap_or("USD"),
                        policy,
                        body["notify_assignees"].as_bool().unwrap_or(false),
                        objects,
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "plan": plan }))
            }
            ("GET", ["api", "imports", "plans", _id, "preview"]) => {
                let ctx = self.ctx(req)?;
                let preview = self
                    .domain
                    .preview_import(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "preview": preview }))
            }
            ("POST", ["api", "imports", "plans", _id, "execute"]) => {
                let ctx = self.ctx(req)?;
                let batch = self
                    .domain
                    .execute_import(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "batch": batch }))
            }
            ("POST", ["api", "imports", "batches", _id, "undo"]) => {
                let ctx = self.ctx(req)?;
                let batch = self
                    .domain
                    .undo_import(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "batch": batch }))
            }
            ("GET", ["api", "imports", "batches", _id, "failure-report"]) => {
                let ctx = self.ctx(req)?;
                let report = self
                    .domain
                    .import_failure_report(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "report": report }))
            }
            // ---- CRM (WP17) ----
            ("POST", ["api", "crm", "setup"]) => {
                let ctx = self.ctx(req)?;
                let setup = self.domain.ensure_crm(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({
                    "companies_object_id": setup.companies_object_id.to_hex(),
                    "contacts_object_id": setup.contacts_object_id.to_hex(),
                    "opportunities_object_id": setup.opportunities_object_id.to_hex(),
                    "auto_create_enabled": setup.auto_create_enabled,
                }))
            }
            ("POST", ["api", "crm", "auto-create"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let setup = self
                    .domain
                    .set_crm_auto_create(&ctx, body["enabled"].as_bool().unwrap_or(false))
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "auto_create_enabled": setup.auto_create_enabled }))
            }
            ("GET", ["api", "crm", "companies"]) => {
                let ctx = self.ctx(req)?;
                let companies = self.domain.list_companies(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({ "companies": companies }))
            }
            ("POST", ["api", "crm", "companies"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let company = self
                    .domain
                    .create_company(
                        &ctx,
                        body["name"].as_str().unwrap_or(""),
                        body["domain"].as_str().unwrap_or(""),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "company": company }))
            }
            ("POST", ["api", "crm", "companies", _id, "stage"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let company = self
                    .domain
                    .set_company_stage(&ctx, id_at(3)?, body["stage"].as_str())
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "company": company }))
            }
            ("GET", ["api", "crm", "companies", _id]) => {
                let ctx = self.ctx(req)?;
                let view = self
                    .domain
                    .company_view(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "record": view.record,
                    "stage_label": view.stage_label,
                    "last_interaction": view.last_interaction,
                }))
            }
            ("GET", ["api", "crm", "contacts"]) => {
                let ctx = self.ctx(req)?;
                let contacts = self.domain.list_contacts(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({ "contacts": contacts }))
            }
            ("POST", ["api", "crm", "contacts"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let emails: Vec<String> = body["emails"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let contact = self
                    .domain
                    .create_contact(
                        &ctx,
                        body["name"].as_str().unwrap_or(""),
                        emails,
                        body["company_id"].as_str().and_then(Id::parse),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "contact": contact }))
            }
            ("GET", ["api", "crm", "records", _id, "timeline"]) => {
                let ctx = self.ctx(req)?;
                let timeline = self
                    .domain
                    .crm_timeline(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "timeline": timeline }))
            }
            ("POST", ["api", "crm", "associations"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let record_id = body["record_id"]
                    .as_str()
                    .and_then(Id::parse)
                    .ok_or_else(|| Response::error(400, "validation", "record_id is required"))?;
                let target_id = body["target_item_id"]
                    .as_str()
                    .and_then(Id::parse)
                    .ok_or_else(|| {
                        Response::error(400, "validation", "target_item_id is required")
                    })?;
                let row = self
                    .domain
                    .crm_associate(
                        &ctx,
                        record_id,
                        target_id,
                        body["target_kind"].as_str().unwrap_or("Item"),
                        body["source"].as_str().unwrap_or("manual"),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "association": row }))
            }
            ("POST", ["api", "crm", "associations", _id, "dissociate"]) => {
                let ctx = self.ctx(req)?;
                let row = self
                    .domain
                    .crm_dissociate(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "association": row }))
            }
            ("POST", ["api", "crm", "pipelines"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let stages: Vec<String> = body["stages"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let pipeline = self
                    .domain
                    .create_pipeline(&ctx, body["name"].as_str().unwrap_or("Pipeline"), stages)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "pipeline": pipeline }))
            }
            ("GET", ["api", "crm", "pipelines", _id, "board"]) => {
                let ctx = self.ctx(req)?;
                let board = self
                    .domain
                    .pipeline_board(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                let board: Vec<serde_json::Value> = board
                    .into_iter()
                    .map(|(stage, records)| {
                        serde_json::json!({ "stage": stage, "records": records })
                    })
                    .collect();
                ok(serde_json::json!({ "board": board }))
            }
            ("POST", ["api", "crm", "opportunities"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let pipeline_id = body["pipeline_id"]
                    .as_str()
                    .and_then(Id::parse)
                    .ok_or_else(|| Response::error(400, "validation", "pipeline_id is required"))?;
                let opportunity = self
                    .domain
                    .create_opportunity(
                        &ctx,
                        body["name"].as_str().unwrap_or("Opportunity"),
                        pipeline_id,
                        body["stage_id"].as_str().unwrap_or(""),
                        body["value_micros"].as_i64().unwrap_or(0),
                        body["currency"].as_str().unwrap_or("USD"),
                        body["company_id"].as_str().and_then(Id::parse),
                        body["contact_id"].as_str().and_then(Id::parse),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "opportunity": opportunity }))
            }
            ("POST", ["api", "crm", "opportunities", _id, "move"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let opportunity = self
                    .domain
                    .move_opportunity(&ctx, id_at(3)?, body["stage_id"].as_str().unwrap_or(""))
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "opportunity": opportunity }))
            }
            ("GET", ["api", "crm", "enrichment-queue"]) => {
                let ctx = self.ctx(req)?;
                let queue = self
                    .domain
                    .enrichment_review_queue(&ctx)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "offers": queue }))
            }
            ("POST", ["api", "crm", "enrichment", _id, "apply"]) => {
                let ctx = self.ctx(req)?;
                let offer = self
                    .domain
                    .apply_enrichment_offer(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "offer": offer }))
            }
            // ---- calendar + booking (WP16) ----
            ("GET", ["api", "calendar", "events"]) => {
                let ctx = self.ctx(req)?;
                let from: i64 = req
                    .query_param("from")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let to: i64 = req
                    .query_param("to")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(i64::MAX / 2);
                let events = self
                    .domain
                    .member_events(ctx.workspace_id, ctx.user_id, from, to)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "events": events }))
            }
            ("POST", ["api", "calendar", "events"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let attendees: Vec<String> = body["attendees"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let event = self
                    .domain
                    .create_event(
                        &ctx,
                        body["title"].as_str().unwrap_or("Event"),
                        body["start_ms"].as_i64().unwrap_or(0),
                        body["end_ms"].as_i64().unwrap_or(0),
                        body["all_day"].as_bool().unwrap_or(false),
                        body["busy"].as_bool().unwrap_or(true),
                        attendees,
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "event": event }))
            }
            ("POST", ["api", "calendar", "events", _id, "respond"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let response = match body["response"].as_str() {
                    Some("accepted") => intendant_core_domain::calendar::AttendeeResponse::Accepted,
                    Some("declined") => intendant_core_domain::calendar::AttendeeResponse::Declined,
                    Some("tentative") => {
                        intendant_core_domain::calendar::AttendeeResponse::Tentative
                    }
                    _ => intendant_core_domain::calendar::AttendeeResponse::Pending,
                };
                let event = self
                    .domain
                    .respond_to_event(&ctx, id_at(3)?, response)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "event": event }))
            }
            ("POST", ["api", "calendar", "events", _id, "cancel"]) => {
                let ctx = self.ctx(req)?;
                let event = self
                    .domain
                    .cancel_event(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "event": event }))
            }
            ("GET", ["api", "calendar", "free-busy"]) => {
                let ctx = self.ctx(req)?;
                let member = req
                    .query_param("member")
                    .and_then(Id::parse)
                    .unwrap_or(ctx.user_id);
                let from: i64 = req
                    .query_param("from")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let to: i64 = req
                    .query_param("to")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(i64::MAX / 2);
                let intervals = self
                    .domain
                    .free_busy(&ctx, member, from, to)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "intervals": intervals }))
            }
            ("POST", ["api", "booking", "links"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let connection_id = body["connection_id"]
                    .as_str()
                    .and_then(Id::parse)
                    .ok_or_else(|| {
                        Response::error(400, "validation", "connection_id is required")
                    })?;
                let kind = match body["kind"].as_str() {
                    Some("team") => intendant_core_domain::calendar::BookingLinkKind::Team,
                    _ => intendant_core_domain::calendar::BookingLinkKind::Personal,
                };
                let weekdays: Vec<u8> = body["weekdays"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_u64().map(|n| n as u8))
                            .collect()
                    })
                    .unwrap_or_else(|| vec![1, 2, 3, 4, 5]);
                let link = self
                    .domain
                    .create_booking_link(
                        &ctx,
                        connection_id,
                        kind,
                        body["assigned_member_id"].as_str().and_then(Id::parse),
                        body["title"].as_str().unwrap_or("Booking"),
                        body["duration_minutes"].as_i64().unwrap_or(30),
                        body["window_start_minute"].as_i64().unwrap_or(540),
                        body["window_end_minute"].as_i64().unwrap_or(1020),
                        weekdays,
                        Vec::new(),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "link": link }))
            }
            ("GET", ["api", "booking", "links", _id, "slots"]) => {
                let _ctx = self.ctx(req)?;
                let day: i64 = req
                    .query_param("day")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let slots = self
                    .domain
                    .public_booking_slots(id_at(3)?, day)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "slots": slots }))
            }
            ("POST", ["api", "booking", "links", _id, "book"]) => {
                let _ctx = self.ctx(req)?;
                let body = body(req)?;
                let answers: Vec<(String, String)> = body["answers"]
                    .as_object()
                    .map(|obj| {
                        obj.iter()
                            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let outcome = self
                    .domain
                    .book_slot(
                        id_at(3)?,
                        body["start_ms"].as_i64().unwrap_or(0),
                        body["guest_name"].as_str().unwrap_or(""),
                        body["guest_email"].as_str().unwrap_or(""),
                        answers,
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "booking": outcome }))
            }
            ("POST", ["api", "booking", "links", _id, "pause"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let link = self
                    .domain
                    .set_booking_link_paused(
                        &ctx,
                        id_at(3)?,
                        body["paused"].as_bool().unwrap_or(true),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "link": link }))
            }
            ("GET", ["api", "mail", "threads"]) => {
                let ctx = self.ctx(req)?;
                let connection = req.query_param("connection").and_then(Id::parse);
                let threads = self
                    .domain
                    .list_mail_threads(&ctx, connection)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "threads": threads }))
            }
            ("GET", ["api", "mail", "threads", _id]) => {
                let ctx = self.ctx(req)?;
                let (thread, messages) = self
                    .domain
                    .read_mail_thread(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "thread": thread, "messages": messages }))
            }
            ("POST", ["api", "mail", "threads", _id, "share"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let space = body["space_id"]
                    .as_str()
                    .and_then(Id::parse)
                    .ok_or_else(|| Response::error(400, "validation", "space_id is required"))?;
                self.domain
                    .share_thread_to_space(&ctx, id_at(3)?, space)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "shared": true }))
            }
            ("POST", ["api", "mail", "threads", _id, "task"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let task = self
                    .domain
                    .create_task_from_thread(
                        &ctx,
                        id_at(3)?,
                        body["title"].as_str().unwrap_or("Follow up"),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "task_id": task.id.to_hex() }))
            }
            ("POST", ["api", "mail", "threads", _id, "shared-done"]) => {
                let ctx = self.ctx(req)?;
                let state = self
                    .domain
                    .shared_mark_done(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "state": state }))
            }
            ("POST", ["api", "mail", "threads", _id, "shared-open"]) => {
                let ctx = self.ctx(req)?;
                let (_thread, messages, state) = self
                    .domain
                    .shared_open_thread(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "messages": messages, "state": state }))
            }
            ("GET", ["api", "mail", "drafts"]) => {
                let ctx = self.ctx(req)?;
                let drafts = self.domain.list_drafts(&ctx).map_err(domain_error)?;
                ok(serde_json::json!({ "drafts": drafts }))
            }
            ("POST", ["api", "mail", "drafts"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let connection_id = body["connection_id"]
                    .as_str()
                    .and_then(Id::parse)
                    .ok_or_else(|| {
                        Response::error(400, "validation", "connection_id is required")
                    })?;
                let thread = body["thread_id"].as_str().and_then(Id::parse);
                let draft = if body["agent"].as_bool().unwrap_or(false) {
                    self.domain.create_agent_draft(
                        &ctx,
                        connection_id,
                        thread,
                        strings(&body["to"]),
                        body["subject"].as_str().unwrap_or(""),
                        body["body"].as_str().unwrap_or(""),
                    )
                } else {
                    self.domain.create_draft(
                        &ctx,
                        connection_id,
                        thread,
                        strings(&body["to"]),
                        strings(&body["cc"]),
                        strings(&body["bcc"]),
                        body["subject"].as_str().unwrap_or(""),
                        body["body"].as_str().unwrap_or(""),
                    )
                }
                .map_err(domain_error)?;
                ok(serde_json::json!({ "draft": draft }))
            }
            ("POST", ["api", "mail", "drafts", _id, "approve"]) => {
                let ctx = self.ctx(req)?;
                let draft = self
                    .domain
                    .approve_draft(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "draft": draft }))
            }
            ("POST", ["api", "mail", "drafts", _id, "send"]) => {
                let ctx = self.ctx(req)?;
                let message = self
                    .domain
                    .send_draft(&ctx, id_at(3)?, &*self.provider)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "message": message }))
            }
            ("POST", ["api", "mail", "drafts", _id, "attachments"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let draft = self
                    .domain
                    .reserve_draft_attachment(
                        &ctx,
                        id_at(3)?,
                        body["name"].as_str().unwrap_or("attachment"),
                        body["declared_size"].as_u64().unwrap_or(0),
                        body["fingerprint"].as_str().unwrap_or(""),
                    )
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "draft": draft }))
            }
            ("POST", ["api", "mail", "shared-inboxes"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let connection_id = body["connection_id"]
                    .as_str()
                    .and_then(Id::parse)
                    .ok_or_else(|| {
                        Response::error(400, "validation", "connection_id is required")
                    })?;
                let handlers: Vec<Id> = body["handlers"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().and_then(Id::parse))
                            .collect()
                    })
                    .unwrap_or_default();
                let inbox = self
                    .domain
                    .register_shared_inbox(&ctx, connection_id, handlers)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "inbox": inbox }))
            }
            ("GET", ["api", "mail", "classification-sensitivity"]) => {
                let ctx = self.ctx(req)?;
                let sensitivity = self
                    .domain
                    .mail_classification_sensitivity(&ctx)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "sensitivity": sensitivity }))
            }
            ("PUT", ["api", "mail", "classification-sensitivity"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let sensitivity = match body["sensitivity"].as_str() {
                    Some("off") => intendant_core_domain::inbox::ClassificationSensitivity::Off,
                    Some("aggressive") => {
                        intendant_core_domain::inbox::ClassificationSensitivity::Aggressive
                    }
                    _ => intendant_core_domain::inbox::ClassificationSensitivity::Conservative,
                };
                let sensitivity = self
                    .domain
                    .set_mail_classification_sensitivity(&ctx, sensitivity)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "sensitivity": sensitivity }))
            }
            _ => Err(Response::error(404, "not_found", "no such route")),
        };
        result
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
