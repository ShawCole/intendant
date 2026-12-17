//! WP31 acceptance at the HTTP level: deep-link resolution and
//! layout restore ride the server surface with the domain's
//! answers unchanged.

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
fn resolve_and_restore_over_http() {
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
    let token = sign_in(&client, "shell@example.com");
    let (status, body) = client.call(
        "POST",
        "/api/workspaces",
        Some(&token),
        None,
        Some(serde_json::json!({ "name": "Shell" })),
    );
    assert_eq!(status, 200, "workspace: {body}");
    let ws = body["id"].as_str().unwrap().to_string();

    // A task through its surface endpoint (the generic items
    // route was removed in Phase A); a task is an item, so the
    // link-resolution assertions below are unchanged.
    let (status, body) = client.call(
        "POST",
        "/api/tasks",
        Some(&token),
        Some(&ws),
        Some(serde_json::json!({ "title": "Linked" })),
    );
    assert_eq!(status, 200, "create item: {body}");
    let item_id = body["id"].as_str().unwrap().to_string();

    // A well-formed link to an openable item resolves open_item.
    let link = format!("intendant://w/{ws}/i/{item_id}");
    let (status, body) = client.call(
        "GET",
        &format!("/api/resolve?link={link}"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "resolve: {body}");
    assert_eq!(body["resolution"], "open_item");
    assert_eq!(body["title"], "Linked");

    // A link to a nonexistent item is indistinguishable.
    let dead = format!("intendant://w/{ws}/i/00000000000000000000000000000000");
    let (status, body) = client.call(
        "GET",
        &format!("/api/resolve?link={dead}"),
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "resolve dead: {body}");
    assert_eq!(body["resolution"], "indistinguishable");

    // A malformed link answers with the plain notice.
    let (status, body) = client.call(
        "GET",
        "/api/resolve?link=not-a-link",
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "resolve malformed: {body}");
    assert_eq!(body["resolution"], "malformed");
    assert!(body["notice"].as_str().unwrap().contains("Inbox"));

    // Restore with no saved layout is the first-run document.
    let (status, body) = client.call(
        "GET",
        "/api/layout/restore?device=desktop",
        Some(&token),
        Some(&ws),
        None,
    );
    assert_eq!(status, 200, "restore: {body}");
    assert_eq!(body["document"]["panes"][0]["surface"], "home");
}
