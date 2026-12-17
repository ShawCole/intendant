//! WP27 acceptance at the HTTP level: two independent sessions
//! converge live through the subscription endpoint, and presence
//! heartbeats ride the same server surface.

use intendant_core_domain::Domain;
use intendant_core_store::MemStore;
use intendant_server::{serve_listener, App, SignInDelivery};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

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

fn sign_in(client: &Client, email: &str) -> String {
    let (status, body) = client.call(
        "POST",
        "/api/auth/code",
        None,
        None,
        Some(serde_json::json!({ "email": email })),
    );
    assert_eq!(status, 200, "code request: {body}");
    let code = body["code"].as_str().unwrap().to_string();
    let (status, body) = client.call(
        "POST",
        "/api/auth/redeem",
        None,
        None,
        Some(serde_json::json!({ "email": email, "code": code })),
    );
    assert_eq!(status, 200, "redeem: {body}");
    body["access_token"].as_str().unwrap().to_string()
}

#[test]
fn two_sessions_converge_live_and_share_presence() {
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

    let token = sign_in(&client, "live@example.com");
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Live" })),
    );
    assert_eq!(status, 200, "workspace: {body}");
    let ws = body["id"].as_str().unwrap().to_string();

    // Session A polls from the start and drains setup events.
    let (status, body) = client.call(
        "GET",
        "/api/sync/poll?after=0&wait_ms=0",
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "poll: {body}");
    let checkpoint = body["next"].as_u64().unwrap();

    // Session B (same account, second connection) creates a
    // task through its surface endpoint (the generic items
    // route was removed in Phase A); a task is an item, so the
    // convergence assertions below are unchanged.
    let (status, body) = client.call(
        "POST",
        "/api/tasks",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "title": "Live Task" })),
    );
    assert_eq!(status, 200, "create item: {body}");
    let item_id = body["id"].as_str().unwrap_or("").to_string();

    // Session A's next poll carries the change, in order, and its
    // health reads current.
    let (status, body) = client.call(
        "GET",
        &format!("/api/sync/poll?after={checkpoint}&wait_ms=2000"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "live poll: {body}");
    let kinds: Vec<&str> = body["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["kind"].as_str())
        .collect();
    assert!(kinds.contains(&"item.created"), "events: {kinds:?}");
    assert_eq!(body["health"], "current");

    // Presence: a heartbeat on the item returns a roster holding
    // the caller; an unknown item is not found.
    let (status, body) = client.call(
        "POST",
        "/api/presence/heartbeat",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({
            "item_id": item_id,
            "surface": "task",
            "detail": {}
        })),
    );
    assert_eq!(status, 200, "heartbeat: {body}");
    assert_eq!(body["roster"].as_array().unwrap().len(), 1);
    let (status, _body) = client.call(
        "GET",
        "/api/presence?item_id=00000000000000000000000000000000",
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 404);
}
