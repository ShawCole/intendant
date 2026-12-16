//! The shell's API client (port of the React shell's api.ts).
//! The shell holds no domain truth: every read and write goes
//! through these calls, with the session's access token and the
//! current workspace presented on each one.
//!
//! Wire types are the server's own protocol views
//! (intendant-core-protocol::views) — the same structs the
//! server serialises — so the contract is compiler-checked on
//! both sides. Request bodies keep the React client's ad-hoc
//! JSON shapes, which are the server's accepted inputs.

use intendant_core_protocol::views::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, RequestInit};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub access_token: String,
    pub workspace_id: String,
}

const TOKEN_KEY: &str = "intendant.accessToken";
const WORKSPACE_KEY: &str = "intendant.workspaceId";

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub fn load_session() -> Option<Session> {
    let store = storage()?;
    let token = store.get_item(TOKEN_KEY).ok().flatten();
    let workspace = store.get_item(WORKSPACE_KEY).ok().flatten();
    match (token, workspace) {
        (Some(access_token), Some(workspace_id)) => Some(Session {
            access_token,
            workspace_id,
        }),
        (Some(access_token), None) => Some(Session {
            access_token,
            workspace_id: String::new(),
        }),
        _ => None,
    }
}

pub fn save_session(session: Option<&Session>) {
    let Some(store) = storage() else { return };
    match session {
        Some(s) => {
            let _ = store.set_item(TOKEN_KEY, &s.access_token);
            if !s.workspace_id.is_empty() {
                let _ = store.set_item(WORKSPACE_KEY, &s.workspace_id);
            }
        }
        None => {
            let _ = store.remove_item(TOKEN_KEY);
            let _ = store.remove_item(WORKSPACE_KEY);
        }
    }
}

/// A failed call, with the server's structured error class when
/// it sent one (the React client's ApiError).
#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: u16,
    pub class: String,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for ApiError {}

fn network_error(status: u16) -> ApiError {
    ApiError {
        status,
        class: "service_unavailable".to_string(),
        message: format!("request failed ({status})"),
    }
}

/// encodeURIComponent, for query values.
pub fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub async fn call<T: DeserializeOwned>(
    session: Option<&Session>,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Result<T, ApiError> {
    let window = web_sys::window().ok_or_else(|| network_error(0))?;
    let init = RequestInit::new();
    init.set_method(method);
    let headers = Headers::new().map_err(|_| network_error(0))?;
    let _ = headers.set("content-type", "application/json");
    if let Some(s) = session {
        if !s.access_token.is_empty() {
            let _ = headers.set("authorization", &format!("Bearer {}", s.access_token));
        }
        if !s.workspace_id.is_empty() {
            let _ = headers.set("x-workspace-id", &s.workspace_id);
        }
    }
    init.set_headers(&headers);
    if let Some(body) = body {
        init.set_body(&JsValue::from_str(&body.to_string()));
    }
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str_and_init(path, &init))
        .await
        .map_err(|_| network_error(0))?
        .dyn_into()
        .map_err(|_| network_error(0))?;
    let status = response.status();
    let ok = response.ok();
    let text: String = JsFuture::from(response.text().map_err(|_| network_error(0))?)
        .await
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    let parsed: Value = if text.is_empty() {
        json!({})
    } else {
        serde_json::from_str(&text).unwrap_or_else(|_| json!({}))
    };
    if !ok {
        return Err(ApiError {
            status,
            class: parsed
                .pointer("/error/class")
                .and_then(|v| v.as_str())
                .unwrap_or("service_unavailable")
                .to_string(),
            message: parsed
                .pointer("/error/message")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("request failed ({status})")),
        });
    }
    serde_json::from_value(parsed).map_err(|e| ApiError {
        status,
        class: "decode_error".to_string(),
        message: format!("response did not match the wire contract: {e}"),
    })
}

// ----------------------------------------------------------------
// Auth, session, inbox pump

pub async fn request_code(email: &str) -> Result<CodeResponse, ApiError> {
    call(None, "POST", "/api/auth/code", Some(json!({ "email": email }))).await
}

pub async fn redeem_code(email: &str, code: &str) -> Result<RedeemResponse, ApiError> {
    call(
        None,
        "POST",
        "/api/auth/redeem",
        Some(json!({ "email": email, "code": code })),
    )
    .await
}

pub async fn list_workspaces(session: &Session) -> Result<WorkspaceListView, ApiError> {
    call(Some(session), "GET", "/api/workspaces", None).await
}

pub async fn create_workspace(
    session: &Session,
    name: &str,
) -> Result<WorkspaceCreatedView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/workspaces",
        Some(json!({ "name": name })),
    )
    .await
}

pub async fn session_info(session: &Session) -> Result<SessionView, ApiError> {
    call(Some(session), "GET", "/api/session", None).await
}

pub async fn list_members(session: &Session) -> Result<MembersResponse, ApiError> {
    call(Some(session), "GET", "/api/members", None).await
}

pub async fn invite_member(session: &Session, body: Value) -> Result<Value, ApiError> {
    call(Some(session), "POST", "/api/members/invite", Some(body)).await
}

pub async fn remove_member(
    session: &Session,
    membership_id: &str,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/members/{membership_id}/remove"),
        None,
    )
    .await
}

pub async fn my_invitations(session: &Session) -> Result<Value, ApiError> {
    call(Some(session), "GET", "/api/invitations/mine", None).await
}

pub async fn accept_invitation(
    session: &Session,
    invitation_id: &str,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/invitations/{invitation_id}/accept"),
        Some(json!({})),
    )
    .await
}

pub async fn item_shares(
    session: &Session,
    item_id: &str,
) -> Result<ItemSharesResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/items/{item_id}/shares"),
        None,
    )
    .await
}

pub async fn grant_item_access(
    session: &Session,
    item_id: &str,
    body: Value,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/items/{item_id}/grants"),
        Some(body),
    )
    .await
}

pub async fn revoke_grant(session: &Session, grant_id: &str) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/grants/{grant_id}/revoke"),
        Some(json!({})),
    )
    .await
}

pub async fn create_public_link(
    session: &Session,
    item_id: &str,
) -> Result<PublicLinkCreatedResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/items/{item_id}/public-links"),
        Some(json!({})),
    )
    .await
}

pub async fn regenerate_public_link(
    session: &Session,
    link_id: &str,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/public-links/{link_id}/regenerate"),
        Some(json!({})),
    )
    .await
}

pub async fn revoke_public_link(
    session: &Session,
    link_id: &str,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/public-links/{link_id}/revoke"),
        Some(json!({})),
    )
    .await
}

pub async fn pump_inbox(session: &Session) -> Result<ProcessedResponse, ApiError> {
    call(Some(session), "POST", "/api/inbox/pump", None).await
}

// ----------------------------------------------------------------
// Inbox

pub async fn inbox_counts(session: &Session) -> Result<InboxCountsView, ApiError> {
    call(Some(session), "GET", "/api/inbox/counts", None).await
}

pub async fn inbox_list(
    session: &Session,
    view: &str,
    page: u32,
) -> Result<InboxEntriesResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/inbox?view={}&page={page}", encode_uri_component(view)),
        None,
    )
    .await
}

pub async fn inbox_done(session: &Session, entry_id: &str) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/inbox/{entry_id}/done"),
        None,
    )
    .await
}

pub async fn inbox_snooze(
    session: &Session,
    entry_id: &str,
    wake_at: i64,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/inbox/{entry_id}/snooze"),
        Some(json!({ "wake_at": wake_at })),
    )
    .await
}

pub async fn inbox_reopen(session: &Session, entry_id: &str) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/inbox/{entry_id}/reopen"),
        None,
    )
    .await
}

// ----------------------------------------------------------------
// Search, commands, items

pub async fn search(session: &Session, text: &str) -> Result<SearchResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/search?text={}", encode_uri_component(text)),
        None,
    )
    .await
}

pub async fn commands(session: &Session, filter: &str) -> Result<CommandMenuView, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/commands?filter={}", encode_uri_component(filter)),
        None,
    )
    .await
}


// ----------------------------------------------------------------
// Layout — the document is opaque to the server; its shape is
// the shell's own contract, narrowed here in exactly one place
// (as in the React client).

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneState {
    pub surface: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arg: Option<String>,
}

impl PaneState {
    pub fn surface(surface: &str) -> Self {
        PaneState {
            surface: surface.to_string(),
            item_id: None,
            arg: None,
        }
    }
    pub fn with_arg(surface: &str, arg: &str) -> Self {
        PaneState {
            surface: surface.to_string(),
            item_id: None,
            arg: Some(arg.to_string()),
        }
    }
    pub fn item(item_id: &str) -> Self {
        PaneState {
            surface: "item".to_string(),
            item_id: Some(item_id.to_string()),
            arg: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutDocument {
    pub panes: Vec<PaneState>,
    pub focused: usize,
}

pub async fn get_layout(
    session: &Session,
    device_class: &str,
) -> Result<(LayoutDocument, i64), ApiError> {
    let res: LayoutView = call(
        Some(session),
        "GET",
        &format!("/api/layout?class={device_class}"),
        None,
    )
    .await?;
    let document: LayoutDocument =
        serde_json::from_value(res.document).map_err(|e| ApiError {
            status: 200,
            class: "decode_error".to_string(),
            message: format!("layout document did not match the shell contract: {e}"),
        })?;
    Ok((document, res.updated_at))
}

pub async fn put_layout(
    session: &Session,
    device_class: &str,
    document: &LayoutDocument,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "PUT",
        "/api/layout",
        Some(json!({ "class": device_class, "document": document })),
    )
    .await
}

// ----------------------------------------------------------------
// Tasks and projects

pub async fn tasks(
    session: &Session,
    view: &str,
    group_by: &str,
) -> Result<TaskPageView, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/tasks?view={view}&group_by={group_by}"),
        None,
    )
    .await
}

pub async fn create_task(session: &Session, title: &str) -> Result<TaskView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/tasks",
        Some(json!({ "title": title })),
    )
    .await
}

pub async fn set_task_status(
    session: &Session,
    task_id: &str,
    status: &str,
) -> Result<TaskView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/tasks/{task_id}/status"),
        Some(json!({ "status": status })),
    )
    .await
}

pub async fn set_task_priority(
    session: &Session,
    task_id: &str,
    priority: Option<&str>,
) -> Result<TaskView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/tasks/{task_id}/priority"),
        Some(json!({ "priority": priority })),
    )
    .await
}

pub async fn rename_task(
    session: &Session,
    task_id: &str,
    title: &str,
) -> Result<TaskView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/tasks/{task_id}/rename"),
        Some(json!({ "title": title })),
    )
    .await
}

pub async fn set_task_due(
    session: &Session,
    task_id: &str,
    due_date: Option<&str>,
) -> Result<TaskView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/tasks/{task_id}/dates"),
        Some(json!({ "due_date": due_date })),
    )
    .await
}

pub async fn set_task_description(
    session: &Session,
    task_id: &str,
    text: &str,
) -> Result<TaskView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/tasks/{task_id}/description"),
        Some(json!({ "text": text })),
    )
    .await
}

pub async fn delete_task(session: &Session, task_id: &str) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/tasks/{task_id}/delete"),
        Some(json!({})),
    )
    .await
}

pub async fn task_comments(
    session: &Session,
    task_id: &str,
) -> Result<CommentsResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/tasks/{task_id}/comments"),
        None,
    )
    .await
}

pub async fn add_task_comment(
    session: &Session,
    task_id: &str,
    text: &str,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/tasks/{task_id}/comments"),
        Some(json!({ "text": text })),
    )
    .await
}

pub async fn projects(session: &Session) -> Result<ProjectsResponse, ApiError> {
    call(Some(session), "GET", "/api/projects", None).await
}

pub async fn create_project(session: &Session, name: &str) -> Result<ProjectView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/projects",
        Some(json!({ "name": name })),
    )
    .await
}

// ----------------------------------------------------------------
// Documents

pub async fn documents(session: &Session) -> Result<DocumentsResponse, ApiError> {
    call(Some(session), "GET", "/api/documents", None).await
}

pub async fn create_document(
    session: &Session,
    name: &str,
    body_text: &str,
) -> Result<DocumentView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/documents",
        Some(json!({ "name": name, "body_text": body_text })),
    )
    .await
}

pub async fn get_document(
    session: &Session,
    document_id: &str,
) -> Result<DocumentReadView, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/documents/{document_id}"),
        None,
    )
    .await
}

pub async fn edit_document(
    session: &Session,
    document_id: &str,
    body_text: &str,
) -> Result<DocumentView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/documents/{document_id}/edit"),
        Some(json!({ "body_text": body_text })),
    )
    .await
}

pub async fn document_comments(
    session: &Session,
    document_id: &str,
) -> Result<DocumentCommentsResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/documents/{document_id}/comments"),
        None,
    )
    .await
}

pub async fn add_document_comment(
    session: &Session,
    document_id: &str,
    text: &str,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/documents/{document_id}/comments"),
        Some(json!({ "text": text })),
    )
    .await
}

pub async fn document_history(
    session: &Session,
    document_id: &str,
) -> Result<VersionsResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/documents/{document_id}/history"),
        None,
    )
    .await
}

pub async fn restore_document_version(
    session: &Session,
    document_id: &str,
    ordinal: u64,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/documents/{document_id}/restore"),
        Some(json!({ "ordinal": ordinal })),
    )
    .await
}

pub async fn fork_document_version(
    session: &Session,
    document_id: &str,
    ordinal: u64,
) -> Result<DocumentView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/documents/{document_id}/fork"),
        Some(json!({ "ordinal": ordinal })),
    )
    .await
}

pub async fn export_document(
    session: &Session,
    document_id: &str,
) -> Result<MarkdownResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/documents/{document_id}/export"),
        None,
    )
    .await
}

/// A bytes-returning sibling of `call` for the file
/// download route, whose body is the file itself.
pub async fn call_bytes(
    session: Option<&Session>,
    path: &str,
) -> Result<Vec<u8>, ApiError> {
    let window = web_sys::window().ok_or_else(|| network_error(0))?;
    let init = web_sys::RequestInit::new();
    init.set_method("GET");
    let headers = web_sys::Headers::new().map_err(|_| network_error(0))?;
    if let Some(s) = session {
        if !s.access_token.is_empty() {
            let _ = headers.set("authorization", &format!("Bearer {}", s.access_token));
        }
        if !s.workspace_id.is_empty() {
            let _ = headers.set("x-workspace-id", &s.workspace_id);
        }
    }
    init.set_headers(&headers);
    let response: web_sys::Response =
        wasm_bindgen_futures::JsFuture::from(window.fetch_with_str_and_init(path, &init))
            .await
            .map_err(|_| network_error(0))?
            .dyn_into()
            .map_err(|_| network_error(0))?;
    if !response.ok() {
        return Err(network_error(response.status()));
    }
    let buffer = wasm_bindgen_futures::JsFuture::from(
        response.array_buffer().map_err(|_| network_error(0))?,
    )
    .await
    .map_err(|_| network_error(0))?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

pub async fn download_file_bytes(
    session: &Session,
    file_id: &str,
) -> Result<Vec<u8>, ApiError> {
    call_bytes(Some(session), &format!("/api/files/{file_id}/download")).await
}

// ----------------------------------------------------------------
// Messaging

pub async fn messaging_spaces(session: &Session) -> Result<SpacesResponse, ApiError> {
    call(Some(session), "GET", "/api/messaging/spaces", None).await
}

pub async fn messaging_directory(session: &Session) -> Result<SpacesResponse, ApiError> {
    call(Some(session), "GET", "/api/messaging/directory", None).await
}

pub async fn create_channel(
    session: &Session,
    name: &str,
    visibility: &str,
) -> Result<SpaceView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/messaging/channels",
        Some(json!({ "name": name, "visibility": visibility })),
    )
    .await
}

pub async fn join_space(session: &Session, space_id: &str) -> Result<SpaceView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/messaging/spaces/{space_id}/join"),
        None,
    )
    .await
}

pub async fn space_messages(
    session: &Session,
    space_id: &str,
    cursor: Option<i64>,
) -> Result<MessagesPageView, ApiError> {
    let query = cursor.map(|c| format!("?cursor={c}")).unwrap_or_default();
    call(
        Some(session),
        "GET",
        &format!("/api/messaging/spaces/{space_id}/messages{query}"),
        None,
    )
    .await
}

pub async fn send_message(
    session: &Session,
    space_id: &str,
    text: &str,
    thread_root: Option<&str>,
) -> Result<MessageView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/messaging/spaces/{space_id}/messages"),
        Some(json!({ "text": text, "thread_root": thread_root })),
    )
    .await
}

pub async fn message_thread(
    session: &Session,
    message_id: &str,
) -> Result<ThreadView, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/messaging/messages/{message_id}/thread"),
        None,
    )
    .await
}

pub async fn react_to_message(
    session: &Session,
    message_id: &str,
    symbol: &str,
) -> Result<PresentResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/messaging/messages/{message_id}/react"),
        Some(json!({ "symbol": symbol })),
    )
    .await
}

pub async fn mark_space_read(
    session: &Session,
    space_id: &str,
) -> Result<ReadPositionResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/messaging/spaces/{space_id}/read"),
        None,
    )
    .await
}

pub async fn set_space_preference(
    session: &Session,
    space_id: &str,
    preference: &str,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/messaging/spaces/{space_id}/preference"),
        Some(json!({ "preference": preference })),
    )
    .await
}

// ----------------------------------------------------------------
// Databases and files

pub async fn create_database(session: &Session, name: &str) -> Result<DatabaseView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/databases",
        Some(json!({
            "name": name,
            "fields": [
                { "name": "name", "label": "Name", "type": "text" },
                { "name": "stage", "label": "Stage", "type": "select", "options": [
                    { "value": "Prospect", "label": "Prospect" },
                    { "value": "Demo", "label": "Demo" },
                    { "value": "Closed", "label": "Closed" },
                ] },
                { "name": "revenue", "label": "Revenue", "type": "number" },
            ],
        })),
    )
    .await
}

pub async fn get_database(
    session: &Session,
    id: &str,
) -> Result<DatabaseDetailView, ApiError> {
    call(Some(session), "GET", &format!("/api/databases/{id}"), None).await
}

pub async fn databases(session: &Session) -> Result<DatabasesResponse, ApiError> {
    call(Some(session), "GET", "/api/databases", None).await
}

pub async fn create_database_with_fields(
    session: &Session,
    name: &str,
    fields: Value,
) -> Result<DatabaseView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/databases",
        Some(json!({ "name": name, "fields": fields })),
    )
    .await
}

pub async fn add_database_field(
    session: &Session,
    database_id: &str,
    spec: Value,
) -> Result<FieldView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/databases/{database_id}/fields"),
        Some(spec),
    )
    .await
}

pub async fn rename_database_field(
    session: &Session,
    field_id: &str,
    name: &str,
) -> Result<FieldView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/databases/fields/{field_id}/rename"),
        Some(json!({ "name": name })),
    )
    .await
}

pub async fn delete_database_field(
    session: &Session,
    field_id: &str,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "DELETE",
        &format!("/api/databases/fields/{field_id}"),
        None,
    )
    .await
}

pub async fn add_database_row(
    session: &Session,
    id: &str,
    values: Vec<Value>,
) -> Result<RowView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/databases/{id}/rows"),
        Some(json!({ "values": values })),
    )
    .await
}

/// Set one cell on a database row (the record write path):
/// `value` is the wire's tagged cell shape, or null to clear.
pub async fn set_cell(
    session: &Session,
    row_id: &str,
    field_id: &str,
    value: &Value,
) -> Result<RowView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/databases/rows/{row_id}/cells"),
        Some(json!({ "field_id": field_id, "value": value })),
    )
    .await
}

pub async fn files(session: &Session) -> Result<FilesResponse, ApiError> {
    call(Some(session), "GET", "/api/files", None).await
}

pub async fn upload_file(
    session: &Session,
    name: &str,
    content_type: &str,
    content_base64: &str,
) -> Result<FileResponse, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/files",
        Some(json!({
            "name": name,
            "content_type": content_type,
            "content_base64": content_base64,
        })),
    )
    .await
}

// ----------------------------------------------------------------
// Provider connections and mail (M3)

pub async fn provider_connections(session: &Session) -> Result<ConnectionsResponse, ApiError> {
    call(Some(session), "GET", "/api/provider-connections", None).await
}

pub async fn connect_provider(
    session: &Session,
    body: Value,
) -> Result<ConnectionResponse, ApiError> {
    call(Some(session), "POST", "/api/provider-connections", Some(body)).await
}

pub async fn connection_streams(
    session: &Session,
    connection_id: &str,
) -> Result<StreamsResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/provider-connections/{connection_id}/streams"),
        None,
    )
    .await
}

pub async fn run_backfill(session: &Session, stream_id: &str) -> Result<StreamResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/streams/{stream_id}/backfill"),
        None,
    )
    .await
}

pub async fn disconnect_provider(
    session: &Session,
    connection_id: &str,
) -> Result<ConnectionResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/provider-connections/{connection_id}/disconnect"),
        None,
    )
    .await
}

pub async fn mail_threads(session: &Session) -> Result<MailThreadsResponse, ApiError> {
    call(Some(session), "GET", "/api/mail/threads", None).await
}

pub async fn mail_thread(
    session: &Session,
    thread_id: &str,
) -> Result<MailThreadReadResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/mail/threads/{thread_id}"),
        None,
    )
    .await
}

pub async fn mail_drafts(session: &Session) -> Result<DraftsResponse, ApiError> {
    call(Some(session), "GET", "/api/mail/drafts", None).await
}

pub async fn create_draft(session: &Session, body: Value) -> Result<DraftResponse, ApiError> {
    call(Some(session), "POST", "/api/mail/drafts", Some(body)).await
}

pub async fn send_draft(
    session: &Session,
    draft_id: &str,
) -> Result<MailMessageResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/mail/drafts/{draft_id}/send"),
        None,
    )
    .await
}

pub async fn approve_draft(session: &Session, draft_id: &str) -> Result<DraftResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/mail/drafts/{draft_id}/approve"),
        None,
    )
    .await
}

pub async fn classification_sensitivity(
    session: &Session,
) -> Result<SensitivityResponse, ApiError> {
    call(
        Some(session),
        "GET",
        "/api/mail/classification-sensitivity",
        None,
    )
    .await
}

pub async fn set_classification_sensitivity(
    session: &Session,
    sensitivity: &str,
) -> Result<SensitivityResponse, ApiError> {
    call(
        Some(session),
        "PUT",
        "/api/mail/classification-sensitivity",
        Some(json!({ "sensitivity": sensitivity })),
    )
    .await
}

// ----------------------------------------------------------------
// Calendar and booking (M3)

pub async fn calendar_events(
    session: &Session,
    from: i64,
    to: i64,
) -> Result<EventsResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/calendar/events?from={from}&to={to}"),
        None,
    )
    .await
}

pub async fn create_event(session: &Session, body: Value) -> Result<EventResponse, ApiError> {
    call(Some(session), "POST", "/api/calendar/events", Some(body)).await
}

pub async fn respond_event(
    session: &Session,
    event_id: &str,
    response: &str,
) -> Result<EventResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/calendar/events/{event_id}/respond"),
        Some(json!({ "response": response })),
    )
    .await
}

pub async fn edit_event(
    session: &Session,
    event_id: &str,
    body: Value,
) -> Result<EventResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/calendar/events/{event_id}/edit"),
        Some(body),
    )
    .await
}

pub async fn cancel_event(session: &Session, event_id: &str) -> Result<EventResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/calendar/events/{event_id}/cancel"),
        None,
    )
    .await
}

pub async fn free_busy(
    session: &Session,
    member: &str,
    from: i64,
    to: i64,
) -> Result<IntervalsResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/calendar/free-busy?member={member}&from={from}&to={to}"),
        None,
    )
    .await
}

pub async fn create_booking_link(
    session: &Session,
    body: Value,
) -> Result<BookingLinkResponse, ApiError> {
    call(Some(session), "POST", "/api/booking/links", Some(body)).await
}

pub async fn booking_slots(
    session: &Session,
    link_id: &str,
    day: i64,
) -> Result<SlotsResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/booking/links/{link_id}/slots?day={day}"),
        None,
    )
    .await
}

pub async fn book_slot(
    session: &Session,
    link_id: &str,
    body: Value,
) -> Result<BookingResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/booking/links/{link_id}/book"),
        Some(body),
    )
    .await
}

pub async fn pause_booking_link(
    session: &Session,
    link_id: &str,
    paused: bool,
) -> Result<BookingLinkResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/booking/links/{link_id}/pause"),
        Some(json!({ "paused": paused })),
    )
    .await
}

// ----------------------------------------------------------------
// CRM (M3)

pub async fn crm_setup(session: &Session) -> Result<CrmSetupView, ApiError> {
    call(Some(session), "POST", "/api/crm/setup", None).await
}

pub async fn crm_companies(session: &Session) -> Result<CompaniesResponse, ApiError> {
    call(Some(session), "GET", "/api/crm/companies", None).await
}

pub async fn crm_create_company(
    session: &Session,
    name: &str,
    domain: &str,
) -> Result<CompanyResponse, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/crm/companies",
        Some(json!({ "name": name, "domain": domain })),
    )
    .await
}

pub async fn crm_set_stage(
    session: &Session,
    company_id: &str,
    stage: Option<&str>,
) -> Result<CompanyResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/crm/companies/{company_id}/stage"),
        Some(json!({ "stage": stage })),
    )
    .await
}

pub async fn crm_contacts(session: &Session) -> Result<ContactsResponse, ApiError> {
    call(Some(session), "GET", "/api/crm/contacts", None).await
}

pub async fn crm_create_contact(
    session: &Session,
    name: &str,
    emails: Vec<String>,
    company_id: Option<&str>,
) -> Result<ContactResponse, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/crm/contacts",
        Some(json!({ "name": name, "emails": emails, "company_id": company_id })),
    )
    .await
}

pub async fn crm_timeline(session: &Session, record_id: &str) -> Result<TimelineResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/crm/records/{record_id}/timeline"),
        None,
    )
    .await
}

pub async fn crm_create_pipeline(
    session: &Session,
    name: &str,
    stages: Vec<String>,
    tracks: &str,
) -> Result<PipelineResponse, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/crm/pipelines",
        Some(json!({ "name": name, "stages": stages, "tracks": tracks })),
    )
    .await
}

/// Move one opportunity to a pipeline stage (the board's
/// drop): the domain records the stage history.
pub async fn crm_move_opportunity(
    session: &Session,
    opportunity_id: &str,
    stage_id: &str,
) -> Result<OpportunityResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/crm/opportunities/{opportunity_id}/move"),
        Some(json!({ "stage_id": stage_id })),
    )
    .await
}

pub async fn crm_list_pipelines(
    session: &Session,
) -> Result<PipelineListView, ApiError> {
    call(Some(session), "GET", "/api/crm/pipelines", None).await
}

/// One row of the workspace call list (Phase D): the
/// server's CallListEntry, mirrored for the record
/// page's Calls tab.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct CallListEntry {
    pub id: String,
    pub title: String,
    pub state: String,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub participants: Vec<String>,
}

pub async fn list_calls(session: &Session) -> Result<Vec<CallListEntry>, ApiError> {
    call(Some(session), "GET", "/api/calls", None).await
}

pub async fn crm_record_comments(
    session: &Session,
    record_id: &str,
) -> Result<CommentsResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/crm/records/{record_id}/comments"),
        None,
    )
    .await
}

pub async fn crm_add_record_comment(
    session: &Session,
    record_id: &str,
    text: &str,
) -> Result<CreatedCommentView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/crm/records/{record_id}/comments"),
        Some(json!({ "text": text })),
    )
    .await
}

pub async fn crm_record_files(
    session: &Session,
    record_id: &str,
) -> Result<RecordFilesResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/crm/records/{record_id}/files"),
        None,
    )
    .await
}

pub async fn crm_link_record_file(
    session: &Session,
    record_id: &str,
    file_id: &str,
) -> Result<RecordFilesResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/crm/records/{record_id}/files"),
        Some(json!({ "file_id": file_id })),
    )
    .await
}

pub async fn create_task_for_record(
    session: &Session,
    title: &str,
    record_id: &str,
) -> Result<TaskView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/tasks",
        Some(json!({ "title": title, "origin_item_id": record_id })),
    )
    .await
}

pub async fn crm_board(session: &Session, pipeline_id: &str) -> Result<BoardResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/crm/pipelines/{pipeline_id}/board"),
        None,
    )
    .await
}

pub async fn crm_enrichment_queue(session: &Session) -> Result<OffersResponse, ApiError> {
    call(Some(session), "GET", "/api/crm/enrichment-queue", None).await
}

pub async fn crm_apply_enrichment(
    session: &Session,
    offer_id: &str,
) -> Result<OfferResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/crm/enrichment/{offer_id}/apply"),
        None,
    )
    .await
}

// ----------------------------------------------------------------
// Imports (M3)

pub async fn stage_import(session: &Session, body: Value) -> Result<ImportPlanResponse, ApiError> {
    call(Some(session), "POST", "/api/imports/plans", Some(body)).await
}

pub async fn import_preview(
    session: &Session,
    plan_id: &str,
) -> Result<ImportPreviewResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/imports/plans/{plan_id}/preview"),
        None,
    )
    .await
}

pub async fn execute_import(
    session: &Session,
    plan_id: &str,
) -> Result<ImportBatchResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/imports/plans/{plan_id}/execute"),
        None,
    )
    .await
}

pub async fn undo_import(
    session: &Session,
    batch_id: &str,
) -> Result<ImportBatchResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/imports/batches/{batch_id}/undo"),
        None,
    )
    .await
}

pub async fn import_failure_report(
    session: &Session,
    batch_id: &str,
) -> Result<ImportReportResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/imports/batches/{batch_id}/failure-report"),
        None,
    )
    .await
}

// ----------------------------------------------------------------
// Plans and export (M3)

pub async fn plans(session: &Session) -> Result<PlansResponse, ApiError> {
    call(Some(session), "GET", "/api/plans", None).await
}

pub async fn entitlements(session: &Session) -> Result<EntitlementResponse, ApiError> {
    call(Some(session), "GET", "/api/entitlements", None).await
}

pub async fn assign_plan(
    session: &Session,
    plan_id: &str,
    seats: i64,
) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/plans/assign",
        Some(json!({ "plan_id": plan_id, "seats": seats })),
    )
    .await
}

pub async fn admin_usage(session: &Session) -> Result<UsageResponse, ApiError> {
    call(Some(session), "GET", "/api/admin/usage", None).await
}

pub async fn exports(session: &Session) -> Result<ExportsResponse, ApiError> {
    call(Some(session), "GET", "/api/exports", None).await
}

pub async fn create_export(session: &Session) -> Result<ExportResponse, ApiError> {
    call(Some(session), "POST", "/api/exports", None).await
}

pub async fn verify_export(session: &Session, export_id: &str) -> Result<VerifiedResponse, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/exports/{export_id}/verify"),
        None,
    )
    .await
}

pub async fn download_export(
    session: &Session,
    export_id: &str,
) -> Result<ArtefactResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/exports/{export_id}/download"),
        None,
    )
    .await
}

pub async fn delete_export(session: &Session, export_id: &str) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/exports/{export_id}/delete"),
        None,
    )
    .await
}

// ----------------------------------------------------------------
// Realtime, presence, links, restore (M5)

// The subscription is a long-poll against the member's
// checkpoint: pass the last `next` received; the answer is the
// events after it, in order, plus the stream's health.
pub async fn sync_poll(
    session: &Session,
    after: u64,
    wait_ms: u64,
) -> Result<SyncPollResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/sync/poll?after={after}&wait_ms={wait_ms}"),
        None,
    )
    .await
}

pub async fn presence_heartbeat(
    session: &Session,
    item_id: &str,
    surface: &str,
    detail: Option<Value>,
) -> Result<RosterResponse, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/presence/heartbeat",
        Some(json!({ "item_id": item_id, "surface": surface, "detail": detail })),
    )
    .await
}

pub async fn presence_roster(session: &Session, item_id: &str) -> Result<RosterResponse, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/presence?item_id={}", encode_uri_component(item_id)),
        None,
    )
    .await
}

pub async fn presence_leave(session: &Session, item_id: &str) -> Result<Value, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/presence/leave",
        Some(json!({ "item_id": item_id })),
    )
    .await
}

pub async fn resolve_link(session: &Session, link: &str) -> Result<ResolutionView, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/resolve?link={}", encode_uri_component(link)),
        None,
    )
    .await
}

pub async fn restore_layout(session: &Session, device: &str) -> Result<Value, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/layout/restore?device={device}"),
        None,
    )
    .await
}

/// The shell's connection presentation (the specification's
/// offline and reconnection rules). The shell never queues
/// mutations client-side: a write is a call, and a failed call
/// is a visible failure — nothing is ever silently dropped or
/// applied later without the member seeing it. What this tracks
/// is the live channel's health, so the shell can show "live",
/// "reconnecting", or "offline" honestly:
///
/// - a successful poll (or any successful call) is `live`;
/// - a failed poll is `reconnecting` while retries continue;
/// - after `offline_after_ms` without a success it is `offline`,
///   and the next success returns it to `live` with a poll from
///   the last checkpoint, so reconnection replays exactly what
///   was missed — no gap, no duplicate application.
pub struct LiveConnection {
    pub state: &'static str,
    pub checkpoint: u64,
    last_success_at: f64,
    offline_after_ms: f64,
}

impl LiveConnection {
    pub fn new(offline_after_ms: f64) -> Self {
        LiveConnection {
            state: "live",
            checkpoint: 0,
            last_success_at: js_sys::Date::now(),
            offline_after_ms,
        }
    }

    pub fn note_success(&mut self, next: u64) {
        self.checkpoint = next;
        self.last_success_at = js_sys::Date::now();
        self.state = "live";
    }

    pub fn note_failure(&mut self) {
        self.state = if js_sys::Date::now() - self.last_success_at >= self.offline_after_ms {
            "offline"
        } else {
            "reconnecting"
        };
    }
}

impl Default for LiveConnection {
    fn default() -> Self {
        Self::new(30_000.0)
    }
}

// ----------------------------------------------------------------
// Agents, sessions, approvals, routines (Phase B, the witness
// layer). One function per transport route; wire types are the
// protocol views, as everywhere in this client.

pub async fn list_personas(session: &Session) -> Result<PersonaListView, ApiError> {
    call(Some(session), "GET", "/api/agents/personas", None).await
}

pub async fn create_persona(
    session: &Session,
    name: &str,
    scope_preset: &str,
) -> Result<PersonaView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/agents/personas",
        Some(json!({ "name": name, "scope_preset": scope_preset })),
    )
    .await
}

pub async fn list_agent_credentials(
    session: &Session,
) -> Result<AgentCredentialListView, ApiError> {
    call(Some(session), "GET", "/api/agents/credentials", None).await
}

pub async fn create_agent(
    session: &Session,
    label: &str,
    scope_preset: &str,
) -> Result<IssuedAgentView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/agents",
        Some(json!({ "label": label, "scope_preset": scope_preset })),
    )
    .await
}

pub async fn revoke_agent_credential(
    session: &Session,
    credential_id: &str,
) -> Result<AgentCredentialView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/agents/credentials/{credential_id}/revoke"),
        Some(json!({})),
    )
    .await
}

pub async fn invoke_agent(
    session: &Session,
    credential_id: &str,
    persona_id: Option<&str>,
    instruction: &str,
) -> Result<AgentSessionView, ApiError> {
    call(
        Some(session),
        "POST",
        "/api/agents/invoke",
        Some(json!({
            "credential_id": credential_id,
            "persona_id": persona_id,
            "instruction": instruction,
        })),
    )
    .await
}

pub async fn list_agent_sessions(
    session: &Session,
) -> Result<AgentSessionListView, ApiError> {
    call(Some(session), "GET", "/api/agents/sessions", None).await
}

pub async fn get_agent_session(
    session: &Session,
    id: &str,
) -> Result<AgentSessionView, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/agents/sessions/{id}"),
        None,
    )
    .await
}

pub async fn run_agent_session(
    session: &Session,
    id: &str,
) -> Result<AgentSessionView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/agents/sessions/{id}/run"),
        Some(json!({})),
    )
    .await
}

pub async fn stop_agent_session(
    session: &Session,
    id: &str,
) -> Result<AgentSessionView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/agents/sessions/{id}/stop"),
        Some(json!({})),
    )
    .await
}

pub async fn steer_agent_session(
    session: &Session,
    id: &str,
    text: &str,
) -> Result<AgentSessionView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/agents/sessions/{id}/steer"),
        Some(json!({ "text": text })),
    )
    .await
}

pub async fn list_approvals(session: &Session) -> Result<ApprovalListView, ApiError> {
    call(Some(session), "GET", "/api/approvals", None).await
}

pub async fn decide_approval(
    session: &Session,
    id: &str,
    approve: bool,
) -> Result<AgentSessionView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/approvals/{id}/decide"),
        Some(json!({ "approve": approve })),
    )
    .await
}

pub async fn list_agent_standing(
    session: &Session,
    agent_id: &str,
) -> Result<AgentStandingApprovalListView, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/agents/{agent_id}/standing-approvals"),
        None,
    )
    .await
}

pub async fn grant_agent_standing(
    session: &Session,
    agent_id: &str,
    gate_class: &str,
    days: i64,
) -> Result<AgentStandingApprovalView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/agents/{agent_id}/standing-approvals"),
        Some(json!({ "gate_class": gate_class, "days": days })),
    )
    .await
}

pub async fn revoke_agent_standing(
    session: &Session,
    id: &str,
) -> Result<AgentStandingApprovalView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/agents/standing-approvals/{id}/revoke"),
        Some(json!({})),
    )
    .await
}

pub async fn list_routines(session: &Session) -> Result<RoutineListView, ApiError> {
    call(Some(session), "GET", "/api/routines", None).await
}

pub async fn create_routine(
    session: &Session,
    body: Value,
) -> Result<RoutineView, ApiError> {
    call(Some(session), "POST", "/api/routines", Some(body)).await
}

pub async fn set_routine_enabled(
    session: &Session,
    id: &str,
    enabled: bool,
) -> Result<RoutineView, ApiError> {
    let verb = if enabled { "enable" } else { "disable" };
    call(
        Some(session),
        "POST",
        &format!("/api/routines/{id}/{verb}"),
        Some(json!({})),
    )
    .await
}

pub async fn run_routine(session: &Session, id: &str) -> Result<RoutineRunView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/routines/{id}/run"),
        Some(json!({})),
    )
    .await
}

pub async fn list_routine_runs(
    session: &Session,
    id: &str,
) -> Result<RoutineRunListView, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/routines/{id}/runs"),
        None,
    )
    .await
}

pub async fn list_routine_standing(
    session: &Session,
    routine_id: &str,
) -> Result<RoutineStandingApprovalListView, ApiError> {
    call(
        Some(session),
        "GET",
        &format!("/api/routines/{routine_id}/standing-approvals"),
        None,
    )
    .await
}

pub async fn grant_routine_standing(
    session: &Session,
    routine_id: &str,
    gate_class: &str,
    days: i64,
) -> Result<RoutineStandingApprovalView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/routines/{routine_id}/standing-approvals"),
        Some(json!({ "gate_class": gate_class, "days": days })),
    )
    .await
}

pub async fn revoke_routine_standing(
    session: &Session,
    id: &str,
) -> Result<RoutineStandingApprovalView, ApiError> {
    call(
        Some(session),
        "POST",
        &format!("/api/routines/standing-approvals/{id}/revoke"),
        Some(json!({})),
    )
    .await
}
