//! The published keymap (port of the React shell's keymap.ts).
//! The specification fixes the go-to set (eleven destinations,
//! reached by pressing g then one letter) and the inbox
//! bindings (E done, J/K next/previous), and establishes that
//! the keymap is fixed — there is no remapping. The letter
//! assignments below are this build's choice, recorded in the
//! divergence ledger as invented, and published here and in
//! the in-app reference (g then ?).
//!
//! Routing order, per the pass: overlays/modals first; then
//! text entry (shell sequences never fire while typing, except
//! Escape and the command summons); then the focused surface's
//! bindings; then shell-global bindings. Escape unwinds
//! sequence, overlay, modal, selection, in that order.

use wasm_bindgen::JsCast;

pub struct GoToDestination {
    pub letter: &'static str,
    pub label: &'static str,
    pub surface: &'static str,
    /// Optional surface argument (e.g. the inbox view to open).
    pub arg: Option<&'static str>,
}

pub const GO_TO: &[GoToDestination] = &[
    GoToDestination { letter: "h", label: "Home", surface: "inbox", arg: Some("default") },
    GoToDestination { letter: "n", label: "Notifications", surface: "inbox", arg: Some("default") },
    GoToDestination { letter: "a", label: "Agents", surface: "agents", arg: None },
    GoToDestination { letter: "e", label: "Email (Signal)", surface: "inbox", arg: Some("signal") },
    GoToDestination { letter: "s", label: "Sent", surface: "sent", arg: None },
    GoToDestination { letter: "f", label: "Files", surface: "files", arg: None },
    GoToDestination { letter: "d", label: "Documents", surface: "documents", arg: None },
    GoToDestination { letter: "t", label: "Tasks", surface: "tasks", arg: None },
    GoToDestination { letter: "c", label: "Calendar", surface: "calendar", arg: None },
    GoToDestination { letter: "l", label: "Channels", surface: "channels", arg: None },
    GoToDestination { letter: "u", label: "Customers", surface: "customers", arg: None },
];

pub fn go_to_for(letter: &str) -> Option<&'static GoToDestination> {
    GO_TO.iter().find(|d| d.letter == letter)
}

/// How long a g sequence waits for its letter, in milliseconds
/// (recorded shell value).
pub const GO_SEQUENCE_WINDOW_MS: f64 = 1000.0;

pub const SHELL_BINDINGS: &[(&str, &str)] = &[
    ("g then ?", "This keymap reference"),
    ("Ctrl/Cmd + K", "Command menu"),
    ("Ctrl/Cmd + \\", "Split: add a pane"),
    ("Ctrl/Cmd + Shift + W", "Close the focused pane"),
    ("Alt + ArrowLeft / ArrowRight", "Move pane focus"),
    ("Escape", "Unwind: sequence, overlay, modal, selection"),
];

pub const INBOX_BINDINGS: &[(&str, &str)] = &[
    ("j / k", "Next / previous entry"),
    ("e", "Mark done"),
    ("s", "Snooze until tomorrow"),
    ("Enter", "Open the entry's item"),
];

/// True when the event target is a text-entry context, where
/// shell sequences must not fire.
pub fn is_typing_target(target: Option<web_sys::EventTarget>) -> bool {
    let Some(target) = target else { return false };
    let Some(el) = target.dyn_ref::<web_sys::HtmlElement>() else {
        return false;
    };
    let tag = el.tag_name();
    tag == "INPUT" || tag == "TEXTAREA" || tag == "SELECT" || el.is_content_editable()
}
