//! The application shell (port of the React shell's App.tsx):
//! sign-in, the pane shell with swap-by-default navigation,
//! drag-to-split, the keyboard contract, the surface pane
//! beside the rail, and the pane bodies' dispatch.
//!
//! Navigation is provided to panes by context as a Nav value;
//! the session likewise. Panes never touch layout state
//! directly — every open goes through the shell's three paths
//! (swap, deliberate pane, drag-split), as in the React shell.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use intendant_core_protocol::views::{InboxCountsView, WorkspaceCreatedView};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;

use crate::api::{self, LayoutDocument, PaneState, Session};
use crate::components::CreateAffordance;
use crate::icons::Icon as IconGlyph;
use crate::panes::*;
use crate::agents::{AgentsPane, ApprovalsPane, FloorPane, RoutinesPane, SessionPane};
use crate::shell::{
    CreateMenuModal, CreateType, IconRail, RailItem, SidebarGroup, SidebarGroups, SidebarListItem,
    TopBar, WorkspaceSwitcher,
};

pub const DEVICE_CLASS: &str = "desktop";
const MAX_PANES: usize = 6;

// Drag-to-split commitment distance (Stage 1.2, ledger 224):
// a press that travels less than this is a click or a text
// selection, never a drag — no ghost, no drop zone, no split.
const DRAG_SPLIT_THRESHOLD_PX: f64 = 8.0;

/// The navigation paths the shell offers its panes.
#[derive(Clone)]
pub struct Nav {
    /// Swap-by-default open (replaces the focused pane).
    pub open: Arc<dyn Fn(PaneState) + Send + Sync>,
    /// A navigation open: modifier-click is the deliberate pane
    /// open; a plain click swaps.
    pub open_from_nav: Arc<dyn Fn(PaneState, Option<leptos::ev::MouseEvent>) + Send + Sync>,
    /// Right-click: offer the pane choice as a menu.
    pub open_context: Arc<dyn Fn(PaneState, leptos::ev::MouseEvent) + Send + Sync>,
    /// Press-and-drag a page source toward a split.
    pub begin_drag: Arc<dyn Fn(PaneState, String, leptos::ev::PointerEvent) + Send + Sync>,
    /// The inbox changed; refresh the shell's counts.
    pub inbox_changed: Arc<dyn Fn() + Send + Sync>,
}

// The shell's surface set, in rail order. The rail shows the
// icons (with name tooltips); the pane beside it shows the
// selected surface's own structure — never this list again
// (Stage 1.1: the two menus must not mirror one another).
pub struct ShellSurface {
    pub surface: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub arg: Option<&'static str>,
}

pub const SHELL_SURFACES: &[ShellSurface] = &[
    ShellSurface { surface: "home", label: "Home", icon: "home", arg: None },
    ShellSurface { surface: "inbox", label: "Inbox", icon: "inbox", arg: Some("default") },
    ShellSurface { surface: "approvals", label: "Approvals", icon: "check", arg: None },
    ShellSurface { surface: "agents", label: "Agents", icon: "spark", arg: None },
    ShellSurface { surface: "routines", label: "Automations", icon: "clock", arg: None },
    ShellSurface { surface: "tasks", label: "Tasks", icon: "tasks", arg: None },
    ShellSurface { surface: "messages", label: "Messages", icon: "chat", arg: None },
    ShellSurface { surface: "mail", label: "Mail", icon: "mail", arg: None },
    ShellSurface { surface: "calendar", label: "Calendar", icon: "calendar", arg: None },
    ShellSurface { surface: "crm", label: "CRM", icon: "building", arg: None },
    ShellSurface { surface: "databases", label: "Databases", icon: "database", arg: None },
    ShellSurface { surface: "documents", label: "Documents", icon: "document", arg: None },
    ShellSurface { surface: "files", label: "Files", icon: "folder", arg: None },
    ShellSurface { surface: "settings", label: "Settings", icon: "sliders", arg: None },
];

// The create menu's types in the live shell: the subset of
// the evidenced type set whose creation lives on a surface
// this build has. Picking a type opens that surface, where
// its own creation flow runs (recorded divergence).
fn shell_create_types() -> Vec<CreateType> {
    [
        ("document", "Document", "A collaborative document with history and comments.", "document"),
        ("database", "Database", "A structured set of records with fields you define, shown in tables and boards.", "database"),
        ("task", "Task", "A unit of work with a status, a priority, and an owner.", "tasks"),
        ("channel", "Channel", "A shared conversation space for a team or a topic.", "chat"),
        ("email", "Email", "A new message in the shared inbox.", "mail"),
        ("folder", "Folder", "A container that groups files and documents.", "folder"),
    ]
    .iter()
    .map(|(id, name, description, icon)| CreateType {
        id: id.to_string(),
        name: name.to_string(),
        description: description.to_string(),
        icon,
    })
    .collect()
}

fn create_surface(id: &str) -> Option<PaneState> {
    let surface = match id {
        "document" => "documents",
        "database" => "databases",
        "task" => "tasks",
        "channel" => "messages",
        "email" => "mail",
        "folder" => "files",
        _ => return None,
    };
    Some(PaneState::surface(surface))
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn stored_theme_pref() -> String {
    local_storage()
        .and_then(|s| s.get_item("intendant.theme").ok().flatten())
        .filter(|v| v == "light" || v == "dark")
        .unwrap_or_else(|| "device".to_string())
}

/* ------------------------------------------------ app root */

#[component]
pub fn App() -> impl IntoView {
    let (session, set_session) = signal(api::load_session());
    let (pref, set_pref) = signal(stored_theme_pref());
    let (system_dark, set_system_dark) = signal(
        web_sys::window()
            .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
            .map(|mq| mq.matches())
            .unwrap_or(false),
    );

    // Follow the device scheme while the preference is "device".
    {
        let alive = Arc::new(AtomicBool::new(true));
        let alive_handler = alive.clone();
        Effect::new(move |_| {
            let alive_handler = alive_handler.clone();
            let Some(window) = web_sys::window() else { return };
            let Ok(Some(mq)) = window.match_media("(prefers-color-scheme: dark)") else {
                return;
            };
            let mq_ref = mq.clone();
            let handler = Closure::wrap(Box::new(move |_: web_sys::Event| {
                if !alive_handler.load(Ordering::Relaxed) {
                    return;
                }
                set_system_dark.set(mq_ref.matches());
            }) as Box<dyn FnMut(web_sys::Event)>);
            let _ = mq.add_event_listener_with_callback(
                "change",
                handler.as_ref().unchecked_ref(),
            );
            handler.forget();
        });
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }

    let theme: Signal<String> = Signal::derive(move || {
        let p = pref.get();
        if p == "device" {
            if system_dark.get() {
                "dark".to_string()
            } else {
                "light".to_string()
            }
        } else {
            p
        }
    });

    let choose_theme = Callback::new(move |choice: String| {
        if let Some(store) = local_storage() {
            let _ = store.set_item("intendant.theme", &choice);
        }
        set_pref.set(choice);
    });

    let on_signed_in = Callback::new(move |s: Session| {
        api::save_session(Some(&s));
        set_session.set(Some(s));
    });

    let on_sign_out = Callback::new(move |_: ()| {
        api::save_session(None);
        if let Some(store) = local_storage() {
            let _ = store.remove_item("intendant.theme");
        }
        set_session.set(None);
    });

    view! {
        <div class="app" data-theme=move || theme.get()>
            {move || {
                match session.get() {
                    Some(s) if !s.workspace_id.is_empty() => {
                        view! {
                            <Shell
                                session=s
                                theme=theme
                                pref=pref
                                choose_theme=choose_theme
                                on_sign_out=on_sign_out
                            />
                        }
                            .into_any()
                    }
                    current => {
                        view! {
                            <SignIn existing=current on_signed_in=on_signed_in />
                        }
                            .into_any()
                    }
                }
            }}
        </div>
    }
}

/* ------------------------------------------------ sign-in */

#[component]
fn SignIn(existing: Option<Session>, on_signed_in: Callback<Session>) -> impl IntoView {
    let (email, set_email) = signal(String::new());
    let (code, set_code) = signal(String::new());
    let (dev_code, set_dev_code) = signal(Option::<String>::None);
    let (workspace_name, set_workspace_name) = signal(String::new());
    let (token, set_token) = signal(existing.map(|s| s.access_token));
    let (ws_list, set_ws_list) = signal(Option::<Vec<WorkspaceCreatedView>>::None);
    let (error, set_error) = signal(Option::<String>::None);
    // Async completions must not write this component's signals
    // after it unmounts (a successful sign-in replaces it with
    // the shell): a write to a disposed signal traps the wasm
    // runtime. Same discipline as the shell's listeners.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let alive_code = alive.clone();
    let alive_redeem = alive.clone();
    let alive_create = alive.clone();

    let request_code = Arc::new(move |_| {
        set_error.set(None);
        let email_now = email.get_untracked();
        let alive = alive_code.clone();
        spawn_local(async move {
            let result = api::request_code(&email_now).await;
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            match result {
                // The development delivery mode returns the
                // code in the response; delivered modes leave
                // it empty and the code entry below is used.
                Ok(result) => set_dev_code.set(result.code),
                Err(e) => set_error.set(Some(e.message)),
            }
        });
    });
    let redeem = Arc::new(move |_| {
        set_error.set(None);
        let email_now = email.get_untracked();
        let code_now = code.get_untracked();
        let alive = alive_redeem.clone();
        spawn_local(async move {
            let result = api::redeem_code(&email_now, &code_now).await;
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            match result {
                Ok(result) => {
                    let provisional = Session {
                        access_token: result.access_token.clone(),
                        workspace_id: String::new(),
                    };
                    set_token.set(Some(result.access_token));
                    let alive = alive.clone();
                    spawn_local(async move {
                        let list = api::list_workspaces(&provisional)
                            .await
                            .map(|l| l.workspaces)
                            .unwrap_or_default();
                        if alive.load(Ordering::Relaxed) {
                            set_ws_list.set(Some(list));
                        }
                    });
                }
                Err(e) => set_error.set(Some(e.message)),
            }
        });
    });
    let create_workspace = Arc::new(move || {
        let Some(tok) = token.get_untracked() else { return };
        set_error.set(None);
        let name = {
            let n = workspace_name.get_untracked();
            if n.is_empty() {
                "My Workspace".to_string()
            } else {
                n
            }
        };
        let alive = alive_create.clone();
        spawn_local(async move {
            let provisional = Session {
                access_token: tok.clone(),
                workspace_id: String::new(),
            };
            let result = api::create_workspace(&provisional, &name).await;
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            match result {
                Ok(ws) => {
                    // The shell's workspace switcher shows the
                    // name the member chose; the session record
                    // carries only the id, so the name is kept
                    // alongside it on this device.
                    if let Some(store) = local_storage() {
                        let _ = store.set_item("intendant.workspaceName", &ws.name);
                    }
                    on_signed_in.run(Session {
                        access_token: tok,
                        workspace_id: ws.id,
                    });
                }
                Err(e) => set_error.set(Some(e.message)),
            }
        });
    });

    view! {
        <div class="signin">
            <h1>Intendant</h1>
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            {move || {
                if token.get().is_none() {
                    view! {
                        <>
                            <label>
                                Email
                                <input
                                    type="email"
                                    prop:value=move || email.get()
                                    on:input=move |ev| set_email.set(event_target_value(&ev))
                                />
                            </label>
                            <crate::components::PrimaryButton on_click={
                                let rc = request_code.clone();
                                Callback::new(move |_| rc(()))
                            }>{"Send sign-in code"}</crate::components::PrimaryButton>
                            {move || {
                                dev_code.get().map(|code| {
                                    view! {
                                        <p class="notice">
                                            "Development build: your code is "
                                            <strong>{code}</strong>
                                            " (a production deployment mails it instead)."
                                        </p>
                                    }
                                })
                            }}
                            <label>
                                Code
                                <input
                                    prop:value=move || code.get()
                                    on:input=move |ev| set_code.set(event_target_value(&ev))
                                />
                            </label>
                            <crate::components::PrimaryButton on_click={
                                let rc = redeem.clone();
                                Callback::new(move |_| rc(()))
                            }>
                                Sign in
                            </crate::components::PrimaryButton>
                        </>
                    }
                        .into_any()
                } else {
                    let create = create_workspace.clone();
                    let create_button = create_workspace.clone();
                    view! {
                        <>
                            {move || {
                                match ws_list.get() {
                                    None => {
                                        view! { <p class="notice">Signed in.</p> }
                                            .into_any()
                                    }
                                    Some(list) if !list.is_empty() => {
                                        let tok_now = token.get().unwrap_or_default();
                                        view! {
                                            <>
                                                <p class="notice">
                                                    {"Signed in. Choose your workspace:"}
                                                </p>
                                                {list
                                                    .into_iter()
                                                    .map(|ws| {
                                                        let id = ws.id.clone();
                                                        let name = ws.name.clone();
                                                        let tok_btn = tok_now.clone();
                                                        view! {
                                                            <button
                                                                class="ws-option"
                                                                on:click=move |_| {
                                                                    if let Some(store) =
                                                                        local_storage()
                                                                    {
                                                                        let _ = store.set_item(
                                                                            "intendant.workspaceName",
                                                                            &name,
                                                                        );
                                                                    }
                                                                    on_signed_in.run(Session {
                                                                        access_token: tok_btn
                                                                            .clone(),
                                                                        workspace_id: id.clone(),
                                                                    });
                                                                }
                                                            >
                                                                {ws.name.clone()}
                                                            </button>
                                                        }
                                                    })
                                                    .collect::<Vec<_>>()}
                                                <p class="ws-divider">
                                                    {"or create a new one:"}
                                                </p>
                                            </>
                                        }
                                            .into_any()
                                    }
                                    Some(_) => {
                                        view! {
                                            <p class="notice">
                                                {"Signed in. Create your first workspace:"}
                                            </p>
                                        }
                                            .into_any()
                                    }
                                }
                            }}
                            <label>
                                Workspace name
                                <input
                                    prop:value=move || workspace_name.get()
                                    on:input=move |ev| {
                                        set_workspace_name.set(event_target_value(&ev))
                                    }
                                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                                        if ev.key() == "Enter" {
                                            create();
                                        }
                                    }
                                />
                            </label>
                            <crate::components::PrimaryButton on_click=Callback::new(
                                move |_| create_button(),
                            )>Create workspace</crate::components::PrimaryButton>
                        </>
                    }
                        .into_any()
                }
            }}
        </div>
    }
}

/* ------------------------------------------------ shell */

#[derive(Clone)]
struct CtxMenu {
    x: i32,
    y: i32,
    pane: PaneState,
}

#[derive(Clone)]
struct DragGhost {
    label: String,
    x: f64,
    y: f64,
    armed: bool,
    left_armed: bool,
}

#[derive(Clone, PartialEq)]
enum DragKind {
    Page,
    Header,
}

#[derive(Clone)]
struct DragState {
    pane: PaneState,
    label: String,
    kind: DragKind,
    source_index: Option<usize>,
    start_x: f64,
    start_y: f64,
    active: bool,
}

fn count_for(counts: &InboxCountsView, view_id: &str) -> usize {
    match view_id {
        "default" => counts.default,
        "signal" => counts.signal,
        "noise" => counts.noise,
        "snoozed" => counts.snoozed,
        "done" => counts.done,
        _ => 0,
    }
}

thread_local! {
    /// The layout-save debounce: the pending timer and its
    /// closure. Thread-local because the debounce is a
    /// main-thread browser concern, while the persist handler
    /// itself is shared as a Send + Sync value.
    static LAYOUT_SAVE_TIMER: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    static LAYOUT_SAVE_CLOSURE: std::cell::RefCell<Option<Closure<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
}

#[component]
fn Shell(
    session: Session,
    theme: Signal<String>,
    pref: ReadSignal<String>,
    choose_theme: Callback<String>,
    on_sign_out: Callback<()>,
) -> impl IntoView {
    let (layout, set_layout) = signal(Option::<LayoutDocument>::None);
    let (counts, set_counts) = signal(Option::<InboxCountsView>::None);
    let (overlay, set_overlay) = signal("none");
    let (create_open, set_create_open) = signal(false);
    let (notice, set_notice) = signal(Option::<String>::None);
    let (ctx_menu, set_ctx_menu) = signal(Option::<CtxMenu>::None);
    let (drag_split, set_drag_split) = signal(Option::<DragGhost>::None);
    let (drag_state, set_drag_state) = signal(Option::<DragState>::None);
    let panes_ref = NodeRef::<leptos::html::Main>::new();
    let g_pending = Arc::new(AtomicU64::new(0));
    let suppress_open = Arc::new(AtomicBool::new(false));

    let persist: Arc<dyn Fn(LayoutDocument) + Send + Sync> = {
        let session = session.clone();
        Arc::new(move |next: LayoutDocument| {
            set_layout.set(Some(next.clone()));
            let Some(window) = web_sys::window() else { return };
            LAYOUT_SAVE_TIMER.with(|t| window.clear_timeout_with_handle(t.get()));
            let session_c = session.clone();
            let doc = next.clone();
            let cb = Closure::wrap(Box::new(move || {
                let session_c = session_c.clone();
                let doc = doc.clone();
                spawn_local(async move {
                    if api::put_layout(&session_c, DEVICE_CLASS, &doc).await.is_err() {
                        set_notice.set(Some(
                            "Layout could not be saved; your arrangement is kept on screen."
                                .to_string(),
                        ));
                    }
                });
            }) as Box<dyn FnMut()>);
            if let Ok(id) = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                250,
            ) {
                LAYOUT_SAVE_TIMER.with(|t| t.set(id));
            }
            LAYOUT_SAVE_CLOSURE.with(|slot| *slot.borrow_mut() = Some(cb));
        })
    };

    let refresh_counts: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        Arc::new(move || {
            let session = session.clone();
            spawn_local(async move {
                if let Ok(c) = api::inbox_counts(&session).await {
                    set_counts.set(Some(c));
                }
                // Counts are an indicator; a failure leaves the
                // last values.
            });
        })
    };

    // Swap-by-default navigation (ledger 215): an ordinary open
    // replaces the focused pane's content. One item, one pane:
    // an item that is already open is focused instead.
    let open_surface: Arc<dyn Fn(PaneState) + Send + Sync> = {
        let persist = persist.clone();
        let suppress_open = suppress_open.clone();
        Arc::new(move |pane: PaneState| {
            if suppress_open.load(Ordering::Relaxed) {
                return;
            }
            let Some(current_layout) = layout.get_untracked() else { return };
            if let Some(item_id) = &pane.item_id {
                if let Some(existing) =
                    current_layout.panes.iter().position(|p| p.item_id.as_ref() == Some(item_id))
                {
                    if existing != current_layout.focused {
                        let mut next = current_layout.clone();
                        next.focused = existing;
                        persist(next);
                    }
                    return;
                }
            }
            let current = &current_layout.panes[current_layout.focused];
            if current.surface == pane.surface
                && current.arg == pane.arg
                && current.item_id == pane.item_id
            {
                return; // Already showing exactly this.
            }
            let mut next = current_layout.clone();
            next.panes[next.focused] = pane;
            persist(next);
        })
    };

    // The deliberate pane path: modifier-click, the context
    // menu's "Open in new pane", and the Mod+\ split. Only here
    // may the pane count grow — and only here can the pane-limit
    // notice appear.
    let open_surface_in_pane: Arc<dyn Fn(PaneState) + Send + Sync> = {
        let persist = persist.clone();
        Arc::new(move |pane: PaneState| {
            let Some(current_layout) = layout.get_untracked() else { return };
            if let Some(item_id) = &pane.item_id {
                if let Some(existing) =
                    current_layout.panes.iter().position(|p| p.item_id.as_ref() == Some(item_id))
                {
                    let mut next = current_layout.clone();
                    next.focused = existing;
                    persist(next);
                    return;
                }
            }
            let mut next = current_layout.clone();
            if next.panes.len() >= MAX_PANES {
                // Replace the least-recently-used pane (the first
                // unfocused one) and tell the member.
                let replace_at = next
                    .panes
                    .iter()
                    .enumerate()
                    .find(|(i, _)| *i != next.focused)
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                next.panes[replace_at] = pane;
                next.focused = replace_at;
                persist(next);
                set_notice.set(Some(
                    "Pane limit reached; the least recently used pane was replaced.".to_string(),
                ));
                return;
            }
            next.panes.push(pane);
            next.focused = next.panes.len() - 1;
            persist(next);
        })
    };

    let open_from_nav: Arc<dyn Fn(PaneState, Option<leptos::ev::MouseEvent>) + Send + Sync> = {
        let open_surface = open_surface.clone();
        let open_surface_in_pane = open_surface_in_pane.clone();
        let suppress_open = suppress_open.clone();
        Arc::new(move |pane: PaneState, ev: Option<leptos::ev::MouseEvent>| {
            if suppress_open.load(Ordering::Relaxed) {
                return;
            }
            let modified = ev.map(|e| e.meta_key() || e.ctrl_key()).unwrap_or(false);
            if modified {
                open_surface_in_pane(pane);
            } else {
                open_surface(pane);
            }
        })
    };

    let open_context: Arc<dyn Fn(PaneState, leptos::ev::MouseEvent) + Send + Sync> = Arc::new(
        move |pane: PaneState, ev: leptos::ev::MouseEvent| {
            ev.prevent_default();
            set_ctx_menu.set(Some(CtxMenu {
                x: ev.client_x(),
                y: ev.client_y(),
                pane,
            }));
        },
    );

    let close_pane: Arc<dyn Fn(usize) + Send + Sync> = {
        let persist = persist.clone();
        Arc::new(move |index: usize| {
            let Some(current_layout) = layout.get_untracked() else { return };
            if current_layout.panes.len() <= 1 {
                return;
            }
            let mut next = current_layout.clone();
            next.panes.remove(index);
            next.focused = next.focused.min(next.panes.len() - 1);
            persist(next);
        })
    };

    // -------------------------------------------------------------
    // Drag-to-split (Stage 1.2; ledger 224): the primary
    // deliberate pane open. Drag-created splits are two-up by
    // construction; dragging the right pane's header back onto
    // the left pane collapses the pair.
    // -------------------------------------------------------------
    let open_drag_split: Arc<dyn Fn(PaneState) + Send + Sync> = {
        let persist = persist.clone();
        Arc::new(move |pane: PaneState| {
            let Some(current_layout) = layout.get_untracked() else { return };
            if let Some(item_id) = &pane.item_id {
                if let Some(existing) =
                    current_layout.panes.iter().position(|p| p.item_id.as_ref() == Some(item_id))
                {
                    if existing != current_layout.focused {
                        let mut next = current_layout.clone();
                        next.focused = existing;
                        persist(next);
                    }
                    return;
                }
            }
            if current_layout.panes.len() == 1 {
                let mut next = current_layout.clone();
                next.panes.push(pane);
                next.focused = 1;
                persist(next);
                return;
            }
            // The two-up cap: the drop replaces the rightmost pane.
            let right = current_layout.panes.len() - 1;
            let current = &current_layout.panes[right];
            if current.surface == pane.surface
                && current.arg == pane.arg
                && current.item_id == pane.item_id
            {
                if current_layout.focused != right {
                    let mut next = current_layout.clone();
                    next.focused = right;
                    persist(next);
                }
                return;
            }
            let mut next = current_layout.clone();
            next.panes[right] = pane;
            next.focused = right;
            persist(next);
        })
    };

    let begin_drag_split: Arc<
        dyn Fn(PaneState, String, DragKind, Option<usize>, leptos::ev::PointerEvent) + Send + Sync,
    > = Arc::new(
        move |pane: PaneState,
              label: String,
              kind: DragKind,
              source_index: Option<usize>,
              ev: leptos::ev::PointerEvent| {
            if ev.pointer_type() == "mouse" && ev.button() != 0 {
                return;
            }
            if let Some(target) = ev.target() {
                if let Ok(el) = target.dyn_into::<web_sys::Element>() {
                    if el
                        .closest("input, textarea, select, [contenteditable]")
                        .ok()
                        .flatten()
                        .is_some()
                    {
                        return;
                    }
                }
            }
            set_drag_state.set(Some(DragState {
                pane,
                label,
                kind,
                source_index,
                start_x: ev.client_x() as f64,
                start_y: ev.client_y() as f64,
                active: false,
            }));
        },
    );

    let begin_page_drag: Arc<dyn Fn(PaneState, String, leptos::ev::PointerEvent) + Send + Sync> = {
        let begin_drag_split = begin_drag_split.clone();
        Arc::new(move |pane: PaneState, label: String, ev: leptos::ev::PointerEvent| {
            begin_drag_split(pane, label, DragKind::Page, None, ev);
        })
    };

    let nav = Nav {
        open: open_surface.clone(),
        open_from_nav: open_from_nav.clone(),
        open_context: open_context.clone(),
        begin_drag: begin_page_drag.clone(),
        inbox_changed: refresh_counts.clone(),
    };
    provide_context(session.clone());

    // Initial load: pump the inbox, restore the layout, refresh
    // counts. A 401 ends the session.
    {
        let session_load = session.clone();
        let refresh_counts = refresh_counts.clone();
        let alive = Arc::new(AtomicBool::new(true));
        let alive_load = alive.clone();
        Effect::new(move |_| {
            let session = session_load.clone();
            let refresh_counts = refresh_counts.clone();
            let alive = alive_load.clone();
            spawn_local(async move {
                let outcome: Result<LayoutDocument, api::ApiError> = async {
                    api::pump_inbox(&session).await?;
                    let (document, _) = api::get_layout(&session, DEVICE_CLASS).await?;
                    Ok(document)
                }
                .await;
                if !alive.load(Ordering::Relaxed) {
                    return;
                }
                match outcome {
                    Ok(document) => {
                        set_layout.set(Some(document));
                        refresh_counts();
                    }
                    Err(e) => {
                        if e.status == 401 {
                            set_notice.set(Some(
                                "Session expired — sign in again.".to_string(),
                            ));
                            on_sign_out.run(());
                        } else {
                            set_notice.set(Some("Could not load the shell state.".to_string()));
                        }
                    }
                }
            });
        });
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }

    // Window pointer tracking for drag-to-split: one listener
    // set for the shell's life, consulting the drag state.
    {
        let alive = Arc::new(AtomicBool::new(true));
        let zone_at = {
            let panes_ref = panes_ref;
            Arc::new(move |x: f64, y: f64| -> Option<bool> {
                // Some(true) = right half, Some(false) = left.
                let main = panes_ref.get()?;
                let rect = main.unchecked_ref::<web_sys::Element>().get_bounding_client_rect();
                if x < rect.left() || x > rect.right() || y < rect.top() || y > rect.bottom() {
                    return None;
                }
                Some(x >= rect.left() + rect.width() / 2.0)
            })
        };
        let finish: Arc<dyn Fn(bool, Option<(f64, f64)>) + Send + Sync> = {
            let open_drag_split = open_drag_split.clone();
            let close_pane = close_pane.clone();
            let suppress_open = suppress_open.clone();
            let zone_at = zone_at.clone();
            Arc::new(move |drop: bool, at: Option<(f64, f64)>| {
                let Some(state) = drag_state.get_untracked() else { return };
                if state.active && drop {
                    if let Some((x, y)) = at {
                        match zone_at(x, y) {
                            Some(true) if state.kind == DragKind::Page => {
                                open_drag_split(state.pane.clone());
                            }
                            Some(false) if state.kind == DragKind::Header => {
                                let two = layout
                                    .get_untracked()
                                    .map(|l| l.panes.len() == 2)
                                    .unwrap_or(false);
                                if two && state.source_index == Some(1) {
                                    // The right pane's header dragged
                                    // back onto the left pane:
                                    // collapse the pair.
                                    close_pane(1);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                if state.active {
                    // The source's trailing click belongs to the
                    // drag, not to navigation; release the guard
                    // after it.
                    let suppress_open = suppress_open.clone();
                    let cb = Closure::wrap(Box::new(move || {
                        suppress_open.store(false, Ordering::Relaxed);
                    }) as Box<dyn FnMut()>);
                    if let Some(window) = web_sys::window() {
                        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                            cb.as_ref().unchecked_ref(),
                            0,
                        );
                    }
                    cb.forget();
                }
                set_drag_split.set(None);
                set_drag_state.set(None);
            })
        };
        let zone_move = zone_at.clone();
        let finish_up = finish.clone();
        let finish_cancel = finish.clone();
        let suppress_move = suppress_open.clone();
        let alive_fx = alive.clone();
        Effect::new(move |_| {
            let suppress_move = suppress_move.clone();
            let zone_move = zone_move.clone();
            let finish_up = finish_up.clone();
            let finish_cancel = finish_cancel.clone();
            let alive_move = alive_fx.clone();
            let alive_up = alive_fx.clone();
            let alive_cancel = alive_fx.clone();
            let Some(window) = web_sys::window() else { return };
            let on_move = Closure::wrap(Box::new(move |ev: web_sys::PointerEvent| {
                if !alive_move.load(Ordering::Relaxed) {
                    return;
                }
                let Some(mut state) = drag_state.get_untracked() else { return };
                let (x, y) = (ev.client_x() as f64, ev.client_y() as f64);
                if !state.active {
                    if ((x - state.start_x).powi(2) + (y - state.start_y).powi(2)).sqrt()
                        < DRAG_SPLIT_THRESHOLD_PX
                    {
                        return;
                    }
                    state.active = true;
                    suppress_move.store(true, Ordering::Relaxed);
                    set_drag_state.set(Some(state.clone()));
                }
                let zone = zone_move(x, y);
                set_drag_split.set(Some(DragGhost {
                    label: state.label.clone(),
                    x,
                    y,
                    armed: zone == Some(true),
                    left_armed: state.kind == DragKind::Header && zone == Some(false),
                }));
            }) as Box<dyn FnMut(web_sys::PointerEvent)>);
            let on_up = Closure::wrap(Box::new(move |ev: web_sys::PointerEvent| {
                if !alive_up.load(Ordering::Relaxed) {
                    return;
                }
                finish_up(true, Some((ev.client_x() as f64, ev.client_y() as f64)));
            }) as Box<dyn FnMut(web_sys::PointerEvent)>);
            let on_cancel = Closure::wrap(Box::new(move |_: web_sys::PointerEvent| {
                if !alive_cancel.load(Ordering::Relaxed) {
                    return;
                }
                finish_cancel(false, None);
            }) as Box<dyn FnMut(web_sys::PointerEvent)>);
            let _ = window
                .add_event_listener_with_callback("pointermove", on_move.as_ref().unchecked_ref());
            let _ =
                window.add_event_listener_with_callback("pointerup", on_up.as_ref().unchecked_ref());
            let _ = window.add_event_listener_with_callback(
                "pointercancel",
                on_cancel.as_ref().unchecked_ref(),
            );
            on_move.forget();
            on_up.forget();
            on_cancel.forget();
        });
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }

    // The keyboard contract: overlays first, then text entry,
    // then the focused surface, then shell-global bindings.
    {
        let alive = Arc::new(AtomicBool::new(true));
        let alive_handler = alive.clone();
        let g_pending = g_pending.clone();
        let persist_k = persist.clone();
        let close_pane_k = close_pane.clone();
        let open_surface_k = open_surface.clone();
        let open_in_pane_k = open_surface_in_pane.clone();
        Effect::new(move |_| {
            let alive_handler = alive_handler.clone();
            let g_pending = g_pending.clone();
            let persist_k = persist_k.clone();
            let close_pane_k = close_pane_k.clone();
            let open_surface_k = open_surface_k.clone();
            let open_in_pane_k = open_in_pane_k.clone();
            let handler = Closure::wrap(Box::new(move |ev: web_sys::KeyboardEvent| {
                if !alive_handler.load(Ordering::Relaxed) {
                    return;
                }
                let e = &ev;
                let modifier = e.meta_key() || e.ctrl_key();
                if modifier && e.key().to_lowercase() == "k" {
                    e.prevent_default();
                    set_overlay.update(|o| *o = if *o == "commands" { "none" } else { "commands" });
                    return;
                }
                if e.key() == "Escape" {
                    if g_pending.load(Ordering::Relaxed) != 0 {
                        g_pending.store(0, Ordering::Relaxed);
                        return;
                    }
                    if ctx_menu.get_untracked().is_some() {
                        set_ctx_menu.set(None);
                        return;
                    }
                    if overlay.get_untracked() != "none" {
                        set_overlay.set("none");
                        return;
                    }
                    return;
                }
                if overlay.get_untracked() != "none" {
                    return;
                }
                if crate::keymap::is_typing_target(e.target()) {
                    return;
                }
                if modifier && e.key() == "\\" {
                    // The split shortcut is a deliberate pane open.
                    e.prevent_default();
                    open_in_pane_k(PaneState::with_arg("inbox", "default"));
                    return;
                }
                if modifier && e.shift_key() && e.key().to_lowercase() == "w" {
                    e.prevent_default();
                    if let Some(l) = layout.get_untracked() {
                        close_pane_k(l.focused);
                    }
                    return;
                }
                if e.alt_key() && (e.key() == "ArrowLeft" || e.key() == "ArrowRight") {
                    e.prevent_default();
                    if let Some(l) = layout.get_untracked() {
                        if !l.panes.is_empty() {
                            let delta: i64 = if e.key() == "ArrowRight" { 1 } else { -1 };
                            let focused = (l.focused as i64 + delta)
                                .rem_euclid(l.panes.len() as i64) as usize;
                            let mut next = l.clone();
                            next.focused = focused;
                            persist_k(next);
                        }
                    }
                    return;
                }
                let pending = g_pending.load(Ordering::Relaxed);
                if pending != 0
                    && (js_sys::Date::now() as u64).saturating_sub(pending)
                        <= crate::keymap::GO_SEQUENCE_WINDOW_MS as u64
                {
                    g_pending.store(0, Ordering::Relaxed);
                    if e.key() == "?" {
                        set_overlay.set("keymap");
                        return;
                    }
                    if let Some(dest) = crate::keymap::go_to_for(&e.key()) {
                        e.prevent_default();
                        open_surface_k(PaneState {
                            surface: dest.surface.to_string(),
                            item_id: None,
                            arg: dest.arg.map(|a| a.to_string()),
                        });
                    }
                    return;
                }
                if e.key() == "g" && !modifier && !e.alt_key() {
                    g_pending.store(js_sys::Date::now() as u64, Ordering::Relaxed);
                }
            }) as Box<dyn FnMut(web_sys::KeyboardEvent)>);
            let Some(window) = web_sys::window() else { return };
            let _ = window
                .add_event_listener_with_callback("keydown", handler.as_ref().unchecked_ref());
            handler.forget();
        });
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }

    let workspace_name = local_storage()
        .and_then(|s| s.get_item("intendant.workspaceName").ok().flatten())
        .unwrap_or_else(|| "Workspace".to_string());

    let current_pane: Signal<PaneState> = Signal::derive(move || {
        layout
            .get()
            .and_then(|l| l.panes.get(l.focused).cloned())
            .unwrap_or_else(|| PaneState::surface("home"))
    });
    let counts_signal: Signal<Option<InboxCountsView>> = counts.into();

    // The shell's content is built once, when the layout first
    // arrives: everything inside reads the layout through its
    // own fine-grained closures, so a focus change or a pane
    // swap never rebuilds the tree (the pane list itself is
    // keyed, as in the React shell).
    let loaded: Signal<bool> = Signal::derive(move || layout.get().is_some());
    let on_rail_select = Callback::new({
        let open_from_nav = open_from_nav.clone();
        move |(id, ev): (String, leptos::ev::MouseEvent)| {
            if id == "commands" {
                set_overlay.set("commands");
                return;
            }
            if id == "keymap" {
                set_overlay.set("keymap");
                return;
            }
            if let Some(target) = SHELL_SURFACES.iter().find(|s| s.surface == id) {
                open_from_nav(
                    PaneState {
                        surface: target.surface.to_string(),
                        item_id: None,
                        arg: target.arg.map(|a| a.to_string()),
                    },
                    Some(ev),
                );
            }
        }
    });
    let on_rail_context = Callback::new({
        let open_context = open_context.clone();
        move |(id, ev): (String, leptos::ev::MouseEvent)| {
            if let Some(target) = SHELL_SURFACES.iter().find(|s| s.surface == id) {
                open_context(
                    PaneState {
                        surface: target.surface.to_string(),
                        item_id: None,
                        arg: target.arg.map(|a| a.to_string()),
                    },
                    ev,
                );
            }
        }
    });
    let rail_foot: Vec<RailItem> = vec![
        RailItem {
            id: "commands".to_string(),
            label: "Command menu".to_string(),
            icon: "terminal",
            badge: None,
            dot: false,
        },
        RailItem {
            id: "keymap".to_string(),
            label: "Keymap".to_string(),
            icon: "help",
            badge: None,
            dot: false,
        },
    ];

    view! {
        {move || {
            if !loaded.get() {
                return view! {
                    <div class="shell">
                        <p class="notice">{notice.get().unwrap_or_else(|| "Restoring your layout…".to_string())}</p>
                    </div>
                }
                    .into_any();
            }
            let nav_v = nav.clone();
            let rail_foot_v = rail_foot.clone();
            let begin_drag_split_v = begin_drag_split.clone();
            let close_pane_v = close_pane.clone();
            let persist_v = persist.clone();
            let open_surface_v = open_surface.clone();
            let open_surface_v2 = open_surface.clone();
            let open_in_pane_v = open_surface_in_pane.clone();
            view! {
                <div class=move || {
                    if drag_split.get().is_some() {
                        "shell cmp-shell drag-splitting"
                    } else {
                        "shell cmp-shell"
                    }
                }>
                    <div class="cmp-rail-column">
                        <button
                            type="button"
                            class="cmp-rail-create"
                            aria-label="Create"
                            on:click=move |_| set_create_open.set(true)
                        >
                            <IconGlyph name="plus" size=18 />
                            <span class="cmp-rail-tip" role="tooltip">Create</span>
                        </button>
                        {move || {
                            let items: Vec<RailItem> = SHELL_SURFACES
                                .iter()
                                .map(|s| RailItem {
                                    id: s.surface.to_string(),
                                    label: s.label.to_string(),
                                    icon: s.icon,
                                    badge: None,
                                    dot: s.surface == "inbox"
                                        && counts.get().map(|c| c.default).unwrap_or(0) > 0,
                                })
                                .collect();
                            let active_id = layout
                                .get()
                                .and_then(|l| l.panes.get(l.focused).map(|p| p.surface.clone()));
                            view! {
                                <IconRail
                                    items=items
                                    foot_items=rail_foot_v.clone()
                                    active_id=active_id.unwrap_or_default()
                                    on_select=on_rail_select
                                    on_context_menu_item=on_rail_context
                                />
                            }
                        }}
                    </div>
                    <aside class="cmp-shell-sidebar">
                        <WorkspaceSwitcher name=workspace_name.clone() />
                        <SurfacePane
                            current=current_pane
                            counts=counts_signal
                            nav=nav_v.clone()
                            on_create=Callback::new(move |_| set_create_open.set(true))
                        />
                        <div class="cmp-shell-foot">
                            <div class="cmp-theme-switch" role="group" aria-label="Theme">
                                {move || {
                                    ["device", "light", "dark"]
                                        .into_iter()
                                        .map(|opt| {
                                            let choose = choose_theme.clone();
                                            let label = match opt {
                                                "device" => "Device",
                                                "light" => "Light",
                                                _ => "Dark",
                                            };
                                            view! {
                                                <button
                                                    type="button"
                                                    class=if pref.get() == opt {
                                                        "cmp-theme-on"
                                                    } else {
                                                        ""
                                                    }
                                                    on:click=move |_| {
                                                        choose.run(opt.to_string())
                                                    }
                                                >
                                                    {label}
                                                </button>
                                            }
                                        })
                                        .collect::<Vec<_>>()
                                }}
                            </div>
                            <button
                                type="button"
                                class="cmp-side-row"
                                on:click=move |_| on_sign_out.run(())
                            >
                                Sign out
                            </button>
                        </div>
                    </aside>
                    <main class="panes" node_ref=panes_ref>
                        {move || {
                            notice.get().map(|n| {
                                view! {
                                    <div class="notice-bar" role="status">
                                        {n}
                                        <button on:click=move |_| set_notice.set(None)>Dismiss</button>
                                    </div>
                                }
                            })
                        }}
                        <div class="pane-row">
                            <For
                                each=move || {
                                    layout
                                        .get()
                                        .map(|l| {
                                            l.panes
                                                .into_iter()
                                                .enumerate()
                                                .collect::<Vec<_>>()
                                        })
                                        .unwrap_or_default()
                                }
                                key=|(i, p)| {
                                    format!(
                                        "{i}:{}:{}:{}",
                                        p.surface,
                                        p.arg.clone().unwrap_or_default(),
                                        p.item_id.clone().unwrap_or_default(),
                                    )
                                }
                                children=move |(i, pane)| {
                                    let pane_for_body = pane.clone();
                                    let pane_for_drag = pane.clone();
                                    let title = pane_title(&pane);
                                    let drag_title = title.clone();
                                    let active: Signal<bool> = Signal::derive(move || {
                                        layout
                                            .get()
                                            .map(|l| l.focused == i)
                                            .unwrap_or(false)
                                    });
                                    let begin_drag_split = begin_drag_split_v.clone();
                                    let close_pane_b = close_pane_v.clone();
                                    let persist_b = persist_v.clone();
                                    view! {
                                        <section
                                            class=move || {
                                                if layout
                                                    .get()
                                                    .map(|l| l.focused == i)
                                                    .unwrap_or(false)
                                                {
                                                    "pane focused"
                                                } else {
                                                    "pane"
                                                }
                                            }
                                            on:click=move |_| {
                                                if let Some(l) = layout.get_untracked() {
                                                    if l.focused != i {
                                                        let mut next = l.clone();
                                                        next.focused = i;
                                                        persist_b(next);
                                                    }
                                                }
                                            }
                                        >
                                            <div
                                                class="pane-drag-handle"
                                                on:pointerdown=move |ev: leptos::ev::PointerEvent| {
                                                    if let Some(target) = ev.target() {
                                                        if let Ok(el) = target
                                                            .dyn_into::<web_sys::Element>()
                                                        {
                                                            if el
                                                                .closest(
                                                                    "button, input, select, textarea, a",
                                                                )
                                                                .ok()
                                                                .flatten()
                                                                .is_some()
                                                            {
                                                                return;
                                                            }
                                                        }
                                                    }
                                                    begin_drag_split(
                                                        pane_for_drag.clone(),
                                                        drag_title.clone(),
                                                        DragKind::Header,
                                                        Some(i),
                                                        ev,
                                                    );
                                                }
                                            >
                                                <TopBar title=title>
                                                    {move || {
                                                        let many = layout
                                                            .get()
                                                            .map(|l| l.panes.len() > 1)
                                                            .unwrap_or(false);
                                                        many.then(|| {
                                                            let close_pane_c = close_pane_b.clone();
                                                            view! {
                                                                <button
                                                                    type="button"
                                                                    class="cmp-kebab"
                                                                    aria-label="Close pane"
                                                                    on:click=move |ev: leptos::ev::MouseEvent| {
                                                                        ev.stop_propagation();
                                                                        close_pane_c(i);
                                                                    }
                                                                >
                                                                    <IconGlyph name="x" size=15 />
                                                                </button>
                                                            }
                                                        })
                                                    }}
                                                </TopBar>
                                            </div>
                                            <PaneBody pane=pane_for_body active=active nav=nav_v.clone() />
                                        </section>
                                    }
                                }
                            />
                        </div>
                        {move || {
                            drag_split.get().and_then(|d| {
                                d.armed.then(|| {
                                    view! {
                                        <div class="drag-split-zone" aria-hidden="true">
                                            <span class="drag-split-zone-label">
                                                "Open here — side by side"
                                            </span>
                                        </div>
                                    }
                                })
                            })
                        }}
                        {move || {
                            drag_split.get().and_then(|d| {
                                d.left_armed.then(|| {
                                    view! {
                                        <div
                                            class="drag-split-zone drag-split-zone-left"
                                            aria-hidden="true"
                                        >
                                            <span class="drag-split-zone-label">
                                                "Release to close this pane"
                                            </span>
                                        </div>
                                    }
                                })
                            })
                        }}
                        {move || {
                            drag_split.get().map(|d| {
                                view! {
                                    <div
                                        class="drag-split-ghost"
                                        style=format!("left: {}px; top: {}px", d.x, d.y)
                                        aria-hidden="true"
                                    >
                                        {d.label.clone()}
                                    </div>
                                }
                            })
                        }}
                    </main>
                    {move || {
                        match overlay.get() {
                            "commands" => {
                                view! {
                                    <CommandMenu
                                        close=Callback::new(move |_| set_overlay.set("none"))
                                        open=Callback::new({
                                            let open_surface = open_surface_v.clone();
                                            move |p: PaneState| {
                                                set_overlay.set("none");
                                                open_surface(p);
                                            }
                                        })
                                    />
                                }
                                    .into_any()
                            }
                            "keymap" => {
                                view! {
                                    <KeymapOverlay close=Callback::new(move |_| {
                                        set_overlay.set("none")
                                    }) />
                                }
                                    .into_any()
                            }
                            _ => view! { <></> }.into_any(),
                        }
                    }}
                    {move || {
                        ctx_menu.get().map(|menu| {
                            let pane = menu.pane.clone();
                            let open_in_pane = open_in_pane_v.clone();
                            view! {
                                <>
                                    <div
                                        class="cmp-context-backdrop"
                                        on:click=move |_| set_ctx_menu.set(None)
                                        on:contextmenu=move |ev: leptos::ev::MouseEvent| {
                                            ev.prevent_default();
                                            set_ctx_menu.set(None);
                                        }
                                    ></div>
                                    <div
                                        class="cmp-context-menu"
                                        role="menu"
                                        style=format!("left: {}px; top: {}px", menu.x, menu.y)
                                    >
                                        <button
                                            type="button"
                                            role="menuitem"
                                            on:click=move |_| {
                                                open_in_pane(pane.clone());
                                                set_ctx_menu.set(None);
                                            }
                                        >
                                            Open in new pane
                                        </button>
                                    </div>
                                </>
                            }
                        })
                    }}
                    <CreateMenuModal
                        open=create_open
                        types=shell_create_types()
                        on_close=Callback::new(move |_| set_create_open.set(false))
                        on_pick=Callback::new({
                            let open_surface = open_surface_v2.clone();
                            let session_pick = session.clone();
                            move |(ty, _via): (CreateType, &'static str)| {
                                set_create_open.set(false);
                                let open_surface = open_surface.clone();
                                let session = session_pick.clone();
                                match ty.id.as_str() {
                                    "document" => {
                                        spawn_local(async move {
                                            match api::create_document(
                                                &session,
                                                "Untitled document",
                                                "",
                                            )
                                            .await
                                            {
                                                Ok(doc) => open_surface(
                                                    PaneState::with_arg("documents", &doc.id),
                                                ),
                                                Err(_) => open_surface(PaneState::surface(
                                                    "documents",
                                                )),
                                            }
                                        })
                                    }
                                    "task" => {
                                        spawn_local(async move {
                                            let _ = api::create_task(&session, "Untitled task")
                                                .await;
                                            open_surface(PaneState::surface("tasks"));
                                        })
                                    }
                                    "database" => {
                                        spawn_local(async move {
                                            match api::create_database(
                                                &session,
                                                "Untitled database",
                                            )
                                            .await
                                            {
                                                Ok(db) => open_surface(PaneState::with_arg(
                                                    "databases",
                                                    &db.id,
                                                )),
                                                Err(_) => open_surface(PaneState::surface(
                                                    "databases",
                                                )),
                                            }
                                        })
                                    }
                                    "channel" => {
                                        spawn_local(async move {
                                            match api::create_channel(
                                                &session,
                                                "general",
                                                "team",
                                            )
                                            .await
                                            {
                                                Ok(space) => open_surface(PaneState::with_arg(
                                                    "messages",
                                                    &space.id,
                                                )),
                                                Err(_) => open_surface(PaneState::surface(
                                                    "messages",
                                                )),
                                            }
                                        })
                                    }
                                    _ => {
                                        if let Some(target) = create_surface(&ty.id) {
                                            open_surface(target);
                                        }
                                    }
                                }
                            }
                        })
                    />
                </div>
            }
                .into_any()
        }}
    }
}

/* ------------------------------------------------ the pane beside the rail */

// The pane beside the rail (card 2, Stage 1.1): its content is
// a product of the selected rail surface — the surface's own
// structure, never the surface list the rail already shows.
// Surfaces with no secondary structure (Search: one search
// box; Imports: one staging workflow) render nothing here —
// the pane collapses rather than repeat the navigation. Every
// list comes from the API under the member's own context, so
// permission filtering has already happened before anything
// is counted or grouped (the standing rule).

const INBOX_PANE_VIEWS: &[(&str, &str, &str)] = &[
    ("default", "Default", "inbox"),
    ("signal", "Signal", "spark"),
    ("noise", "Noise", "bell"),
    ("snoozed", "Snoozed", "help"),
    ("done", "Done", "check"),
];

async fn surface_pane_groups(session: &Session, surface: &str) -> Vec<SidebarGroup> {
    // A failed list leaves the pane empty, never an error wall:
    // the surface itself reports its own load failures.
    match surface {
        "home" => {
            let approvals = api::list_approvals(session)
                .await
                .map(|v| v.approvals.len())
                .unwrap_or(0);
            let sessions = api::list_agent_sessions(session)
                .await
                .map(|v| v.sessions)
                .unwrap_or_default();
            let working = sessions
                .iter()
                .filter(|s| matches!(s.state.as_str(), "Queued" | "Running" | "AwaitingApproval"))
                .count();
            let finished = sessions.len() - working;
            let standing = api::list_routines(session)
                .await
                .map(|v| v.routines.iter().filter(|r| r.enabled).count())
                .unwrap_or(0);
            vec![
                SidebarGroup::titled(
                    "Home",
                    vec![
                        SidebarListItem::new("all", "Live floor").icon("home"),
                        SidebarListItem::new("needs", "Needs you")
                            .icon("check")
                            .badge_count(approvals as u32),
                        SidebarListItem::new("working", "Working now")
                            .icon("spark")
                            .badge_count(working as u32),
                        SidebarListItem::new("finished", "Just finished")
                            .icon("clock")
                            .badge_count(finished as u32),
                        SidebarListItem::new("standing", "Standing work")
                            .icon("clock")
                            .badge_count(standing as u32),
                    ],
                )
                .empty_text("The floor is quiet."),
                SidebarGroup::titled(
                    "Dashboards",
                    vec![SidebarListItem::new("dashboards", "Overview board").icon("chart")],
                ),
            ]
        }
        "routines" => {
            let routines = api::list_routines(session)
                .await
                .map(|v| v.routines)
                .unwrap_or_default();
            vec![
                SidebarGroup::titled(
                    "Pages",
                    vec![SidebarListItem::new("runs", "Runs").icon("spark")],
                ),
                SidebarGroup::titled(
                    "Routines",
                    routines
                        .iter()
                        .map(|r| SidebarListItem::new(&r.id, &r.name).icon("clock"))
                        .collect(),
                )
                .empty_text("No routines yet"),
            ]
        }
        "agents" => {
            let creds = api::list_agent_credentials(session).await;
            let personas = api::list_personas(session).await;
            let mut groups = Vec::new();
            if let Ok(creds) = creds {
                groups.push(
                    SidebarGroup::titled(
                        "Agents",
                        creds
                            .credentials
                            .iter()
                            .map(|c| SidebarListItem::new(&c.id, &c.label).icon("spark"))
                            .collect(),
                    )
                    .empty_text("No agents yet"),
                );
            }
            if let Ok(personas) = personas {
                groups.push(
                    SidebarGroup::titled(
                        "Personas",
                        personas
                            .personas
                            .iter()
                            .map(|p| SidebarListItem::new(&p.id, &p.name).icon("user"))
                            .collect(),
                    )
                    .empty_text("No personas yet"),
                );
            }
            groups.push(SidebarGroup::titled(
                "Sessions",
                vec![SidebarListItem::new("sessions", "All sessions").icon("clock")],
            ));
            groups
        }
        "approvals" => {
            let Ok(list) = api::list_approvals(session).await else {
                return Vec::new();
            };
            vec![
                SidebarGroup::titled(
                    "Pages",
                    vec![
                        SidebarListItem::new("pending", "Pending")
                            .icon("check")
                            .badge_count(list.approvals.len() as u32),
                        SidebarListItem::new("standing", "Standing approvals").icon("star"),
                        SidebarListItem::new("history", "History").icon("clock"),
                    ],
                ),
                SidebarGroup::titled(
                    "Waiting",
                    list.approvals
                        .iter()
                        .map(|a| {
                            SidebarListItem::new(
                                &a.id,
                                &format!("{} — {}", a.gate_label, a.target),
                            )
                            .icon("check")
                        })
                        .collect(),
                )
                .empty_text("Nothing needs you"),
            ]
        }
        "messages" => {
            let Ok(result) = api::messaging_spaces(session).await else {
                return Vec::new();
            };
            let row = |s: &intendant_core_protocol::views::SpaceView| {
                SidebarListItem::new(
                    &s.id,
                    if s.name.is_empty() { "Untitled" } else { &s.name },
                )
                .icon("chat")
                .badge(s.unread_count.unwrap_or(0) as u32)
            };
            let mut groups = vec![
                SidebarGroup::titled(
                    "Channels",
                    result
                        .spaces
                        .iter()
                        .filter(|s| s.kind == "Channel" || s.kind == "GroupConversation")
                        .map(row)
                        .collect(),
                )
                .empty_text("No conversations yet"),
                SidebarGroup::titled(
                    "Direct messages",
                    result
                        .spaces
                        .iter()
                        .filter(|s| s.kind == "DirectMessage")
                        .map(row)
                        .collect(),
                )
                .empty_text("No conversations yet"),
            ];
            let agents: Vec<SidebarListItem> = result
                .spaces
                .iter()
                .filter(|s| s.kind == "AgentConversation")
                .map(row)
                .collect();
            if !agents.is_empty() {
                groups.push(SidebarGroup::titled("Agents", agents));
            }
            groups.push(SidebarGroup::titled(
                "Directory",
                vec![SidebarListItem::new("directory", "Directory").icon("search")],
            ));
            groups
        }
        "mail" => {
            let (Ok(conns), Ok(threads), Ok(drafts)) = (
                api::provider_connections(session).await,
                api::mail_threads(session).await,
                api::mail_drafts(session).await,
            ) else {
                return Vec::new();
            };
            vec![
                SidebarGroup::titled(
                    "Accounts",
                    conns
                        .connections
                        .iter()
                        .filter(|c| c.kind == intendant_core_domain::syncprov::ProviderKind::Mail)
                        .map(|c| {
                            SidebarListItem::new(&c.id.to_hex(), &c.external_account).icon("mail")
                        })
                        .collect(),
                )
                .empty_text("No accounts connected"),
                SidebarGroup::titled(
                    "Folders",
                    vec![
                        SidebarListItem::new("threads", "Threads")
                            .icon("mail")
                            .badge(threads.threads.len() as u32),
                        SidebarListItem::new("drafts", "Drafts")
                            .icon("document")
                            .badge(drafts.drafts.len() as u32),
                    ],
                ),
            ]
        }
        "files" => {
            let Ok(result) = api::files(session).await else {
                return Vec::new();
            };
            vec![SidebarGroup::new(
                result
                    .files
                    .iter()
                    .map(|f| SidebarListItem::new(&f.item_id.to_hex(), &f.name).icon("document"))
                    .collect(),
            )
            .empty_text("No files yet")]
        }
        "tasks" => {
            let projects = api::projects(session).await;
            let done_count = match api::tasks(session, "all", "none").await {
                Ok(page) => page
                    .groups
                    .iter()
                    .flat_map(|g| g.tasks.iter())
                    .filter(|task| task.status == "Completed")
                    .count(),
                Err(_) => 0,
            };
            let project_items = match projects {
                Ok(result) => result
                    .projects
                    .iter()
                    .map(|p| SidebarListItem::new(&format!("project:{}", p.id), &p.name).icon("folder"))
                    .collect(),
                Err(_) => Vec::new(),
            };
            vec![
                SidebarGroup::titled(
                    "Tasks",
                    vec![
                        SidebarListItem::new("all", "All tasks").icon("tasks"),
                        SidebarListItem::new("done", "Done")
                            .icon("check")
                            .badge_count(done_count as u32),
                    ],
                ),
                SidebarGroup::titled("Projects", project_items)
                    .empty_text("No projects yet"),
            ]
        }
        "documents" => {
            let Ok(result) = api::documents(session).await else {
                return Vec::new();
            };
            vec![SidebarGroup::new(
                result
                    .documents
                    .iter()
                    .map(|d| {
                        SidebarListItem::new(
                            &d.id,
                            if d.name.is_empty() { "(untitled)" } else { &d.name },
                        )
                        .icon("document")
                    })
                    .collect(),
            )
            .empty_text("No documents yet")]
        }
        "calendar" => {
            let Ok(result) = api::provider_connections(session).await else {
                return Vec::new();
            };
            vec![
                SidebarGroup::titled(
                    "Calendars",
                    result
                        .connections
                        .iter()
                        .filter(|c| c.kind == intendant_core_domain::syncprov::ProviderKind::Calendar)
                        .map(|c| SidebarListItem::new(&c.id.to_hex(), &c.external_account).icon("calendar"))
                        .collect(),
                )
                .empty_text("No calendars connected"),
                SidebarGroup::titled(
                    "Pages",
                    vec![SidebarListItem::new("booking", "Booking links").icon("link")],
                ),
            ]
        }
        "databases" => {
            let Ok(result) = api::databases(session).await else {
                return Vec::new();
            };
            vec![
                SidebarGroup::new(
                    result
                        .databases
                        .iter()
                        .map(|d| SidebarListItem::new(&d.id, &d.name).icon("database"))
                        .collect(),
                )
                .empty_text("No databases yet"),
                SidebarGroup::new(vec![
                    SidebarListItem::new("import", "Import").icon("import"),
                ]),
            ]
        }
        "crm" => {
            // Card 36's groups, composed here as the shell
            // composes the pane's parts: Records, Sales,
            // Pipelines, and the footer actions as the closing
            // group.
            let Ok(dbs) = api::databases(session).await else {
                return Vec::new();
            };
            if !dbs.databases.iter().any(|d| d.name == "Companies") {
                return vec![SidebarGroup::titled("Records", Vec::new())
                    .empty_text("CRM is not set up yet")];
            }
            let (Ok(companies), Ok(contacts), Ok(queue)) = (
                api::crm_companies(session).await,
                api::crm_contacts(session).await,
                api::crm_enrichment_queue(session).await,
            ) else {
                return Vec::new();
            };
            let opp_count = match dbs.databases.iter().find(|d| d.name == "Opportunities") {
                Some(opp_db) => api::get_database(session, &opp_db.id)
                    .await
                    .map(|view| view.rows.len())
                    .unwrap_or(0),
                None => 0,
            };
            let pipelines: Vec<crate::panes::PipelineRef> =
                match api::crm_list_pipelines(session).await {
                    Ok(list) => list
                        .pipelines
                        .iter()
                        .map(|p| crate::panes::PipelineRef {
                            id: p.id.to_hex(),
                            name: p.name.clone(),
                            stages: p.stages.iter().map(|s| s.label.clone()).collect(),
                            stage_ids: p.stages.iter().map(|s| s.id.clone()).collect(),
                            tracks: p.tracks.clone(),
                        })
                        .collect(),
                    Err(_) => Vec::new(),
                };
            vec![
                SidebarGroup::titled(
                    "Records",
                    vec![
                        SidebarListItem::new("companies", "Companies")
                            .icon("building")
                            .badge_count(companies.companies.len() as u32),
                        SidebarListItem::new("people", "People")
                            .icon("user")
                            .badge_count(contacts.contacts.len() as u32),
                        SidebarListItem::new("opportunities", "Opportunities")
                            .icon("card")
                            .badge_count(opp_count as u32),
                        SidebarListItem::new("enrichment", "Enrichment queue")
                            .icon("spark")
                            .badge(queue.offers.len() as u32),
                    ],
                ),
                SidebarGroup::titled(
                    "Pipelines",
                    pipelines
                        .iter()
                        .map(|p| {
                            SidebarListItem::new(&format!("pipeline:{}", p.id), &p.name)
                                .icon("card")
                        })
                        .chain([SidebarListItem::new("new-pipeline", "New pipeline").icon("plus")])
                        .collect(),
                ),
                SidebarGroup::new(vec![
                    SidebarListItem::new("import", "Import").icon("import"),
                ]),
            ]
        }
        "export" => {
            let Ok(result) = api::exports(session).await else {
                return Vec::new();
            };
            vec![SidebarGroup::titled(
                "Exports",
                result
                    .exports
                    .iter()
                    .map(|x| {
                        SidebarListItem::new(
                            &x.item_id,
                            &format!(
                                "{} · {}",
                                x.state,
                                crate::crm::format_date_value(&serde_json::Value::from(x.as_of), false)
                            ),
                        )
                        .icon("export")
                    })
                    .collect(),
            )
            .empty_text("No exports yet")]
        }
        "settings" => vec![SidebarGroup::titled(
            "Settings",
            vec![
                SidebarListItem::new("profile", "Profile").icon("star"),
                SidebarListItem::new("workspace", "Workspace").icon("building"),
                SidebarListItem::new("members", "Members & roles").icon("user"),
                SidebarListItem::new("integrations", "Integrations").icon("link"),
                SidebarListItem::new("api", "API keys & developers").icon("code"),
                SidebarListItem::new("plans", "Plans").icon("card"),
                SidebarListItem::new("data", "Data").icon("database"),
            ],
        )],
        _ => Vec::new(),
    }
}

#[component]
fn SurfacePane(
    current: Signal<PaneState>,
    counts: Signal<Option<InboxCountsView>>,
    nav: Nav,
    on_create: Callback<()>,
) -> impl IntoView {
    let session = use_context::<Session>().expect("session context");
    let (groups, set_groups) = signal(Option::<Vec<SidebarGroup>>::None);

    // Fetch the surface's structure when the surface changes
    // (the React pane's effect is keyed on the surface alone).
    {
        let session = session.clone();
        Effect::new(move |prev: Option<String>| {
            let pane_now = current.get();
            let surface = pane_now.surface.clone();
            let key = format!(
                "{}:{}",
                surface,
                pane_now.arg.clone().unwrap_or_default()
            );
            if prev.as_deref() == Some(key.as_str()) {
                return key;
            }
            if surface != "inbox" && surface != "search" && surface != "imports" && surface != "session" && surface != "dashboards" && surface != "workflows" {
                // A surface change clears the old structure; an
                // arg-only change keeps it on screen while the
                // fresh structure loads (no sidebar flicker).
                let prev_surface = prev
                    .as_deref()
                    .and_then(|k| k.split(':').next())
                    .unwrap_or("");
                if prev_surface != surface {
                    set_groups.set(None);
                }
                let session = session.clone();
                let fetch_surface = surface.clone();
                spawn_local(async move {
                    let built = surface_pane_groups(&session, &fetch_surface).await;
                    set_groups.set(Some(built));
                });
            }
            key
        });
    }

    view! {
        {move || {
            let pane = current.get();
            let surface = pane.surface.clone();
            if surface == "search" || surface == "imports" || surface == "session" || surface == "dashboards" || surface == "workflows" {
                // No secondary structure: the pane collapses.
                return view! { <></> }.into_any();
            }
            let title = SHELL_SURFACES
                .iter()
                .find(|s| s.surface == surface)
                .map(|s| s.label.to_string())
                .unwrap_or_else(|| surface.clone());
            let (pane_groups, active_id): (Vec<SidebarGroup>, String) = if surface == "inbox" {
                let c = counts.get();
                (
                    vec![SidebarGroup::new(
                        INBOX_PANE_VIEWS
                            .iter()
                            .map(|(id, label, icon)| {
                                SidebarListItem::new(id, label)
                                    .icon(icon)
                                    .badge(
                                        c.as_ref().map(|cc| count_for(cc, id) as u32).unwrap_or(0),
                                    )
                            })
                            .collect(),
                    )],
                    pane.arg.clone().unwrap_or_else(|| "default".to_string()),
                )
            } else {
                let active = pane.arg.clone().unwrap_or_else(|| {
                    match surface.as_str() {
                        "tasks" => "all".to_string(),
                        "crm" => "companies".to_string(),
                        "home" => "all".to_string(),
                        "approvals" => "pending".to_string(),
                        "settings" => "profile".to_string(),
                        _ => String::new(),
                    }
                });
                (groups.get().unwrap_or_default(), active)
            };
            let surface_for_select = surface.clone();
            let surface_for_context = surface.clone();
            let surface_for_drag = surface.clone();
            let nav_select = nav.clone();
            let nav_context = nav.clone();
            let nav_drag = nav.clone();
            view! {
                <>
                    <div class="cmp-pane-head-row">
                        <span class="cmp-pane-title">
                            {title}
                            <IconGlyph name="chevron-down" size=14 />
                        </span>
                        {(surface != "export")
                            .then(|| {
                                view! {
                                    <CreateAffordance
                                        variant="split"
                                        label="New".to_string()
                                        on_create=on_create
                                    />
                                }
                            })}
                    </div>
                    <SidebarGroups
                        groups=pane_groups
                        active_id=active_id
                        on_select=Callback::new(move |(id, ev): (
                            String,
                            leptos::ev::MouseEvent,
                        )| {
                            (nav_select.open_from_nav)(
                                PaneState::with_arg(&surface_for_select, &id),
                                Some(ev),
                            );
                        })
                        on_context_menu_item=Callback::new(move |(id, ev): (
                            String,
                            leptos::ev::MouseEvent,
                        )| {
                            (nav_context.open_context)(
                                PaneState::with_arg(&surface_for_context, &id),
                                ev,
                            );
                        })
                        on_pointer_down_item=Callback::new(move |(id, label, ev): (
                            String,
                            String,
                            leptos::ev::PointerEvent,
                        )| {
                            (nav_drag.begin_drag)(
                                PaneState::with_arg(&surface_for_drag, &id),
                                label,
                                ev,
                            );
                        })
                    />
                </>
            }
                .into_any()
        }}
    }
}

/* ------------------------------------------------ pane bodies */

pub fn pane_title(pane: &PaneState) -> String {
    if pane.item_id.is_some() {
        return "Item".to_string();
    }
    match pane.surface.as_str() {
        "inbox" => {
            if pane.arg.as_deref() == Some("signal") {
                "Email — Signal".to_string()
            } else {
                "Inbox".to_string()
            }
        }
        "files" => "Files".to_string(),
        "search" => "Search".to_string(),
        "routines" => "Automations".to_string(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

#[component]
fn PaneBody(pane: PaneState, active: Signal<bool>, nav: Nav) -> impl IntoView {
    if let Some(item_id) = &pane.item_id {
        let item_id = item_id.clone();
        return view! {
            <div class="surface">
                <h2>Item</h2>
                <p class="muted">{"Item surface — its owning surface renders here in full."}</p>
                <p class="mono">{item_id}</p>
            </div>
        }
        .into_any();
    }
    let arg = pane.arg.clone();
    match pane.surface.as_str() {
        "inbox" => {
            let initial_view = match arg.as_deref() {
                Some(v @ ("default" | "signal" | "noise" | "snoozed" | "done")) => {
                    v.to_string()
                }
                _ => "default".to_string(),
            };
            view! { <InboxPane initial_view=initial_view active=active nav=nav /> }.into_any()
        }
        "files" => view! { <FilesPane initial_file_id=arg /> }.into_any(),
        "tasks" => view! { <TasksPane initial_arg=arg /> }.into_any(),
        "documents" => view! { <DocumentsPane initial_document_id=arg /> }.into_any(),
        "messages" => view! { <MessagesPane initial_space_id=arg /> }.into_any(),
        "databases" => {
            if arg.as_deref() == Some("import") {
                view! { <ImportsPane /> }.into_any()
            } else {
                view! { <DatabasesPane initial_database_id=arg /> }.into_any()
            }
        }
        "mail" => view! { <MailPane initial_arg=arg /> }.into_any(),
        "calendar" => view! { <CalendarPane initial_arg=arg /> }.into_any(),
        "crm" => {
            let nav_open = nav.clone();
            view! {
                <CrmPane
                    initial_section=arg
                    open=Callback::new(move |p: PaneState| (nav_open.open)(p))
                />
            }
                .into_any()
        }
        "imports" => view! { <ImportsPane /> }.into_any(),
        "dashboards" => view! { <DashboardsPane /> }.into_any(),
        "settings" => view! { <SettingsPane initial_page=arg nav=nav /> }.into_any(),
        "workflows" => view! { <WorkflowsPane /> }.into_any(),
        "export" => view! { <ExportPane /> }.into_any(),
        "search" => view! { <SearchPane nav=nav /> }.into_any(),
        "home" => {
            if arg.as_deref() == Some("dashboards") {
                view! { <DashboardsPane /> }.into_any()
            } else {
                view! { <FloorPane initial_arg=arg nav=nav /> }.into_any()
            }
        }
        "agents" => view! { <AgentsPane initial_arg=arg nav=nav /> }.into_any(),
        "routines" => {
            if arg.as_deref() == Some("runs") {
                view! { <WorkflowsPane /> }.into_any()
            } else {
                view! { <RoutinesPane initial_arg=arg nav=nav /> }.into_any()
            }
        }
        "approvals" => view! { <ApprovalsPane initial_arg=arg nav=nav /> }.into_any(),
        "session" => {
            let session_id = arg.unwrap_or_default();
            view! { <SessionPane session_id=session_id nav=nav /> }.into_any()
        }
        _ => {
            let title = pane_title(&pane);
            view! {
                <div class="surface">
                    <h2>{title}</h2>
                    <p class="muted">
                        "This destination's surface lands with its owning milestone. The destination, its go-to letter, and its pane are live now."
                    </p>
                </div>
            }
            .into_any()
        }
    }
}
