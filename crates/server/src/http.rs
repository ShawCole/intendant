//! The HTTP transport: a small JSON API over the domain, plus
//! static serving of the shared UI build.
//!
//! The transport holds no domain truth. Every API call derives
//! an actor context from the presented access token and the
//! workspace header, then calls the same domain operations the
//! protocol exposes. Errors cross the wire in the protocol's
//! shape ({class, message}) with the matching HTTP status.

use intendant_core_domain::agents::GateClass;
use intendant_core_domain::databases::{
    CellValue, FieldSpec, FieldType, QuerySource, SelectOption, ViewKind, ViewScope,
};
use intendant_core_domain::documents::Placement;
use intendant_core_domain::inbox::InboxView;
use intendant_core_domain::messaging::{ChannelVisibility, NotificationPreference, SendMessage};
use intendant_core_domain::protocol::Scope;
use intendant_core_domain::richtext::{Inline, RichText};
use intendant_core_domain::routines::Trigger;
use intendant_core_domain::tasks::{
    AssigneeKind, CreateTask, GroupBy, Priority, TaskSort, TaskStatus, TaskViewKind,
};
use intendant_core_domain::{
    ActorContext, Classification, CollectionView, Domain, DomainError, Id, SearchQuery,
};
use intendant_core_protocol::views::*;
use intendant_core_protocol::ProtocolError;

/// How sign-in codes leave the server (deployment
/// configuration, read from the environment by the binary).
/// `Dev` returns the code in the API response — the
/// development arrangement, safe only on a private network.
/// `Log` writes the code to the server log. `Webhook` posts
/// it as JSON to a configured URL (a deployment's mail
/// bridge); in both delivered modes the response never
/// carries the code.
#[derive(Debug, Clone)]
pub enum SignInDelivery {
    Dev,
    Log,
    Webhook(String),
}

/// Minimal plain-HTTP POST of a JSON body, for the sign-in
/// webhook delivery mode. http:// only: the standard library
/// has no TLS, so the webhook is expected on a trusted local
/// bridge that performs the actual mail delivery.
fn deliver_code_webhook(url: &str, email: &str, code: &str) -> Result<(), String> {
    use std::io::{Read, Write};
    let rest = url
        .strip_prefix("http://")
        .ok_or("webhook URL must be http://")?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let body = serde_json::json!({ "email": email, "code": code }).to_string();
    let mut stream = std::net::TcpStream::connect(hostport).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .ok();
    stream
        .set_write_timeout(Some(std::time::Duration::from_secs(10)))
        .ok();
    let request = format!(
        "POST {path} HTTP/1.1\r\nhost: {hostport}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .map_err(|e| e.to_string())?;
    let status: u32 = response
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("webhook response unreadable")?;
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(format!("webhook answered {status}"))
    }
}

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
    /// The deployment's provider adapter behind the WP14 port:
    /// a dispatcher routing "imap" connections to the real
    /// IMAP/SMTP adapter and the rest to the faithful simulated
    /// provider (Phase E, item 32).
    /// (ledger entry 138).
    pub provider: std::sync::Arc<dyn intendant_core_domain::syncprov::ProviderPort + Send + Sync>,
    /// The deployment's plan-derivation runner behind the
    /// RunnerPort (Phase E, item 35): the built-in simulated
    /// runner by default, the fleet-seat runner when the
    /// deployment configures one.
    pub runner: std::sync::Arc<dyn intendant_core_domain::agents::RunnerPort + Send + Sync>,
    /// The deployment's sign-in code delivery mode.
    pub signin_delivery: SignInDelivery,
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
    fn json_t<T: serde::Serialize>(status: u16, value: &T) -> Response {
        Response {
            status,
            content_type: "application/json".to_string(),
            body: serde_json::to_vec(value).unwrap_or_default(),
        }
    }
    fn error(status: u16, class: &str, message: &str) -> Response {
        Response::json_t(
            status,
            &ErrorResponse {
                error: ProtocolError::new(class, message),
            },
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

fn ok<T: serde::Serialize>(value: T) -> ApiResult {
    Ok(Response::json_t(200, &value))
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

    /// Deliver a sign-in code per the deployment's mode.
    /// Returns the code only when the mode returns it to the
    /// caller (the development mode).
    fn deliver_sign_in_code(&self, email: &str, code: String) -> Result<Option<String>, Response> {
        match &self.signin_delivery {
            SignInDelivery::Dev => Ok(Some(code)),
            SignInDelivery::Log => {
                eprintln!("intendant-server: sign-in code for {email}: {code}");
                Ok(None)
            }
            SignInDelivery::Webhook(url) => {
                deliver_code_webhook(url, email, &code)
                    .map_err(|e| Response::error(502, "delivery_failed", &e))?;
                Ok(None)
            }
        }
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
            // ---- deployment health: a store probe, no auth ----
            ("GET", ["api", "health"]) => {
                if self.domain.health_check() {
                    ok(HealthView {
                        status: "ok".to_string(),
                    })
                } else {
                    Err(Response::error(
                        503,
                        "service_unavailable",
                        "store unavailable",
                    ))
                }
            }
            // ---- auth (sign-in codes leave by the deployment's
            // delivery mode; only the development mode returns
            // the code to the caller) ----
            ("POST", ["api", "auth", "code"]) => {
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let email = body["email"].as_str().unwrap_or("");
                let code = self
                    .domain
                    .request_sign_in_code(email)
                    .map_err(domain_error)?;
                let delivered = self.deliver_sign_in_code(email, code)?;
                ok(CodeResponse { code: delivered })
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
                ok(RedeemResponse {
                    user,
                    access_token: tokens.access_token,
                    refresh_token: tokens.refresh_token,
                    access_expires_at: tokens.access_expires_at,
                })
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
                ok(WorkspaceCreatedView {
                    id: ws.id.to_hex(),
                    name: ws.name,
                })
            }
            ("GET", ["api", "workspaces"]) => {
                let token = req
                    .header("authorization")
                    .and_then(|h| h.strip_prefix("Bearer "))
                    .ok_or_else(|| Response::error(401, "unauthorised", "missing access token"))?;
                let workspaces = self
                    .domain
                    .list_my_workspaces(token)
                    .map_err(domain_error)?
                    .into_iter()
                    .map(|ws| WorkspaceCreatedView {
                        id: ws.id.to_hex(),
                        name: ws.name,
                    })
                    .collect();
                ok(WorkspaceListView { workspaces })
            }
            ("GET", ["api", "session"]) => {
                let ctx = self.ctx(req)?;
                ok(SessionView {
                    user_id: ctx.user_id.to_hex(),
                    workspace_id: ctx.workspace_id.to_hex(),
                    membership_id: ctx.membership_id.to_hex(),
                    role: format!("{:?}", ctx.role),
                })
            }
            ("GET", ["api", "members"]) => {
                let ctx = self.ctx(req)?;
                let members = self
                    .domain
                    .workspace_members(&ctx)
                    .map_err(domain_error)?
                    .into_iter()
                    .map(|(m, email, display_name)| MemberView {
                        id: m.id.to_hex(),
                        user_id: m.user_id.to_hex(),
                        email,
                        display_name,
                        role: format!("{:?}", m.role),
                        state: format!("{:?}", m.state),
                    })
                    .collect();
                let invitations = self
                    .domain
                    .workspace_invitations(&ctx)
                    .map_err(domain_error)?
                    .into_iter()
                    .map(|inv| InvitationView {
                        id: inv.id.to_hex(),
                        email: inv.email,
                        role: format!("{:?}", inv.role),
                        state: format!("{:?}", inv.state),
                    })
                    .collect();
                ok(MembersResponse {
                    members,
                    invitations,
                })
            }
            ("POST", ["api", "members", "invite"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let role = match body["role"].as_str() {
                    Some("Owner") => intendant_core_domain::Role::Owner,
                    Some("Admin") => intendant_core_domain::Role::Admin,
                    _ => intendant_core_domain::Role::Member,
                };
                let invitation = self
                    .domain
                    .invite_member(&ctx, body["email"].as_str().unwrap_or(""), role)
                    .map_err(domain_error)?;
                ok(serde_json::json!({
                    "invitation_id": invitation.id.to_hex(),
                }))
            }
            ("POST", ["api", "members", id, "remove"]) => {
                let ctx = self.ctx(req)?;
                let membership_id = Id::parse(id)
                    .ok_or_else(|| Response::error(400, "validation", "bad membership id"))?;
                self.domain
                    .remove_member(&ctx, membership_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "removed": true }))
            }
            // ---- invitations: mine + accept (token-only) ----
            ("GET", ["api", "invitations", "mine"]) => {
                let token = req
                    .header("authorization")
                    .and_then(|h| h.strip_prefix("Bearer "))
                    .ok_or_else(|| Response::error(401, "unauthorised", "missing access token"))?;
                let invitations: Vec<MyInvitationView> = self
                    .domain
                    .my_invitations(token)
                    .map_err(domain_error)?
                    .into_iter()
                    .map(|i| {
                        let workspace_name = self
                            .domain
                            .workspace_by_id(i.workspace_id)
                            .ok()
                            .flatten()
                            .map(|w| w.name)
                            .unwrap_or_default();
                        MyInvitationView {
                            id: i.id.to_hex(),
                            workspace_id: i.workspace_id.to_hex(),
                            workspace_name,
                            role: format!("{:?}", i.role),
                            state: format!("{:?}", i.state),
                            expires_at: i.expires_at,
                        }
                    })
                    .collect();
                ok(serde_json::json!({ "invitations": invitations }))
            }
            ("POST", ["api", "invitations", id, "accept"]) => {
                let token = req
                    .header("authorization")
                    .and_then(|h| h.strip_prefix("Bearer "))
                    .ok_or_else(|| Response::error(401, "unauthorised", "missing access token"))?;
                let invitation_id = Id::parse(id)
                    .ok_or_else(|| Response::error(400, "validation", "malformed invitation id"))?;
                let outcome = self
                    .domain
                    .accept_invitation(token, invitation_id)
                    .map_err(domain_error)?;
                let membership_id = match outcome {
                    intendant_core_domain::AcceptOutcome::Accepted(m) => m,
                    intendant_core_domain::AcceptOutcome::AlreadyAccepted(m) => m,
                };
                ok(serde_json::json!({
                    "membership_id": membership_id.to_hex()
                }))
            }
            // ---- sharing: grants + public links ----
            ("GET", ["api", "items", id, "shares"]) => {
                let ctx = self.ctx(req)?;
                let item_id = Id::parse(id)
                    .ok_or_else(|| Response::error(400, "validation", "malformed item id"))?;
                let grants = self
                    .domain
                    .item_grants(&ctx, item_id)
                    .map_err(domain_error)?
                    .into_iter()
                    .map(|g| {
                        let grantee_user_id = match g.grantee {
                            intendant_core_domain::Grantee::User(u) => u.to_hex(),
                            _ => String::new(),
                        };
                        GrantView {
                            id: g.id.to_hex(),
                            item_id: g.item_id.to_hex(),
                            grantee_user_id,
                            level: format!("{:?}", g.level),
                            state: format!("{:?}", g.state),
                            created_at: g.created_at,
                        }
                    })
                    .collect();
                let links = self
                    .domain
                    .item_public_links(&ctx, item_id)
                    .map_err(domain_error)?
                    .into_iter()
                    .map(|l| PublicLinkView {
                        id: l.id.to_hex(),
                        item_id: l.item_id.to_hex(),
                        state: format!("{:?}", l.state),
                        created_at: l.created_at,
                    })
                    .collect();
                ok(ItemSharesResponse { grants, links })
            }
            ("POST", ["api", "items", id, "grants"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let item_id = Id::parse(id)
                    .ok_or_else(|| Response::error(400, "validation", "malformed item id"))?;
                let user_id = Id::parse(body["user_id"].as_str().unwrap_or(""))
                    .ok_or_else(|| Response::error(400, "validation", "malformed user id"))?;
                let level = match body["level"].as_str().unwrap_or("") {
                    "Viewer" => intendant_core_domain::AccessLevel::Viewer,
                    "Commenter" => intendant_core_domain::AccessLevel::Commenter,
                    "Editor" => intendant_core_domain::AccessLevel::Editor,
                    "Owner" => intendant_core_domain::AccessLevel::Owner,
                    _ => return Err(Response::error(400, "validation", "unknown access level")),
                };
                let grant = self
                    .domain
                    .grant_access(&ctx, item_id, user_id, level)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "grant_id": grant.id.to_hex() }))
            }
            ("POST", ["api", "grants", id, "revoke"]) => {
                let ctx = self.ctx(req)?;
                let grant_id = Id::parse(id)
                    .ok_or_else(|| Response::error(400, "validation", "malformed grant id"))?;
                self.domain
                    .revoke_grant(&ctx, grant_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "revoked": true }))
            }
            ("POST", ["api", "items", id, "public-links"]) => {
                let ctx = self.ctx(req)?;
                let item_id = Id::parse(id)
                    .ok_or_else(|| Response::error(400, "validation", "malformed item id"))?;
                let (link, token) = self
                    .domain
                    .create_public_link(&ctx, item_id)
                    .map_err(domain_error)?;
                ok(PublicLinkCreatedResponse {
                    link: PublicLinkView {
                        id: link.id.to_hex(),
                        item_id: link.item_id.to_hex(),
                        state: format!("{:?}", link.state),
                        created_at: link.created_at,
                    },
                    token,
                })
            }
            ("POST", ["api", "public-links", id, "regenerate"]) => {
                let ctx = self.ctx(req)?;
                let link_id = Id::parse(id)
                    .ok_or_else(|| Response::error(400, "validation", "malformed link id"))?;
                let token = self
                    .domain
                    .regenerate_public_link(&ctx, link_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "token": token }))
            }
            ("POST", ["api", "public-links", id, "revoke"]) => {
                let ctx = self.ctx(req)?;
                let link_id = Id::parse(id)
                    .ok_or_else(|| Response::error(400, "validation", "malformed link id"))?;
                self.domain
                    .revoke_public_link(&ctx, link_id)
                    .map_err(domain_error)?;
                ok(serde_json::json!({ "revoked": true }))
            }
            ("GET", ["api", "public", token]) => {
                let item = self
                    .domain
                    .resolve_public_link(token)
                    .map_err(domain_error)?;
                ok(PublicItemView {
                    id: item.id.to_hex(),
                    title: item.title,
                    item_type: item.item_type,
                })
            }
            // ---- inbox ----
            ("POST", ["api", "inbox", "pump"]) => {
                let ctx = self.ctx(req)?;
                let n = self
                    .domain
                    .pump_inbox_events(ctx.workspace_id)
                    .map_err(domain_error)?;
                ok(ProcessedResponse { processed: n })
            }
            ("GET", ["api", "inbox", "counts"]) => {
                let ctx = self.ctx(req)?;
                let counts = self.domain.inbox_counts(&ctx).map_err(domain_error)?;
                let mut view_counts = InboxCountsView {
                    default: 0,
                    signal: 0,
                    noise: 0,
                    snoozed: 0,
                    done: 0,
                };
                for (view, n) in counts {
                    match view {
                        InboxView::Signal => view_counts.signal = n,
                        InboxView::Noise => view_counts.noise = n,
                        InboxView::Snoozed => view_counts.snoozed = n,
                        InboxView::Done => view_counts.done = n,
                        InboxView::Default => view_counts.default = n,
                    }
                }
                ok(view_counts)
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
                for entry in &entries {
                    let item = self.domain.item_by_id(entry.target_item_id).ok().flatten();
                    out.push(InboxEntryView::from_entry(entry, item.as_ref()));
                }
                ok(InboxEntriesResponse { entries: out })
            }
            ("POST", ["api", "inbox", id, "done"]) => {
                let ctx = self.ctx(req)?;
                let entry_id = parse_id(id)?;
                let outcome = self
                    .domain
                    .mark_inbox_done(&ctx, entry_id)
                    .map_err(domain_error)?;
                ok(OutcomeResponse {
                    outcome: format!("{outcome:?}"),
                })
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
                ok(OutcomeResponse {
                    outcome: format!("{outcome:?}"),
                })
            }
            ("POST", ["api", "inbox", id, "reopen"]) => {
                let ctx = self.ctx(req)?;
                let entry_id = parse_id(id)?;
                let outcome = self
                    .domain
                    .reopen_inbox_entry(&ctx, entry_id)
                    .map_err(domain_error)?;
                ok(OutcomeResponse {
                    outcome: format!("{outcome:?}"),
                })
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
                ok(OutcomeResponse {
                    outcome: format!("{outcome:?}"),
                })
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
                let results: Vec<SearchResultView> = response
                    .results
                    .iter()
                    .map(SearchResultView::from)
                    .collect();
                ok(SearchResponse { results })
            }
            ("GET", ["api", "commands"]) => {
                let ctx = self.ctx(req)?;
                let menu = self
                    .domain
                    .command_menu(&ctx, req.query_param("filter").unwrap_or(""))
                    .map_err(domain_error)?;
                ok(CommandMenuView::from(&menu))
            }
            // ---- calls (Phase D: the calls transport) ----
            ("POST", ["api", "calls"]) => {
                let ctx = self.ctx(req)?;
                let call = self
                    .domain
                    .start_call(
                        &ctx,
                        intendant_core_domain::calls::CallOrigin::Instant {
                            invitees: Vec::new(),
                        },
                    )
                    .map_err(domain_error)?;
                ok(call)
            }
            ("GET", ["api", "calls"]) => {
                let ctx = self.ctx(req)?;
                let calls = self
                    .domain
                    .list_call_summaries(&ctx)
                    .map_err(domain_error)?;
                ok(calls)
            }
            ("POST", ["api", "calls", id, "guest"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let call_id = parse_id(id)?;
                let (_link, token) = self
                    .domain
                    .create_meeting_link(
                        &ctx,
                        intendant_core_domain::calls::MeetingLinkTarget::ExistingCall(call_id),
                    )
                    .map_err(domain_error)?;
                let participant = self
                    .domain
                    .join_via_link(&token, body["display_name"].as_str().unwrap_or(""))
                    .map_err(domain_error)?;
                ok(participant)
            }
            ("POST", ["api", "calls", id, "utterances"]) => {
                // The media seam: any workspace member may feed
                // the simulated stream (ledger 260).
                let _ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let participant_ref = parse_id(body["participant_id"].as_str().unwrap_or(""))?;
                self.domain.note_utterance(
                    parse_id(id)?,
                    participant_ref,
                    body["text"].as_str().unwrap_or(""),
                    body["at_offset_ms"].as_i64().unwrap_or(0),
                );
                ok(serde_json::json!({ "ok": true }))
            }
            ("POST", ["api", "calls", id, "end"]) => {
                let ctx = self.ctx(req)?;
                let call = self
                    .domain
                    .end_call(&ctx, parse_id(id)?)
                    .map_err(domain_error)?;
                ok(call)
            }
            ("GET", ["api", "calls", id, "record"]) => {
                let ctx = self.ctx(req)?;
                let view = self
                    .domain
                    .call_record_by_call(&ctx, parse_id(id)?)
                    .map_err(domain_error)?;
                ok(view)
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
                            origin: body["origin_item_id"].as_str().and_then(Id::parse).map(
                                |item_id| intendant_core_domain::tasks::OriginLink {
                                    kind: intendant_core_domain::tasks::OriginKind::Manual,
                                    target_item_id: Some(item_id),
                                },
                            ),
                            team_shared: body["team_shared"].as_bool(),
                            team_context: body["team_context"].as_bool().unwrap_or(true),
                            ..Default::default()
                        },
                    )
                    .map_err(domain_error)?;
                ok(TaskView::from(&created))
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
                ok(TaskPageView {
                    total: page.total,
                    groups: page
                        .groups
                        .iter()
                        .map(|g| TaskGroupView {
                            label: g.label.clone(),
                            tasks: g.tasks.iter().map(TaskView::from).collect(),
                        })
                        .collect(),
                })
            }
            ("GET", ["api", "tasks", id]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let found = self.domain.get_task(&ctx, task_id).map_err(domain_error)?;
                ok(TaskView::from(&found))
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
                ok(TaskView::from(&updated))
            }
            ("POST", ["api", "tasks", id, "priority"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let priority = match body["priority"].as_str() {
                    Some(text) => Some(Priority::parse(text).ok_or_else(|| {
                        Response::error(400, "validation", "priority outside the verified set")
                    })?),
                    None => None,
                };
                let updated = self
                    .domain
                    .set_task_priority(&ctx, task_id, priority)
                    .map_err(domain_error)?;
                ok(TaskView::from(&updated))
            }
            ("POST", ["api", "tasks", id, "rename"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let title = body["title"].as_str().unwrap_or("");
                let updated = self
                    .domain
                    .rename_task(&ctx, task_id, title)
                    .map_err(domain_error)?;
                ok(TaskView::from(&updated))
            }
            ("POST", ["api", "tasks", id, "dates"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                // set_task_dates writes both dates; keep the
                // stored start date and change only the due
                // date here.
                let current = self.domain.get_task(&ctx, task_id).map_err(domain_error)?;
                let due = match body["due_date"].as_str() {
                    Some(text) if !text.is_empty() => {
                        Some(intendant_core_domain::tasks::TaskDate::bare(text))
                    }
                    _ => None,
                };
                let updated = self
                    .domain
                    .set_task_dates(&ctx, task_id, current.start_date, due)
                    .map_err(domain_error)?;
                ok(TaskView::from(&updated))
            }
            ("POST", ["api", "tasks", id, "description"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let text = body["text"].as_str().unwrap_or("");
                let updated = self
                    .domain
                    .set_task_description(&ctx, task_id, RichText::from_plain(text))
                    .map_err(domain_error)?;
                ok(TaskView::from(&updated))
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
                ok(TaskView::from(&updated))
            }
            ("POST", ["api", "tasks", id, "delete"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let deleted = self
                    .domain
                    .delete_task(&ctx, task_id)
                    .map_err(domain_error)?;
                ok(TaskView::from(&deleted))
            }
            ("POST", ["api", "tasks", id, "restore"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let restored = self
                    .domain
                    .restore_task(&ctx, task_id)
                    .map_err(domain_error)?;
                ok(TaskView::from(&restored))
            }
            ("GET", ["api", "tasks", id, "comments"]) => {
                let ctx = self.ctx(req)?;
                let task_id = parse_id(id)?;
                let comments = self
                    .domain
                    .list_discussion(&ctx, task_id)
                    .map_err(domain_error)?;
                ok(CommentsResponse {
                    comments: comments.iter().map(DiscussionCommentView::from).collect(),
                })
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
                ok(CreatedCommentView::from(&comment))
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
                ok(ChecklistOutcomeView {
                    created: outcome.created.iter().map(TaskView::from).collect(),
                    skipped: outcome
                        .skipped
                        .iter()
                        .map(|(i, text)| SkippedItemView {
                            index: *i,
                            text: text.clone(),
                        })
                        .collect(),
                })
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
                ok(ProjectView::from(&created))
            }
            ("GET", ["api", "projects"]) => {
                let ctx = self.ctx(req)?;
                let projects = self.domain.list_projects(&ctx).map_err(domain_error)?;
                ok(ProjectsResponse {
                    projects: projects.iter().map(ProjectView::from).collect(),
                })
            }
            ("POST", ["api", "projects", id, "delete"]) => {
                let ctx = self.ctx(req)?;
                let project_id = parse_id(id)?;
                self.domain
                    .delete_project(&ctx, project_id)
                    .map_err(domain_error)?;
                ok(DeletedResponse { deleted: true })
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
                ok(DocumentView::from(&created))
            }
            ("GET", ["api", "documents"]) => {
                let ctx = self.ctx(req)?;
                let documents = self.domain.list_documents(&ctx).map_err(domain_error)?;
                ok(DocumentsResponse {
                    documents: documents.iter().map(DocumentView::from).collect(),
                })
            }
            ("GET", ["api", "documents", id]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let read = self
                    .domain
                    .read_document(&ctx, document_id, &self.domain)
                    .map_err(domain_error)?;
                ok(DocumentReadView {
                    document: DocumentView::from(&read.document),
                    embedded: read
                        .embedded
                        .iter()
                        .map(EmbeddedResolutionView::from)
                        .collect(),
                    discussion: read
                        .discussion
                        .iter()
                        .map(DocDiscussionView::from)
                        .collect(),
                })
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
                ok(DocumentView::from(&updated))
            }
            ("GET", ["api", "documents", id, "comments"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let comments = self
                    .domain
                    .list_comments(&ctx, document_id, true)
                    .map_err(domain_error)?;
                ok(DocumentCommentsResponse {
                    comments: comments.iter().map(DocumentCommentView::from).collect(),
                })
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
                ok(CreatedCommentView::from(&comment))
            }
            ("GET", ["api", "documents", id, "history"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let versions = self
                    .domain
                    .list_versions(&ctx, document_id)
                    .map_err(domain_error)?;
                ok(VersionsResponse {
                    versions: versions.iter().map(VersionView::from).collect(),
                })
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
                        ok(RestoreResponse {
                            restored: true,
                            ordinal: Some(v.ordinal),
                            already_current: None,
                        })
                    }
                    intendant_core_domain::documents::RestoreOutcome::AlreadyCurrent => {
                        ok(RestoreResponse {
                            restored: false,
                            ordinal: None,
                            already_current: Some(true),
                        })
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
                ok(DocumentView::from(&fork))
            }
            ("GET", ["api", "documents", id, "export"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let markdown = self
                    .domain
                    .export_markdown(&ctx, document_id)
                    .map_err(domain_error)?;
                ok(MarkdownResponse { markdown })
            }
            ("POST", ["api", "documents", id, "convert-checklist"]) => {
                let ctx = self.ctx(req)?;
                let document_id = parse_id(id)?;
                let outcome = self
                    .domain
                    .convert_checklist_to_tasks(&ctx, document_id, None, true)
                    .map_err(domain_error)?;
                ok(ChecklistOutcomeView {
                    created: outcome.created.iter().map(TaskView::from).collect(),
                    skipped: outcome
                        .skipped
                        .iter()
                        .map(|(i, text)| SkippedItemView {
                            index: *i,
                            text: text.clone(),
                        })
                        .collect(),
                })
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
                ok(SpaceView::from(&created))
            }
            ("GET", ["api", "messaging", "directory"]) => {
                let ctx = self.ctx(req)?;
                let spaces = self.domain.channel_directory(&ctx).map_err(domain_error)?;
                ok(SpacesResponse {
                    spaces: spaces.iter().map(SpaceView::from).collect(),
                })
            }
            ("GET", ["api", "messaging", "spaces"]) => {
                let ctx = self.ctx(req)?;
                let spaces = self.domain.list_my_spaces(&ctx).map_err(domain_error)?;
                let mut out = Vec::new();
                for space in &spaces {
                    let mut entry = SpaceView::from(space);
                    entry.unread_count =
                        Some(self.domain.unread_count(&ctx, space.space_id).unwrap_or(0));
                    out.push(entry);
                }
                ok(SpacesResponse { spaces: out })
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
                ok(SpaceView::from(&space))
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
                ok(SpaceView::from(&space))
            }
            ("POST", ["api", "messaging", "spaces", id, "join"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let space = self
                    .domain
                    .join_channel(&ctx, space_id)
                    .map_err(domain_error)?;
                ok(SpaceView::from(&space))
            }
            ("POST", ["api", "messaging", "spaces", id, "leave"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                self.domain
                    .leave_messaging_space(&ctx, space_id)
                    .map_err(domain_error)?;
                ok(LeftResponse { left: true })
            }
            ("POST", ["api", "messaging", "spaces", id, "archive"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let space = self
                    .domain
                    .archive_space(&ctx, space_id)
                    .map_err(domain_error)?;
                ok(SpaceView::from(&space))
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
                ok(AddedResponse { added: true })
            }
            ("POST", ["api", "messaging", "spaces", id, "read"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let position = self
                    .domain
                    .mark_space_read(&ctx, space_id)
                    .map_err(domain_error)?;
                ok(ReadPositionResponse {
                    read_position: position,
                })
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
                ok(ReadPositionResponse {
                    read_position: position,
                })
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
                ok(PreferenceResponse {
                    preference: format!("{:?}", participant.preference),
                    snooze_until: participant.snooze_until,
                })
            }
            ("GET", ["api", "messaging", "spaces", id, "messages"]) => {
                let ctx = self.ctx(req)?;
                let space_id = parse_id(id)?;
                let cursor: Option<u64> = req.query_param("cursor").and_then(|c| c.parse().ok());
                let page = self
                    .domain
                    .list_history(&ctx, space_id, cursor)
                    .map_err(domain_error)?;
                ok(MessagesPageView {
                    messages: page.messages.iter().map(MessageView::from).collect(),
                    next_cursor: page.next_cursor,
                })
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
                ok(MessageView::from(&view))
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
                ok(ThreadView {
                    root: MessageView::from(&root_view),
                    replies: thread.replies.iter().map(ThreadReplyView::from).collect(),
                })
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
                ok(PresentResponse { present })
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
                ok(MessageView::from(&view))
            }
            ("POST", ["api", "messaging", "messages", id, "delete"]) => {
                let ctx = self.ctx(req)?;
                let message_id = parse_id(id)?;
                let message = self
                    .domain
                    .delete_message(&ctx, message_id)
                    .map_err(domain_error)?;
                ok(DeletedResponse {
                    deleted: message.deleted,
                })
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
                ok(TaskView::from(&task))
            }
            // ---- databases (S15, on the runtime-metadata schema model) ----
            ("GET", ["api", "databases"]) => {
                let ctx = self.ctx(req)?;
                let objects = self.domain.list_databases(&ctx).map_err(domain_error)?;
                ok(DatabasesResponse {
                    databases: objects.iter().map(DatabaseView::from).collect(),
                })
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
                ok(DatabaseView::from(&object))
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
                ok(DatabaseDetailView {
                    database: DatabaseView::from(&object),
                    fields: fields.iter().map(FieldView::from).collect(),
                    rows: result.rows.iter().map(RowView::from).collect(),
                })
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
                ok(FieldView::from(&field))
            }
            ("POST", ["api", "databases", "fields", id, "rename"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let field = self
                    .domain
                    .rename_field(&ctx, parse_id(id)?, body["name"].as_str().unwrap_or(""))
                    .map_err(domain_error)?;
                ok(FieldView::from(&field))
            }
            ("DELETE", ["api", "databases", "fields", id]) => {
                let ctx = self.ctx(req)?;
                self.domain
                    .delete_field(&ctx, parse_id(id)?)
                    .map_err(domain_error)?;
                ok(DeletedResponse { deleted: true })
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
                ok(RowView::from(&view))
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
                ok(RowView::from(&view))
            }
            ("DELETE", ["api", "databases", "rows", id]) => {
                let ctx = self.ctx(req)?;
                let record_id = parse_id(id)?;
                self.domain
                    .delete_row(&ctx, record_id)
                    .map_err(domain_error)?;
                ok(DeletedResponse { deleted: true })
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
                ok(ViewCreatedView {
                    id: view.id.to_hex(),
                    name: view.name,
                    kind: format!("{:?}", view.kind),
                })
            }
            ("GET", ["api", "databases", id, "views", vid]) => {
                let ctx = self.ctx(req)?;
                let _object_id = parse_id(id)?;
                let view_id = parse_id(vid)?;
                let result = self
                    .domain
                    .evaluate_view(&ctx, view_id)
                    .map_err(domain_error)?;
                ok(ViewEvaluationView::from(&result))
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
                ok(NamedIdView {
                    id: query.id.to_hex(),
                    name: query.name,
                })
            }
            ("GET", ["api", "database-queries", id, "run"]) => {
                let ctx = self.ctx(req)?;
                let query_id = parse_id(id)?;
                let result = self
                    .domain
                    .run_saved_query(&ctx, query_id)
                    .map_err(domain_error)?;
                ok(QueryRunView {
                    sources: result
                        .rows_by_source
                        .iter()
                        .map(|(source, rows)| QuerySourceRowsView {
                            source: source.to_hex(),
                            rows: rows.iter().map(RowView::from).collect(),
                        })
                        .collect(),
                    inaccessible_sources: result
                        .inaccessible_sources
                        .iter()
                        .map(|i| i.to_hex())
                        .collect(),
                    unavailable_sources: result
                        .unavailable_sources
                        .iter()
                        .map(|i| i.to_hex())
                        .collect(),
                })
            }
            // ---- layout ----
            ("GET", ["api", "layout"]) => {
                let ctx = self.ctx(req)?;
                let class = req.query_param("class").unwrap_or("desktop");
                let layout = self.domain.get_layout(&ctx, class).map_err(domain_error)?;
                ok(LayoutView {
                    document: layout.document,
                    updated_at: layout.updated_at,
                })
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
                ok(LayoutView {
                    document: layout.document,
                    updated_at: layout.updated_at,
                })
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
                ok(FilesResponse { files })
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
                ok(FileResponse { file: record })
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
            Some("sync") | Some("presence") | Some("resolve") | Some("agents")
            | Some("approvals") | Some("routines") => Some(self.route_m5_inner(req, segments)),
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
                let body = ResolutionView::from(&resolution);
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
                ok(LayoutDocumentView {
                    document: layout.document,
                })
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
                        return ok(SyncPollResponse {
                            events: delivery.events,
                            next: delivery.next.after_seq,
                            has_more: delivery.has_more,
                            health: format!("{:?}", delivery.health).to_lowercase(),
                        });
                    }
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            }
            // ---- presence on the shared registry (WP27) ----
            // ---- Phase B: the agent layer (personas, agents,
            // sessions, approvals, standing approvals,
            // routines). The domain has carried these since M4;
            // this is their first transport. ----
            ("GET", ["api", "agents", "personas"]) => {
                let ctx = self.ctx(req)?;
                let personas = self.domain.list_personas(&ctx).map_err(domain_error)?;
                ok(PersonaListView {
                    personas: personas.iter().map(PersonaView::from).collect(),
                })
            }
            ("POST", ["api", "agents", "personas"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let scope = scope_from_preset(body["scope_preset"].as_str());
                let persona = self
                    .domain
                    .create_persona(&ctx, body["name"].as_str().unwrap_or(""), scope)
                    .map_err(domain_error)?;
                ok(PersonaView::from(&persona))
            }
            ("POST", ["api", "agents"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let scope = scope_from_preset(body["scope_preset"].as_str());
                let agent_id = self
                    .domain
                    .register_agent_actor(&ctx)
                    .map_err(domain_error)?;
                let issued = self
                    .domain
                    .issue_credential(
                        &ctx,
                        agent_id,
                        true,
                        body["label"].as_str().unwrap_or(""),
                        scope,
                        None,
                    )
                    .map_err(domain_error)?;
                ok(IssuedAgentView {
                    agent_id: agent_id.to_hex(),
                    credential: AgentCredentialView::from(&issued.credential),
                    secret: issued.secret.clone(),
                    consent_summary: issued.consent_summary.clone(),
                })
            }
            ("GET", ["api", "agents", "credentials"]) => {
                let ctx = self.ctx(req)?;
                let all = self.domain.list_credentials(&ctx).map_err(domain_error)?;
                ok(AgentCredentialListView {
                    credentials: all
                        .iter()
                        .filter(|c| c.holder_is_agent)
                        .map(AgentCredentialView::from)
                        .collect(),
                })
            }
            ("POST", ["api", "agents", "credentials", id, "revoke"]) => {
                let ctx = self.ctx(req)?;
                let credential = self
                    .domain
                    .revoke_credential(&ctx, parse_id(id)?)
                    .map_err(domain_error)?;
                ok(AgentCredentialView::from(&credential))
            }
            ("POST", ["api", "agents", "invoke"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let credential_id = parse_id(body["credential_id"].as_str().unwrap_or(""))?;
                let persona_id = match body["persona_id"].as_str() {
                    Some(s) => Some(parse_id(s)?),
                    None => None,
                };
                let instruction = body["instruction"].as_str().unwrap_or("");
                let plan = self
                    .runner
                    .derive_plan(&intendant_core_domain::agents::RunnerRequest {
                        instruction: instruction.to_string(),
                        workspace_id: ctx.workspace_id,
                        methods: intendant_core_domain::agents::runner_vocabulary(),
                    })
                    .map_err(|e| Response::error(502, "runner", &e))?;
                let session = self
                    .domain
                    .invoke_agent_with_runner(
                        &ctx,
                        credential_id,
                        persona_id,
                        instruction,
                        plan,
                        None,
                        None,
                        None,
                        self.runner.name(),
                    )
                    .map_err(domain_error)?;
                ok(AgentSessionView::from(&session))
            }
            ("GET", ["api", "agents", "sessions"]) => {
                let ctx = self.ctx(req)?;
                let sessions = self
                    .domain
                    .list_agent_sessions(&ctx)
                    .map_err(domain_error)?;
                ok(AgentSessionListView {
                    sessions: sessions.iter().map(AgentSessionView::from).collect(),
                })
            }
            ("GET", ["api", "agents", "sessions", id]) => {
                let ctx = self.ctx(req)?;
                let session = self
                    .domain
                    .agent_session(parse_id(id)?)
                    .map_err(domain_error)?
                    .filter(|s| s.workspace_id == ctx.workspace_id)
                    .ok_or_else(|| Response::error(404, "not_found", "session not found"))?;
                ok(AgentSessionView::from(&session))
            }
            ("POST", ["api", "agents", "sessions", id, "run"]) => {
                let _ctx = self.ctx(req)?;
                let session = self
                    .domain
                    .run_session(parse_id(id)?)
                    .map_err(domain_error)?;
                ok(AgentSessionView::from(&session))
            }
            ("POST", ["api", "agents", "sessions", id, "stop"]) => {
                let ctx = self.ctx(req)?;
                let session = self
                    .domain
                    .stop_session(&ctx, parse_id(id)?)
                    .map_err(domain_error)?;
                ok(AgentSessionView::from(&session))
            }
            ("POST", ["api", "agents", "sessions", id, "steer"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let session = self
                    .domain
                    .steer_session(&ctx, parse_id(id)?, body["text"].as_str().unwrap_or(""))
                    .map_err(domain_error)?;
                ok(AgentSessionView::from(&session))
            }
            ("GET", ["api", "approvals"]) => {
                let ctx = self.ctx(req)?;
                let approvals = self.domain.pending_approvals(&ctx).map_err(domain_error)?;
                ok(ApprovalListView {
                    approvals: approvals.iter().map(ApprovalRequestView::from).collect(),
                })
            }
            ("POST", ["api", "approvals", id, "decide"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let session = self
                    .domain
                    .decide_approval(
                        &ctx,
                        parse_id(id)?,
                        body["approve"].as_bool().unwrap_or(false),
                    )
                    .map_err(domain_error)?;
                ok(AgentSessionView::from(&session))
            }
            ("GET", ["api", "agents", agent_id, "standing-approvals"]) => {
                let ctx = self.ctx(req)?;
                let approvals = self
                    .domain
                    .list_agent_standing_approvals(&ctx, parse_id(agent_id)?)
                    .map_err(domain_error)?;
                ok(AgentStandingApprovalListView {
                    standing_approvals: approvals
                        .iter()
                        .map(AgentStandingApprovalView::from)
                        .collect(),
                })
            }
            ("POST", ["api", "agents", agent_id, "standing-approvals"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let class = gate_class_from_key(body["gate_class"].as_str().unwrap_or(""))
                    .ok_or_else(|| Response::error(400, "validation", "unknown gate class"))?;
                let days = body["days"].as_i64().unwrap_or(30).max(1);
                let approval = self
                    .domain
                    .grant_agent_standing_approval(
                        &ctx,
                        parse_id(agent_id)?,
                        class,
                        now_millis() + days * 86_400_000,
                    )
                    .map_err(domain_error)?;
                ok(AgentStandingApprovalView::from(&approval))
            }
            ("POST", ["api", "agents", "standing-approvals", id, "revoke"]) => {
                let ctx = self.ctx(req)?;
                let approval = self
                    .domain
                    .revoke_agent_standing_approval(&ctx, parse_id(id)?)
                    .map_err(domain_error)?;
                ok(AgentStandingApprovalView::from(&approval))
            }
            ("GET", ["api", "routines"]) => {
                let ctx = self.ctx(req)?;
                let routines = self.domain.list_routines(&ctx).map_err(domain_error)?;
                ok(RoutineListView {
                    routines: routines.iter().map(RoutineView::from).collect(),
                })
            }
            ("POST", ["api", "routines"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let credential_id = parse_id(body["credential_id"].as_str().unwrap_or(""))?;
                let persona_id = match body["persona_id"].as_str() {
                    Some(s) => Some(parse_id(s)?),
                    None => None,
                };
                let grant = scope_from_preset(body["scope_preset"].as_str());
                let trig = &body["trigger"];
                let trigger = match trig["kind"].as_str() {
                    Some("event") => Trigger::Event {
                        event_kind: trig["event_kind"].as_str().unwrap_or("").to_string(),
                        object_id: match trig["object_id"].as_str() {
                            Some(s) => Some(parse_id(s)?),
                            None => None,
                        },
                    },
                    _ => {
                        let interval = trig["interval_millis"]
                            .as_i64()
                            .unwrap_or(3_600_000)
                            .max(60_000);
                        Trigger::Schedule {
                            interval_millis: interval,
                            next_run_at: now_millis() + interval,
                        }
                    }
                };
                let routine = self
                    .domain
                    .create_routine(
                        &ctx,
                        body["name"].as_str().unwrap_or(""),
                        body["instruction"].as_str().unwrap_or(""),
                        persona_id,
                        credential_id,
                        grant,
                        trigger,
                        body["condition"].as_str().map(|s| s.to_string()),
                    )
                    .map_err(domain_error)?;
                ok(RoutineView::from(&routine))
            }
            ("POST", ["api", "routines", id, "enable"]) => {
                let ctx = self.ctx(req)?;
                let routine = self
                    .domain
                    .set_routine_enabled(&ctx, parse_id(id)?, true)
                    .map_err(domain_error)?;
                ok(RoutineView::from(&routine))
            }
            ("POST", ["api", "routines", id, "disable"]) => {
                let ctx = self.ctx(req)?;
                let routine = self
                    .domain
                    .set_routine_enabled(&ctx, parse_id(id)?, false)
                    .map_err(domain_error)?;
                ok(RoutineView::from(&routine))
            }
            ("POST", ["api", "routines", id, "run"]) => {
                let ctx = self.ctx(req)?;
                let run = self
                    .domain
                    .run_routine(&ctx, parse_id(id)?, "manual", None, &*self.runner)
                    .map_err(domain_error)?;
                ok(RoutineRunView::from(&run))
            }
            ("GET", ["api", "routines", id, "runs"]) => {
                let ctx = self.ctx(req)?;
                let runs = self
                    .domain
                    .list_routine_runs(&ctx, parse_id(id)?)
                    .map_err(domain_error)?;
                ok(RoutineRunListView {
                    runs: runs.iter().map(RoutineRunView::from).collect(),
                })
            }
            ("GET", ["api", "routines", id, "standing-approvals"]) => {
                let ctx = self.ctx(req)?;
                let approvals = self
                    .domain
                    .list_routine_standing_approvals(&ctx, parse_id(id)?)
                    .map_err(domain_error)?;
                ok(RoutineStandingApprovalListView {
                    standing_approvals: approvals
                        .iter()
                        .map(RoutineStandingApprovalView::from)
                        .collect(),
                })
            }
            ("POST", ["api", "routines", id, "standing-approvals"]) => {
                let ctx = self.ctx(req)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let class = gate_class_from_key(body["gate_class"].as_str().unwrap_or(""))
                    .ok_or_else(|| Response::error(400, "validation", "unknown gate class"))?;
                let days = body["days"].as_i64().unwrap_or(30).max(1);
                let approval = self
                    .domain
                    .grant_standing_approval(
                        &ctx,
                        parse_id(id)?,
                        class,
                        now_millis() + days * 86_400_000,
                    )
                    .map_err(domain_error)?;
                ok(RoutineStandingApprovalView::from(&approval))
            }
            ("POST", ["api", "routines", "standing-approvals", id, "revoke"]) => {
                let ctx = self.ctx(req)?;
                let approval = self
                    .domain
                    .revoke_standing_approval(&ctx, parse_id(id)?)
                    .map_err(domain_error)?;
                ok(RoutineStandingApprovalView::from(&approval))
            }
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
                ok(RosterResponse { roster })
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
                ok(RosterResponse { roster })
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
                ok(EmptyResponse {})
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
                ok(ConnectionResponse { connection })
            }
            ("GET", ["api", "provider-connections"]) => {
                let ctx = self.ctx(req)?;
                let connections = self
                    .domain
                    .list_provider_connections(&ctx)
                    .map_err(domain_error)?;
                ok(ConnectionsResponse { connections })
            }
            ("POST", ["api", "provider-connections", _id, "disconnect"]) => {
                let ctx = self.ctx(req)?;
                let connection = self
                    .domain
                    .disconnect_provider(&ctx, id_at(2)?, Some(&*self.provider))
                    .map_err(domain_error)?;
                ok(ConnectionResponse { connection })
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
                ok(ConnectionResponse { connection })
            }
            ("POST", ["api", "provider-connections", _id, "widen"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let connection = self
                    .domain
                    .widen_connection_scope(&ctx, id_at(2)?, strings(&body["objects"]))
                    .map_err(domain_error)?;
                ok(ConnectionResponse { connection })
            }
            ("GET", ["api", "provider-connections", _id, "streams"]) => {
                let _ctx = self.ctx(req)?;
                let streams = self
                    .domain
                    .connection_streams(id_at(2)?)
                    .map_err(domain_error)?;
                ok(StreamsResponse { streams })
            }
            ("POST", ["api", "streams", _id, "backfill"]) => {
                let ctx = self.ctx(req)?;
                let stream = self
                    .domain
                    .run_backfill(&ctx, id_at(2)?, &*self.provider)
                    .map_err(domain_error)?;
                ok(StreamResponse { stream })
            }
            ("POST", ["api", "streams", _id, "sync"]) => {
                let ctx = self.ctx(req)?;
                let stream = self
                    .domain
                    .sync_stream_once(&ctx, id_at(2)?, &*self.provider)
                    .map_err(domain_error)?;
                ok(StreamResponse { stream })
            }
            // ---- mail (WP15) ----

            // ---- plans, entitlements, export (WP19) ----
            ("GET", ["api", "plans"]) => {
                let _ctx = self.ctx(req)?;
                ok(PlansResponse {
                    plans: intendant_core_domain::distribution::plan_catalogue(),
                })
            }
            ("GET", ["api", "entitlements"]) => {
                let ctx = self.ctx(req)?;
                let status = self.domain.entitlement_status(&ctx).map_err(domain_error)?;
                ok(EntitlementResponse { status })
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
                ok(AssignmentResponse { assignment })
            }
            ("GET", ["api", "admin", "usage"]) => {
                let ctx = self.ctx(req)?;
                let usage = self.domain.workspace_usage(&ctx).map_err(domain_error)?;
                ok(UsageResponse { usage })
            }
            ("GET", ["api", "exports"]) => {
                let ctx = self.ctx(req)?;
                let exports = self.domain.list_exports(&ctx).map_err(domain_error)?;
                let exports: Vec<ExportRecordView> =
                    exports.iter().map(ExportRecordView::from).collect();
                ok(ExportsResponse { exports })
            }
            ("POST", ["api", "exports"]) => {
                let ctx = self.ctx(req)?;
                let export = self.domain.create_export(&ctx).map_err(domain_error)?;
                let mut view = ExportRecordView::from(&export);
                view.created_at = None;
                ok(ExportResponse { export: view })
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
                ok(ArtefactResponse { artefact })
            }
            ("POST", ["api", "exports", _id, "verify"]) => {
                let ctx = self.ctx(req)?;
                let verified = self
                    .domain
                    .verify_export(&ctx, id_at(2)?)
                    .map_err(domain_error)?;
                ok(VerifiedResponse { verified })
            }
            ("POST", ["api", "exports", _id, "delete"]) => {
                let ctx = self.ctx(req)?;
                self.domain
                    .delete_export(&ctx, id_at(2)?)
                    .map_err(domain_error)?;
                ok(DeletedResponse { deleted: true })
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
                        body["timezone"].as_str().map(|s| s.to_string()),
                        body["currency"].as_str().unwrap_or("USD"),
                        policy,
                        body["notify_assignees"].as_bool().unwrap_or(false),
                        objects,
                    )
                    .map_err(domain_error)?;
                ok(ImportPlanResponse { plan })
            }
            ("GET", ["api", "imports", "plans", _id, "preview"]) => {
                let ctx = self.ctx(req)?;
                let preview = self
                    .domain
                    .preview_import(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(ImportPreviewResponse { preview })
            }
            ("POST", ["api", "imports", "plans", _id, "execute"]) => {
                let ctx = self.ctx(req)?;
                let batch = self
                    .domain
                    .execute_import(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(ImportBatchResponse { batch })
            }
            ("POST", ["api", "imports", "batches", _id, "undo"]) => {
                let ctx = self.ctx(req)?;
                let batch = self
                    .domain
                    .undo_import(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(ImportBatchResponse { batch })
            }
            ("GET", ["api", "imports", "batches", _id, "failure-report"]) => {
                let ctx = self.ctx(req)?;
                let report = self
                    .domain
                    .import_failure_report(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(ImportReportResponse { report })
            }
            // ---- CRM (WP17) ----
            ("POST", ["api", "crm", "setup"]) => {
                let ctx = self.ctx(req)?;
                let setup = self.domain.ensure_crm(&ctx).map_err(domain_error)?;
                ok(CrmSetupView {
                    companies_object_id: setup.companies_object_id.to_hex(),
                    contacts_object_id: setup.contacts_object_id.to_hex(),
                    opportunities_object_id: setup.opportunities_object_id.to_hex(),
                    auto_create_enabled: setup.auto_create_enabled,
                })
            }
            ("POST", ["api", "crm", "auto-create"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let setup = self
                    .domain
                    .set_crm_auto_create(&ctx, body["enabled"].as_bool().unwrap_or(false))
                    .map_err(domain_error)?;
                ok(AutoCreateResponse {
                    auto_create_enabled: setup.auto_create_enabled,
                })
            }
            ("GET", ["api", "crm", "companies"]) => {
                let ctx = self.ctx(req)?;
                let companies = self.domain.list_companies(&ctx).map_err(domain_error)?;
                ok(CompaniesResponse { companies })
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
                ok(CompanyResponse { company })
            }
            ("POST", ["api", "crm", "companies", _id, "stage"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let company = self
                    .domain
                    .set_company_stage(&ctx, id_at(3)?, body["stage"].as_str())
                    .map_err(domain_error)?;
                ok(CompanyResponse { company })
            }
            ("GET", ["api", "crm", "companies", _id]) => {
                let ctx = self.ctx(req)?;
                let view = self
                    .domain
                    .company_view(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(CompanyDetailView::from(&view))
            }
            ("GET", ["api", "crm", "contacts"]) => {
                let ctx = self.ctx(req)?;
                let contacts = self.domain.list_contacts(&ctx).map_err(domain_error)?;
                ok(ContactsResponse { contacts })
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
                ok(ContactResponse { contact })
            }
            ("GET", ["api", "crm", "records", _id, "timeline"]) => {
                let ctx = self.ctx(req)?;
                let timeline = self
                    .domain
                    .crm_timeline(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(TimelineResponse { timeline })
            }
            ("GET", ["api", "crm", "records", id, "comments"]) => {
                let ctx = self.ctx(req)?;
                let record_id = parse_id(id)?;
                let comments = self
                    .domain
                    .list_discussion(&ctx, record_id)
                    .map_err(domain_error)?;
                ok(CommentsResponse {
                    comments: comments.iter().map(DiscussionCommentView::from).collect(),
                })
            }
            ("POST", ["api", "crm", "records", id, "comments"]) => {
                let ctx = self.ctx(req)?;
                let record_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let comment = self
                    .domain
                    .add_discussion_comment(
                        &ctx,
                        record_id,
                        RichText::from_plain(body["text"].as_str().unwrap_or("")),
                    )
                    .map_err(domain_error)?;
                ok(CreatedCommentView::from(&comment))
            }
            ("GET", ["api", "crm", "records", id, "files"]) => {
                let ctx = self.ctx(req)?;
                let record_id = parse_id(id)?;
                let files = self
                    .domain
                    .record_files(&ctx, record_id)
                    .map_err(domain_error)?;
                ok(RecordFilesResponse {
                    files: files.iter().map(|f| f.to_hex()).collect(),
                })
            }
            ("POST", ["api", "crm", "records", id, "files"]) => {
                let ctx = self.ctx(req)?;
                let record_id = parse_id(id)?;
                let body = req
                    .json()
                    .map_err(|(s, m)| Response::error(s, "validation", &m))?;
                let file_id = parse_id(body["file_id"].as_str().unwrap_or(""))?;
                let files = self
                    .domain
                    .link_record_file(&ctx, record_id, file_id)
                    .map_err(domain_error)?;
                ok(RecordFilesResponse {
                    files: files.iter().map(|f| f.to_hex()).collect(),
                })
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
                ok(AssociationResponse { association: row })
            }
            ("POST", ["api", "crm", "associations", _id, "dissociate"]) => {
                let ctx = self.ctx(req)?;
                let row = self
                    .domain
                    .crm_dissociate(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(AssociationResponse { association: row })
            }
            ("GET", ["api", "crm", "pipelines"]) => {
                let ctx = self.ctx(req)?;
                let pipelines = self.domain.list_pipelines(&ctx).map_err(domain_error)?;
                ok(PipelineListView { pipelines })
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
                let tracks = match body["tracks"].as_str() {
                    Some("contacts") => "contacts",
                    _ => "opportunities",
                };
                let pipeline = self
                    .domain
                    .create_pipeline(
                        &ctx,
                        body["name"].as_str().unwrap_or("Pipeline"),
                        stages,
                        tracks,
                    )
                    .map_err(domain_error)?;
                ok(PipelineResponse { pipeline })
            }
            ("GET", ["api", "crm", "pipelines", _id, "board"]) => {
                let ctx = self.ctx(req)?;
                let board = self
                    .domain
                    .pipeline_board(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                let board: Vec<BoardStageView> = board
                    .into_iter()
                    .map(|(stage, records)| BoardStageView { stage, records })
                    .collect();
                ok(BoardResponse { board })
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
                ok(OpportunityResponse { opportunity })
            }
            ("POST", ["api", "crm", "opportunities", _id, "move"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let opportunity = self
                    .domain
                    .move_opportunity(&ctx, id_at(3)?, body["stage_id"].as_str().unwrap_or(""))
                    .map_err(domain_error)?;
                ok(OpportunityResponse { opportunity })
            }
            ("GET", ["api", "crm", "enrichment-queue"]) => {
                let ctx = self.ctx(req)?;
                let queue = self
                    .domain
                    .enrichment_review_queue(&ctx)
                    .map_err(domain_error)?;
                ok(OffersResponse { offers: queue })
            }
            ("POST", ["api", "crm", "enrichment", _id, "apply"]) => {
                let ctx = self.ctx(req)?;
                let offer = self
                    .domain
                    .apply_enrichment_offer(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(OfferResponse { offer })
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
                ok(EventsResponse { events })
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
                ok(EventResponse { event })
            }
            ("POST", ["api", "calendar", "events", _id, "edit"]) => {
                let ctx = self.ctx(req)?;
                let body = body(req)?;
                let event = self
                    .domain
                    .edit_event(
                        &ctx,
                        id_at(3)?,
                        body["base_version"].as_u64().unwrap_or(0),
                        body["start_ms"].as_i64(),
                        body["end_ms"].as_i64(),
                        body["title"].as_str().map(|s| s.to_string()),
                    )
                    .map_err(domain_error)?;
                ok(EventResponse { event })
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
                ok(EventResponse { event })
            }
            ("POST", ["api", "calendar", "events", _id, "cancel"]) => {
                let ctx = self.ctx(req)?;
                let event = self
                    .domain
                    .cancel_event(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(EventResponse { event })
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
                ok(IntervalsResponse { intervals })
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
                        body["timezone"].as_str().unwrap_or("UTC"),
                    )
                    .map_err(domain_error)?;
                ok(BookingLinkResponse { link })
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
                ok(SlotsResponse { slots })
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
                ok(BookingResponse { booking: outcome })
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
                ok(BookingLinkResponse { link })
            }
            ("GET", ["api", "mail", "threads"]) => {
                let ctx = self.ctx(req)?;
                let connection = req.query_param("connection").and_then(Id::parse);
                let threads = self
                    .domain
                    .list_mail_threads(&ctx, connection)
                    .map_err(domain_error)?;
                ok(MailThreadsResponse { threads })
            }
            ("GET", ["api", "mail", "threads", _id]) => {
                let ctx = self.ctx(req)?;
                let (thread, messages) = self
                    .domain
                    .read_mail_thread(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(MailThreadReadResponse { thread, messages })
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
                ok(SharedResponse { shared: true })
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
                ok(TaskIdResponse {
                    task_id: task.id.to_hex(),
                })
            }
            ("POST", ["api", "mail", "threads", _id, "shared-done"]) => {
                let ctx = self.ctx(req)?;
                let state = self
                    .domain
                    .shared_mark_done(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(SharedStateResponse { state })
            }
            ("POST", ["api", "mail", "threads", _id, "shared-open"]) => {
                let ctx = self.ctx(req)?;
                let (_thread, messages, state) = self
                    .domain
                    .shared_open_thread(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(SharedOpenResponse { messages, state })
            }
            ("GET", ["api", "mail", "drafts"]) => {
                let ctx = self.ctx(req)?;
                let drafts = self.domain.list_drafts(&ctx).map_err(domain_error)?;
                ok(DraftsResponse { drafts })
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
                ok(DraftResponse { draft })
            }
            ("POST", ["api", "mail", "drafts", _id, "approve"]) => {
                let ctx = self.ctx(req)?;
                let draft = self
                    .domain
                    .approve_draft(&ctx, id_at(3)?)
                    .map_err(domain_error)?;
                ok(DraftResponse { draft })
            }
            ("POST", ["api", "mail", "drafts", _id, "send"]) => {
                let ctx = self.ctx(req)?;
                let message = self
                    .domain
                    .send_draft(&ctx, id_at(3)?, &*self.provider)
                    .map_err(domain_error)?;
                ok(MailMessageResponse { message })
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
                ok(DraftResponse { draft })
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
                ok(SharedInboxResponse { inbox })
            }
            ("GET", ["api", "mail", "classification-sensitivity"]) => {
                let ctx = self.ctx(req)?;
                let sensitivity = self
                    .domain
                    .mail_classification_sensitivity(&ctx)
                    .map_err(domain_error)?;
                ok(SensitivityResponse { sensitivity })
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
                ok(SensitivityResponse { sensitivity })
            }
            _ => Err(Response::error(404, "not_found", "no such route")),
        };
        result
    }
}

/// Resolve a scope preset name to a Scope (Phase B transport).
/// Unknown or absent names resolve to Read Only: the narrowest
/// preset, so a malformed body narrows rather than widens.
fn scope_from_preset(name: Option<&str>) -> Scope {
    match name {
        Some("Read and Write") => Scope::read_and_write(),
        Some("Maximally Permissive") => Scope::maximally_permissive(),
        _ => Scope::read_only(),
    }
}

/// Parse a gate-class key (the wire form the protocol views
/// emit) back into the domain enum.
fn gate_class_from_key(key: &str) -> Option<GateClass> {
    match key {
        "send_mail" => Some(GateClass::SendMail),
        "merge_code_change" => Some(GateClass::MergeCodeChange),
        "sharing_change" => Some(GateClass::SharingChange),
        "delete_item" => Some(GateClass::DeleteItem),
        "external_action" => Some(GateClass::ExternalAction),
        "act_on_behalf" => Some(GateClass::ActOnBehalf),
        _ => None,
    }
}

/// The transport's clock, for the two values the domain takes
/// as parameters (standing-approval expiry, a schedule
/// trigger's first run). Millis since the epoch, the domain's
/// own convention.
fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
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
