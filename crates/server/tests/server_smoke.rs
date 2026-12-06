//! Server acceptance tests: the PostgreSQL store against the
//! real database (when DATABASE_URL is set), and the HTTP
//! transport end to end over a socket against the in-memory
//! store.

use intendant_core_domain::Domain;
use intendant_core_store::{BlobStore, MemStore, Store, WriteOp};
use intendant_server::{serve_listener, App, PgStore};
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
fn http_end_to_end_sign_in_workspace_inbox_layout() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = Arc::new(App {
        domain: Domain::with_defaults(MemStore::new()),
        dist: std::path::PathBuf::from("/nonexistent-dist"),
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

    // First-run layout opens the inbox.
    let (status, body) = client.call(
        "GET",
        "/api/layout?class=desktop",
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["document"]["panes"][0]["surface"], "inbox");

    // Create an item; the inbox starts empty; search finds it.
    let (status, body) = client.call(
        "POST",
        "/api/items",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "item_type": "Task", "title": "Write the report" })),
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
