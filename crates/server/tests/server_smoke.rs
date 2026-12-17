//! Server acceptance tests: the PostgreSQL store against the
//! real database (when DATABASE_URL is set), and the HTTP
//! transport end to end over a socket against the in-memory
//! store.

use intendant_core_domain::Domain;
use intendant_core_store::{BlobStore, MemStore, Store, WriteOp};
use intendant_server::{serve_listener, App, PgStore, SignInDelivery};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

#[test]
fn pg_store_round_trip_when_database_configured() {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        // The suite stays green without a database; the store is
        // exercised in deployment-shaped runs where the variable
        // is set. (CI sets it; see the workflow.)
        return;
    };
    let store = PgStore::connect(&url).unwrap();
    let collection = format!("test-{}", std::process::id());
    store.put(&collection, "a", vec![1, 2, 3]).unwrap();
    assert_eq!(store.get(&collection, "a").unwrap().unwrap(), vec![1, 2, 3]);
    store
        .transact(&[
            WriteOp::Put {
                collection: collection.clone(),
                key: "b".into(),
                value: vec![9],
            },
            WriteOp::Remove {
                collection: collection.clone(),
                key: "a".into(),
            },
        ])
        .unwrap();
    assert!(store.get(&collection, "a").unwrap().is_none());
    let rows = store.scan_prefix(&collection, "").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, "b");
    store.put_blob("test-blob", b"bytes").unwrap();
    assert_eq!(store.get_blob("test-blob").unwrap().unwrap(), b"bytes");
    store.remove_blob("test-blob").unwrap();
    store.remove(&collection, "b").unwrap();
}

struct Client {
    port: u16,
}

impl Client {
    fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        workspace: Option<&str>,
        body: Option<serde_json::Value>,
    ) -> (u16, serde_json::Value) {
        let body_text = body.map(|b| b.to_string()).unwrap_or_default();
        let mut raw = format!(
            "{method} {path} HTTP/1.1\r\nhost: localhost\r\ncontent-type: application/json\r\ncontent-length: {}\r\n",
            body_text.len()
        );
        if let Some(token) = token {
            raw += &format!("authorization: Bearer {token}\r\n");
        }
        if let Some(ws) = workspace {
            raw += &format!("x-workspace-id: {ws}\r\n");
        }
        raw += "\r\n";
        raw += &body_text;
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.write_all(raw.as_bytes()).unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        let status: u16 = text
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let body_start = text.find("\r\n\r\n").map(|i| i + 4).unwrap_or(text.len());
        let value: serde_json::Value =
            serde_json::from_str(&text[body_start..]).unwrap_or(serde_json::Value::Null);
        (status, value)
    }
}

#[test]
fn http_end_to_end_sign_in_workspace_home_layout() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
        provider: std::sync::Arc::new(intendant_core_domain::syncprov::SimulatedProvider::new()),
        runner: std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        signin_delivery: SignInDelivery::Dev,
    });
    std::thread::spawn(move || {
        let _ = serve_listener(app, listener);
    });
    let client = Client { port };

    // Sign-in code flow.
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com", "code": code })),
    );
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_string();

    // Workspace creation and session.
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Team" })),
    );
    assert_eq!(status, 200, "{body}");
    let ws = body["id"].as_str().unwrap().to_string();
    let (status, body) = client.call("GET", "/api/session", Some(&token), Some(&ws), None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["role"], "Owner");

    // First-run layout opens the live floor (home).
    let (status, body) = client.call(
        "GET",
        "/api/layout?class=desktop",
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["document"]["panes"][0]["surface"], "home");

    // Create a task through its surface endpoint (the generic
    // items route was removed in Phase A); the inbox starts
    // empty; search finds it.
    let (status, body) = client.call(
        "POST",
        "/api/tasks",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "title": "Write the report" })),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = client.call("GET", "/api/inbox", Some(&token), Some(&ws), None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["entries"].as_array().unwrap().len(), 0);
    let (status, body) = client.call(
        "GET",
        "/api/search?text=report",
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["results"].as_array().unwrap().len(), 1);

    // Unauthenticated calls are refused.
    let (status, _body) = client.call("GET", "/api/inbox", None, Some(&ws), None);
    assert_eq!(status, 401);
}

// ---- WP10 (S12) HTTP surface ----

#[test]
fn http_tasks_projects_end_to_end() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
        provider: std::sync::Arc::new(intendant_core_domain::syncprov::SimulatedProvider::new()),
        runner: std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        signin_delivery: SignInDelivery::Dev,
    });
    std::thread::spawn(move || {
        let _ = serve_listener(app, listener);
    });
    let client = Client { port };
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com", "code": code })),
    );
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Team" })),
    );
    assert_eq!(status, 200, "{body}");
    let ws = body["id"].as_str().unwrap().to_string();

    // Create a task: born Not Started, Priority unset.
    let (status, body) = client.call(
        "POST",
        "/api/tasks",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "title": "Via HTTP" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "Not Started");
    assert_eq!(body["priority"], serde_json::Value::Null);
    let task_id = body["id"].as_str().unwrap().to_string();

    // Invalid status value is a validation error (S12 test 18).
    let (status, _body) = client.call(
        "POST",
        &format!("/api/tasks/{task_id}/status"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "status": "Doing" })),
    );
    assert_eq!(status, 400);

    let (status, body) = client.call(
        "POST",
        &format!("/api/tasks/{task_id}/status"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "status": "In Progress" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "In Progress");

    // Discussion comment round-trips.
    let (status, _body) = client.call(
        "POST",
        &format!("/api/tasks/{task_id}/comments"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "text": "noted" })),
    );
    assert_eq!(status, 200);
    let (status, body) = client.call(
        "GET",
        &format!("/api/tasks/{task_id}/comments"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["comments"][0]["text"], "noted");

    // Project + list.
    let (status, body) = client.call(
        "POST",
        "/api/projects",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "name": "HTTP Project" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "Not Started");
    let (status, body) = client.call("GET", "/api/tasks?view=all", Some(&token), Some(&ws), None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["total"], 1);
}

// ---- WP11 (S13) HTTP surface ----

#[test]
fn http_documents_end_to_end() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
        provider: std::sync::Arc::new(intendant_core_domain::syncprov::SimulatedProvider::new()),
        runner: std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        signin_delivery: SignInDelivery::Dev,
    });
    std::thread::spawn(move || {
        let _ = serve_listener(app, listener);
    });
    let client = Client { port };
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com", "code": code })),
    );
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Team" })),
    );
    assert_eq!(status, 200, "{body}");
    let ws = body["id"].as_str().unwrap().to_string();

    // Create + read a document.
    let (status, body) = client.call(
        "POST",
        "/api/documents",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "name": "Via HTTP", "body_text": "hello documents" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["name"], "Via HTTP");
    let doc_id = body["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "GET",
        &format!("/api/documents/{doc_id}"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["document"]["body_text"], "hello documents");

    // Edit, comment at document level, history, export.
    let (status, body) = client.call(
        "POST",
        &format!("/api/documents/{doc_id}/edit"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "body_text": "edited body" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["body_text"], "edited body");
    let (status, body) = client.call(
        "POST",
        &format!("/api/documents/{doc_id}/comments"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "text": "a remark" })),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = client.call(
        "GET",
        &format!("/api/documents/{doc_id}/comments"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["comments"][0]["text"], "a remark");
    assert_eq!(body["comments"][0]["anchor"]["kind"], "document");
    let (status, body) = client.call(
        "GET",
        &format!("/api/documents/{doc_id}/history"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["versions"].as_array().unwrap().len(), 1);
    let (status, body) = client.call(
        "GET",
        &format!("/api/documents/{doc_id}/export"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["markdown"], "edited body");

    // Fork + list.
    let (status, body) = client.call(
        "POST",
        &format!("/api/documents/{doc_id}/fork"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "ordinal": 1 })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["forked_from"]["version"], 1);
    let (status, body) = client.call("GET", "/api/documents", Some(&token), Some(&ws), None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["documents"].as_array().unwrap().len(), 2);
}

// ---- WP12 (S11) HTTP surface ----

#[test]
fn http_messaging_end_to_end() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
        provider: std::sync::Arc::new(intendant_core_domain::syncprov::SimulatedProvider::new()),
        runner: std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        signin_delivery: SignInDelivery::Dev,
    });
    std::thread::spawn(move || {
        let _ = serve_listener(app, listener);
    });
    let client = Client { port };
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com", "code": code })),
    );
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Team" })),
    );
    assert_eq!(status, 200, "{body}");
    let ws = body["id"].as_str().unwrap().to_string();

    // Create a channel, post, reply in a thread, react, read.
    let (status, body) = client.call(
        "POST",
        "/api/messaging/channels",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "name": "general", "visibility": "team" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["kind"], "Channel");
    let space_id = body["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        &format!("/api/messaging/spaces/{space_id}/messages"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "text": "hello channel" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["text"], "hello channel");
    let message_id = body["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        &format!("/api/messaging/spaces/{space_id}/messages"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "text": "threaded reply", "thread_root": message_id })),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = client.call(
        "GET",
        &format!("/api/messaging/messages/{message_id}/thread"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["replies"].as_array().unwrap().len(), 1);
    let (status, body) = client.call(
        "POST",
        &format!("/api/messaging/messages/{message_id}/react"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "symbol": "👍" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["present"], true);
    let (status, body) = client.call(
        "GET",
        &format!("/api/messaging/spaces/{space_id}/messages"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["messages"].as_array().unwrap().len(), 2);
    assert_eq!(body["messages"][0]["reply_count"], 1);
    assert_eq!(body["messages"][0]["reactions"][0]["count"], 1);

    // Task from a message, edit, preference, read, archive.
    let (status, body) = client.call(
        "POST",
        &format!("/api/messaging/messages/{message_id}/task"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "title": "Follow up" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["title"], "Follow up");
    let (status, body) = client.call(
        "POST",
        &format!("/api/messaging/messages/{message_id}/edit"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "text": "hello channel, edited" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["text"], "hello channel, edited");
    assert!(body["edited_at"].is_number());
    let (status, body) = client.call(
        "POST",
        &format!("/api/messaging/spaces/{space_id}/preference"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "preference": "mentions_only" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["preference"], "MentionsOnly");
    let (status, body) = client.call(
        "POST",
        &format!("/api/messaging/spaces/{space_id}/read"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["read_position"], 2);
    let (status, body) = client.call(
        "GET",
        "/api/messaging/spaces",
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["spaces"][0]["unread_count"], 0);
    let (status, body) = client.call(
        "POST",
        &format!("/api/messaging/spaces/{space_id}/archive"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["archived"], true);
    let (status, _body) = client.call(
        "POST",
        &format!("/api/messaging/spaces/{space_id}/messages"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "text": "too late" })),
    );
    assert_eq!(status, 409);
    // Directory lists the team channel.
    let (status, body) = client.call(
        "GET",
        "/api/messaging/directory",
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["spaces"].as_array().unwrap().len(), 1);
}

// ---- WP13 (S15) HTTP surface ----

#[test]
fn http_databases_end_to_end() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
        provider: std::sync::Arc::new(intendant_core_domain::syncprov::SimulatedProvider::new()),
        runner: std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        signin_delivery: SignInDelivery::Dev,
    });
    std::thread::spawn(move || {
        let _ = serve_listener(app, listener);
    });
    let client = Client { port };
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com", "code": code })),
    );
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Team" })),
    );
    assert_eq!(status, 200, "{body}");
    let ws = body["id"].as_str().unwrap().to_string();

    // Create a Database on the schema registry.
    let (status, body) = client.call(
        "POST",
        "/api/databases",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "name": "CRM",
            "fields": [
                { "name": "name", "label": "Name", "type": "text" },
                { "name": "stage", "label": "Stage", "type": "select",
                  "options": [{ "value": "Demo", "label": "Demo" }, { "value": "Closed", "label": "Closed" }] },
                { "name": "revenue", "label": "Revenue", "type": "number" }
            ]
        })),
    );
    assert_eq!(status, 200, "{body}");
    let db = body["id"].as_str().unwrap().to_string();

    // The list endpoint (Stage 1.1, for the shell's Databases
    // pane) enumerates the workspace's Databases, this one
    // included.
    let (status, body) = client.call("GET", "/api/databases", Some(&token), Some(&ws), None);
    assert_eq!(status, 200, "{body}");
    let listed = body["databases"].as_array().unwrap();
    assert!(
        listed
            .iter()
            .any(|d| d["id"].as_str() == Some(db.as_str()) && d["name"] == "CRM"),
        "created database missing from the list: {body}"
    );

    // Read it back: fields projected, no rows yet.
    let (status, body) = client.call(
        "GET",
        &format!("/api/databases/{db}"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    let fields = body["fields"].as_array().unwrap();
    let field_id = |label: &str| {
        fields.iter().find(|f| f["label"] == label).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let name_field = field_id("Name");
    let stage_field = field_id("Stage");
    let revenue_field = field_id("Revenue");
    assert_eq!(body["rows"].as_array().unwrap().len(), 0);

    // Add a Row; edit a Cell; read the Table back.
    let (status, body) = client.call(
        "POST",
        &format!("/api/databases/{db}/rows"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "values": [
                { "field_id": name_field, "value": { "type": "Text", "value": "Acme" } },
                { "field_id": stage_field, "value": { "type": "Choice", "value": "Demo" } },
                { "field_id": revenue_field, "value": { "type": "Number", "value": 42.0 } }
            ]
        })),
    );
    assert_eq!(status, 200, "{body}");
    let row_id = body["id"].as_str().unwrap().to_string();
    assert_eq!(body["label"], "Acme");
    let (status, body) = client.call(
        "POST",
        &format!("/api/databases/rows/{row_id}/cells"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "field_id": revenue_field,
            "value": { "type": "Number", "value": 100.0 }
        })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["values"][&revenue_field]["value"], 100.0);
    // An invalid Cell value is refused over the wire.
    let (status, _body) = client.call(
        "POST",
        &format!("/api/databases/rows/{row_id}/cells"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "field_id": revenue_field,
            "value": { "type": "Text", "value": "not a number" }
        })),
    );
    assert_eq!(status, 400);
    // A saved query over the Database runs live.
    let (status, body) = client.call(
        "POST",
        "/api/database-queries",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "name": "All",
            "definition_text": "all rows",
            "sources": [{ "object_id": db, "filter": [] }]
        })),
    );
    assert_eq!(status, 200, "{body}");
    let query_id = body["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "GET",
        &format!("/api/database-queries/{query_id}/run"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["sources"][0]["rows"].as_array().unwrap().len(), 1);
    // Delete the Row: hard and immediate.
    let (status, _body) = client.call(
        "DELETE",
        &format!("/api/databases/rows/{row_id}"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200);
    let (status, body) = client.call(
        "GET",
        &format!("/api/databases/{db}"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["rows"].as_array().unwrap().len(), 0);
}

// ---- WP14/WP15 (S08/S10) HTTP surface ----

#[test]
fn http_m3_mail_end_to_end() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
        provider: std::sync::Arc::new(intendant_core_domain::syncprov::SimulatedProvider::new()),
        runner: std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        signin_delivery: SignInDelivery::Dev,
    });
    std::thread::spawn(move || {
        let _ = serve_listener(app, listener);
    });
    let client = Client { port };
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com", "code": code })),
    );
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Team" })),
    );
    assert_eq!(status, 200, "{body}");
    let ws = body["id"].as_str().unwrap().to_string();

    // Connect a mail account and run its backfill.
    let (status, body) = client.call(
        "POST",
        "/api/provider-connections",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "kind": "mail", "account": "owner@example.com",
            "scope": ["INBOX"], "credential_ref": "vault:mail"
        })),
    );
    assert_eq!(status, 200, "{body}");
    let connection_id = body["connection"]["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "GET",
        &format!("/api/provider-connections/{connection_id}/streams"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    let stream_id = body["streams"][0]["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        &format!("/api/streams/{stream_id}/backfill"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["stream"]["backfill_complete"], true);

    // Compose and send a draft; the sent thread appears.
    let (status, body) = client.call(
        "POST",
        "/api/mail/drafts",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "connection_id": connection_id, "to": ["client@x.com"],
            "subject": "Hello", "body": "over http"
        })),
    );
    assert_eq!(status, 200, "{body}");
    let draft_id = body["draft"]["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        &format!("/api/mail/drafts/{draft_id}/send"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["message"]["folder"], "Sent");
    let (status, body) = client.call("GET", "/api/mail/threads", Some(&token), Some(&ws), None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["threads"].as_array().unwrap().len(), 1);

    // The classification sensitivity round-trips.
    let (status, body) = client.call(
        "PUT",
        "/api/mail/classification-sensitivity",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "sensitivity": "aggressive" })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["sensitivity"], "aggressive");
    let (status, _body) = client.call("GET", "/api/mail/threads", None, Some(&ws), None);
    assert_eq!(status, 401);
}

// ---- WP16 (S17) HTTP surface ----

#[test]
fn http_m3_calendar_booking_end_to_end() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
        provider: std::sync::Arc::new(intendant_core_domain::syncprov::SimulatedProvider::new()),
        runner: std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        signin_delivery: SignInDelivery::Dev,
    });
    std::thread::spawn(move || {
        let _ = serve_listener(app, listener);
    });
    let client = Client { port };
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com", "code": code })),
    );
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Team" })),
    );
    assert_eq!(status, 200, "{body}");
    let ws = body["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/provider-connections",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "kind": "calendar", "account": "owner@example.com",
            "scope": ["CAL1"], "credential_ref": "vault:cal"
        })),
    );
    assert_eq!(status, 200, "{body}");
    let connection_id = body["connection"]["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/booking/links",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "connection_id": connection_id, "kind": "personal", "title": "Intro",
            "duration_minutes": 60, "window_start_minute": 540,
            "window_end_minute": 1020, "weekdays": [0, 1, 2, 3, 4, 5, 6]
        })),
    );
    assert_eq!(status, 200, "{body}");
    let link_id = body["link"]["item_id"].as_str().unwrap().to_string();
    // A Tuesday in the T0 week: 1_699_920_000_000 is a Tuesday.
    let day: i64 = 1_699_920_000_000;
    let (status, body) = client.call(
        "GET",
        &format!("/api/booking/links/{link_id}/slots?day={day}"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert!(!body["slots"].as_array().unwrap().is_empty());
    let (status, body) = client.call(
        "POST",
        &format!("/api/booking/links/{link_id}/book"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "start_ms": day + 600 * 60_000, "guest_name": "Grace",
            "guest_email": "grace@acme.com", "answers": {}
        })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["booking"]["event"]["title"], "Intro");
    // No CRM in this workspace: the association is flagged, and
    // the booking still stands.
    assert!(body["booking"]["association_flag"].is_string());
}

// ---- WP17 (S16) HTTP surface ----

#[test]
fn http_m3_crm_end_to_end() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
        provider: std::sync::Arc::new(intendant_core_domain::syncprov::SimulatedProvider::new()),
        runner: std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        signin_delivery: SignInDelivery::Dev,
    });
    std::thread::spawn(move || {
        let _ = serve_listener(app, listener);
    });
    let client = Client { port };
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com", "code": code })),
    );
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Team" })),
    );
    assert_eq!(status, 200, "{body}");
    let ws = body["id"].as_str().unwrap().to_string();
    let (status, body) = client.call("POST", "/api/crm/setup", Some(&token), Some(&ws), None);
    assert_eq!(status, 200, "{body}");
    let (status, body) = client.call(
        "POST",
        "/api/crm/companies",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "name": "Acme", "domain": "acme.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let company_id = body["company"]["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        &format!("/api/crm/companies/{company_id}/stage"),
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "stage": "Customer" })),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = client.call(
        "GET",
        &format!("/api/crm/companies/{company_id}"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["stage_label"], "Customer");
    let (status, body) = client.call(
        "POST",
        "/api/crm/pipelines",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "name": "Sales", "stages": ["New", "Won"] })),
    );
    assert_eq!(status, 200, "{body}");
    let pipeline_id = body["pipeline"]["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/crm/opportunities",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "name": "Deal", "pipeline_id": pipeline_id, "stage_id": "stage-1",
            "value_micros": 5000000000_i64, "currency": "USD",
            "company_id": company_id
        })),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = client.call(
        "GET",
        &format!("/api/crm/pipelines/{pipeline_id}/board"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["board"][0]["records"].as_array().unwrap().len(), 1);
}

// ---- WP18 (S25) HTTP surface ----

#[test]
fn http_m3_imports_end_to_end() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
        provider: std::sync::Arc::new(intendant_core_domain::syncprov::SimulatedProvider::new()),
        runner: std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        signin_delivery: SignInDelivery::Dev,
    });
    std::thread::spawn(move || {
        let _ = serve_listener(app, listener);
    });
    let client = Client { port };
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com", "code": code })),
    );
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Team" })),
    );
    assert_eq!(status, 200, "{body}");
    let ws = body["id"].as_str().unwrap().to_string();
    // A target database through the M2 surface.
    let (status, body) = client.call(
        "POST",
        "/api/databases",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "name": "Leads",
            "fields": [{ "name": "name", "label": "Name", "type": "text" }]
        })),
    );
    assert_eq!(status, 200, "{body}");
    let object_id = body["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "GET",
        &format!("/api/databases/{object_id}"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    let name_field = body["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "name")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, body) = client.call(
        "POST",
        "/api/imports/plans",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "source_kind": "json",
            "target": { "kind": "object", "id": object_id },
            "mapping": [{ "source_field": "name", "target": name_field }],
            "objects": [
                { "source_id": "L1", "fields": { "name": "Ann" } },
                { "source_id": "L2", "fields": { "name": "Bob" } }
            ],
            "duplicate_policy": "skip"
        })),
    );
    assert_eq!(status, 200, "{body}");
    let plan_id = body["plan"]["id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "GET",
        &format!("/api/imports/plans/{plan_id}/preview"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["preview"].as_array().unwrap().len(), 2);
    assert_eq!(body["preview"][0]["class"], "create");
    let (status, body) = client.call(
        "POST",
        &format!("/api/imports/plans/{plan_id}/execute"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["batch"]["state"], "completed");
    assert_eq!(body["batch"]["outcomes"][0]["outcome"], "created");
    let batch_id = body["batch"]["item_id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        &format!("/api/imports/batches/{batch_id}/undo"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["batch"]["state"], "undone");
}

// ---- WP19 (S28) HTTP surface ----

#[test]
fn http_m3_plans_and_export_end_to_end() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
        provider: std::sync::Arc::new(intendant_core_domain::syncprov::SimulatedProvider::new()),
        runner: std::sync::Arc::new(intendant_core_domain::agents::SimulatedRunner),
        signin_delivery: SignInDelivery::Dev,
    });
    std::thread::spawn(move || {
        let _ = serve_listener(app, listener);
    });
    let client = Client { port };
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com" })),
    );
    assert_eq!(status, 200, "{body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": "owner@example.com", "code": code })),
    );
    assert_eq!(status, 200, "{body}");
    let token = body["access_token"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Team" })),
    );
    assert_eq!(status, 200, "{body}");
    let ws = body["id"].as_str().unwrap().to_string();
    let (status, body) = client.call("GET", "/api/plans", Some(&token), Some(&ws), None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["plans"].as_array().unwrap().len(), 4);
    let (status, body) = client.call("GET", "/api/entitlements", Some(&token), Some(&ws), None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"]["plan"]["id"], "free");
    assert_eq!(body["status"]["ai_credits_per_seat_month"], 100);
    let (status, body) = client.call("POST", "/api/exports", Some(&token), Some(&ws), None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["export"]["state"], "completed");
    let export_id = body["export"]["item_id"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        &format!("/api/exports/{export_id}/verify"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["verified"], true);
    let (status, body) = client.call(
        "GET",
        &format!("/api/exports/{export_id}/download"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert!(body["artefact"]
        .as_str()
        .unwrap()
        .contains("intendant-workspace-export/1"));
}
