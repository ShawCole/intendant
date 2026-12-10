//! The public protocol (specification pass S09): wire types for
//! the surface that in-product agents and external tooling call.
//!
//! M4 supersedes the M1 holder-access reading with the project
//! plan's scopes decision (Option C): a caller presents a
//! credential, the credential resolves to an actor and carries a
//! per-surface scope chosen at issue, and every operation is
//! evaluated first against that scope and then as that actor
//! under the ordinary permission rules — one authorisation path,
//! shared with the interface. The scope types live in the domain
//! (the scope is domain state, issued and revoked there); these
//! wire types carry the call and its envelope.
//!
//! Responses are envelopes: every call returns either a result
//! or a structured error whose class matches the domain's error
//! classes, so clients never parse prose.

pub mod views;

use serde::{Deserialize, Serialize};

/// One protocol call. `method` names an operation from the
/// vocabulary below; `params` is that operation's argument
/// object; `id` correlates the response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtocolRequest {
    pub id: String,
    pub method: String,
    /// The caller's credential (an access token). Holder access:
    /// the request is evaluated entirely as the credential's
    /// actor.
    pub credential: String,
    pub params: serde_json::Value,
}

/// The response envelope. Exactly one of `result` and `error` is
/// present.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtocolResponse {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ProtocolError>,
}

impl ProtocolResponse {
    pub fn ok(id: String, result: serde_json::Value) -> Self {
        ProtocolResponse {
            id,
            result: Some(result),
            error: None,
        }
    }
    pub fn err(id: String, error: ProtocolError) -> Self {
        ProtocolResponse {
            id,
            result: None,
            error: Some(error),
        }
    }
}

/// A structured protocol error. `class` is one of the domain's
/// error classes (validation, unauthorised, not_found,
/// unprocessable, reauth_required, rate_limited, conflict,
/// service_unavailable) so the classes agree across every
/// surface.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct ProtocolError {
    pub class: String,
    pub message: String,
}

impl ProtocolError {
    pub fn new(class: &str, message: &str) -> Self {
        ProtocolError {
            class: class.to_string(),
            message: message.to_string(),
        }
    }
}

/// The operation vocabulary, by surface. Names are stable wire
/// strings; renaming one is a protocol change.
pub mod methods {
    // Identity and session (S01).
    pub const SESSION_WHOAMI: &str = "session.whoami";
    pub const WORKSPACE_LIST: &str = "workspace.list";
    // Inbox (S05).
    pub const INBOX_LIST: &str = "inbox.list";
    pub const INBOX_COUNTS: &str = "inbox.counts";
    pub const INBOX_DONE: &str = "inbox.done";
    pub const INBOX_SNOOZE: &str = "inbox.snooze";
    pub const INBOX_REOPEN: &str = "inbox.reopen";
    // Items and properties (S02/S06/S07 substrate).
    pub const ITEM_GET: &str = "item.get";
    pub const ITEM_CREATE: &str = "item.create";
    pub const ITEM_SET_PROPERTY: &str = "item.set_property";
    // Search and commands (S04).
    pub const SEARCH_QUERY: &str = "search.query";
    pub const COMMAND_MENU: &str = "search.command_menu";
    // Files (S07).
    pub const FILE_LIST: &str = "file.list";
    pub const FILE_READ_TEXT: &str = "file.read_text";
    // Layout (S26 shell state).
    pub const LAYOUT_GET: &str = "layout.get";
    pub const LAYOUT_PUT: &str = "layout.put";
    // Tasks (S12) through the protocol.
    pub const TASK_LIST: &str = "task.list";
    pub const TASK_CREATE: &str = "task.create";
    pub const TASK_CREATE_BULK: &str = "task.create_bulk";
    pub const TASK_SET_STATUS: &str = "task.set_status";
    // Documents (S13).
    pub const DOCUMENT_GET: &str = "document.get";
    pub const DOCUMENT_EDIT: &str = "document.edit";
    // Messaging (S11).
    pub const MESSAGE_LIST: &str = "message.list";
    pub const MESSAGE_SEND: &str = "message.send";
    // Mail (S10): drafts, and the gated send.
    pub const MAIL_DRAFT_CREATE: &str = "mail.draft.create";
    pub const MAIL_SEND: &str = "mail.send";
    // Team Memory (S23).
    pub const MEMORY_QUERY: &str = "memory.query";
    pub const MEMORY_ASSERT: &str = "memory.assert";
    // Agent execution (S20).
    pub const AGENT_INVOKE: &str = "agent.invoke";
    pub const AGENT_SESSION_GET: &str = "agent.session.get";
}

/// Protocol-level caps from the pass, applied by servers before
/// domain evaluation: a channel read returns at most 100
/// messages and at most 16,000 characters of content, and a
/// calendar window spans at most 370 days with occurrence
/// expansion truncated at 200. The surfaces these caps bind land
/// in later milestones; the constants are part of the protocol
/// contract from this one.
pub mod caps {
    pub const CHANNEL_READ_MAX_MESSAGES: usize = 100;
    pub const CHANNEL_READ_MAX_CHARS: usize = 16_000;
    pub const CALENDAR_WINDOW_MAX_DAYS: i64 = 370;
    pub const CALENDAR_MAX_OCCURRENCES: usize = 200;
}

/// Truncate text to a character cap, on a character boundary,
/// marking truncation by shortening only (no ellipsis is added:
/// callers distinguish truncation by length, per the pass's
/// plainness about caps).
pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    text.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_round_trips() {
        let req = ProtocolRequest {
            id: "1".into(),
            method: methods::INBOX_LIST.into(),
            credential: "tok".into(),
            params: serde_json::json!({ "view": "default" }),
        };
        let text = serde_json::to_string(&req).unwrap();
        let back: ProtocolRequest = serde_json::from_str(&text).unwrap();
        assert_eq!(back.method, "inbox.list");
        let resp = ProtocolResponse::ok("1".into(), serde_json::json!({ "entries": [] }));
        let text = serde_json::to_string(&resp).unwrap();
        assert!(text.contains("\"result\""));
        assert!(!text.contains("\"error\""));
    }

    #[test]
    fn truncation_is_by_characters_not_bytes() {
        let text = "héllo wörld";
        assert_eq!(truncate_chars(text, 5), "héllo");
        assert_eq!(truncate_chars(text, 100), text);
    }
}
