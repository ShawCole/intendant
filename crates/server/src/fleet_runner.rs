//! The fleet-seat runner (Phase E, item 35): the first
//! real adapter behind the domain's RunnerPort. A
//! session's instruction goes to a seat endpoint — an
//! OrchestraOS seat bridge — which returns the plan;
//! the domain then executes that plan through the same
//! scope intersection and approval gates as any other
//! session, and the transcript witnesses every step.
//! The runner proposes; the witness layer disposes.
//!
//! Protocol (one round trip per invocation):
//!   POST {FLEET_RUNNER_URL}/plan
//!   { "instruction": "...", "workspace_id": "<hex>",
//!     "methods": [{ "name": "...", "surface": "...",
//!                   "mutating": bool }] }
//!   → 200 { "plan": [{ "method": "...", "params": {} }] }
//!   → or  { "plan_text": "DO method {json}\\n..." }
//!   → or  { "error": "..." }
//! plan_text is parsed by the same declared templates
//! as the simulated runner, so a seat may answer in
//! either form. FLEET_RUNNER_TOKEN, when set, is sent
//! as a bearer token.
//!
//! A seat that cannot be reached, times out (180s — a
//! seat may think), or answers badly fails the
//! invocation with the reason; no session is created
//! from a plan that never arrived.

use intendant_core_domain::agents::{
    plan_from_instruction, PlannedCall, RunnerPort, RunnerRequest,
};
use std::io::{BufRead, BufReader, Read, Write};

use crate::imap_provider::connect_with_read_timeout;

pub struct FleetSeatRunner {
    host: String,
    port: u16,
    tls: bool,
    base_path: String,
    token: Option<String>,
}

impl FleetSeatRunner {
    pub fn from_env() -> Result<FleetSeatRunner, String> {
        let url = std::env::var("FLEET_RUNNER_URL")
            .map_err(|_| "FLEET_RUNNER_URL is not set".to_string())?;
        let (tls, rest) = if let Some(rest) = url.strip_prefix("https://") {
            (true, rest)
        } else if let Some(rest) = url.strip_prefix("http://") {
            (false, rest)
        } else {
            return Err("FLEET_RUNNER_URL must start with http:// or https://".to_string());
        };
        let (hostport, path) = match rest.find('/') {
            Some(i) => (&rest[..i], rest[i..].to_string()),
            None => (rest, String::new()),
        };
        let (host, port) = match hostport.rfind(':') {
            Some(i) => (
                hostport[..i].to_string(),
                hostport[i + 1..]
                    .parse()
                    .map_err(|_| "bad port in FLEET_RUNNER_URL".to_string())?,
            ),
            None => (hostport.to_string(), if tls { 443 } else { 80 }),
        };
        Ok(FleetSeatRunner {
            host,
            port,
            tls,
            base_path: path.trim_end_matches('/').to_string(),
            token: std::env::var("FLEET_RUNNER_TOKEN")
                .ok()
                .filter(|v| !v.is_empty()),
        })
    }
}

impl RunnerPort for FleetSeatRunner {
    fn name(&self) -> &str {
        "fleet"
    }

    fn derive_plan(&self, request: &RunnerRequest) -> Result<Vec<PlannedCall>, String> {
        let body = serde_json::json!({
            "instruction": request.instruction,
            "workspace_id": request.workspace_id.to_hex(),
            "methods": request.methods.iter().map(|m| serde_json::json!({
                "name": m.name,
                "surface": m.surface,
                "mutating": m.mutating,
            })).collect::<Vec<_>>(),
        });
        let bytes = body.to_string().into_bytes();
        let mut stream = connect_with_read_timeout(&self.host, self.port, self.tls, 180)?;
        let mut head = format!(
            "POST {}/plan HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.base_path,
            self.host,
            bytes.len()
        );
        if let Some(token) = &self.token {
            head.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        head.push_str("\r\n");
        stream
            .write_all(head.as_bytes())
            .and_then(|_| stream.write_all(&bytes))
            .and_then(|_| stream.flush())
            .map_err(|e| format!("fleet runner write: {e}"))?;
        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader
            .read_line(&mut status_line)
            .map_err(|e| format!("fleet runner read: {e}"))?;
        let status: u16 = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| format!("fleet runner: bad status line: {status_line}"))?;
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
                let size =
                    usize::from_str_radix(size_line.trim().split(';').next().unwrap_or("0"), 16)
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
        if status != 200 {
            return Err(format!(
                "fleet runner: seat returned {status}: {}",
                String::from_utf8_lossy(&body_bytes)
                    .chars()
                    .take(200)
                    .collect::<String>()
            ));
        }
        let value: serde_json::Value = serde_json::from_slice(&body_bytes)
            .map_err(|e| format!("fleet runner: seat answered non-JSON: {e}"))?;
        if let Some(error) = value.get("error").and_then(|v| v.as_str()) {
            return Err(format!("fleet runner: seat declined: {error}"));
        }
        if let Some(text) = value.get("plan_text").and_then(|v| v.as_str()) {
            return Ok(plan_from_instruction(text));
        }
        let plan = value
            .get("plan")
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                "fleet runner: seat answered with neither plan nor plan_text".to_string()
            })?;
        let mut calls = Vec::new();
        for entry in plan {
            let method = entry
                .get("method")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "fleet runner: plan entry without a method".to_string())?;
            let params = entry
                .get("params")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            calls.push(PlannedCall {
                method: method.to_string(),
                params,
            });
        }
        Ok(calls)
    }
}
