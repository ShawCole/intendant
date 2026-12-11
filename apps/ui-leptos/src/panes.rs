//! The surface panes (port of the React shell's pane
//! components). Session and navigation arrive by context (the
//! shell provides both); each pane owns its local state and
//! loads through the API client, exactly as the React panes do.
//!
//! Landed in this slice: Inbox, Files, Search, the command
//! menu and the keymap overlay. The remaining panes render a
//! porting placeholder with their final prop shapes and land
//! in the following slices.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use intendant_core_protocol::views::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;

use crate::api::{self, PaneState, Session};
use crate::keymap::{GO_TO, INBOX_BINDINGS, SHELL_BINDINGS};

fn session() -> Session {
    use_context::<Session>().expect("session context")
}

/// A pipeline reference as the shell keeps it on this device
/// (the React shell's PipelineRef): pipelines are created
/// through the API, but the shell's own list of them — for the
/// CRM sidebar and pane — is a device-local record.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct PipelineRef {
    pub id: String,
    pub name: String,
}

const PIPELINES_KEY: &str = "intendant.pipelines";

pub fn load_pipelines() -> Vec<PipelineRef> {
    let Some(store) = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
    else {
        return Vec::new();
    };
    let raw = store.get_item(PIPELINES_KEY).ok().flatten();
    match raw {
        Some(text) => serde_json::from_str(&text).unwrap_or_default(),
        None => Vec::new(),
    }
}

pub fn save_pipelines(list: &[PipelineRef]) {
    if let Some(store) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        if let Ok(text) = serde_json::to_string(list) {
            let _ = store.set_item(PIPELINES_KEY, &text);
        }
    }
}

fn err_text(e: &api::ApiError, fallback: &str) -> String {
    if e.message.is_empty() {
        fallback.to_string()
    } else {
        e.message.clone()
    }
}

/* ------------------------------------------------ inbox */

#[component]
pub fn InboxPane(initial_view: String, active: Signal<bool>, nav: crate::app::Nav) -> impl IntoView {
    let session = session();
    let (view, set_view) = signal(initial_view);
    let (entries, set_entries) = signal(Vec::<InboxEntryView>::new());
    let (selected, set_selected) = signal(0usize);
    let (error, set_error) = signal(Option::<String>::None);

    let load = {
        let session = session.clone();
        Arc::new(move || {
            let session = session.clone();
            let view_now = view.get_untracked();
            spawn_local(async move {
                match api::inbox_list(&session, &view_now, 0).await {
                    Ok(result) => {
                        set_entries.set(result.entries);
                        set_selected.set(0);
                        set_error.set(None);
                    }
                    Err(e) => set_error.set(Some(err_text(&e, "failed to load"))),
                }
            });
        })
    };

    // Reload on mount and whenever the view changes (the React
    // pane's load callback is keyed on the view).
    {
        let load = load.clone();
        Effect::new(move |_| {
            view.track();
            load();
        });
    }

    // An action runs, then the list reloads and the shell's
    // counts refresh.
    let act = {
        let load = load.clone();
        let nav = nav.clone();
        Arc::new(
            move |fut: std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<serde_json::Value, api::ApiError>>>,
            >| {
                let load = load.clone();
                let nav = nav.clone();
                spawn_local(async move {
                    match fut.await {
                        Ok(_) => {
                            load();
                            (nav.inbox_changed)();
                        }
                        Err(e) => set_error.set(Some(err_text(&e, "action failed"))),
                    }
                });
            },
        )
    };

    // The inbox's own keys (specification bindings) run only
    // while this pane is the focused one. The listener is
    // registered once and goes inert on cleanup (ledger 230's
    // listener rule).
    {
        let alive = Arc::new(AtomicBool::new(true));
        let alive_handler = alive.clone();
        let session_k = session.clone();
        let nav_k = nav.clone();
        let act_k = act.clone();
        Effect::new(move |_| {
            let alive_handler = alive_handler.clone();
            let session_k = session_k.clone();
            let nav_k = nav_k.clone();
            let act_k = act_k.clone();
            let handler = Closure::wrap(Box::new(move |ev: web_sys::KeyboardEvent| {
                if !alive_handler.load(Ordering::Relaxed) {
                    return;
                }
                if !active.get_untracked() {
                    return;
                }
                if crate::keymap::is_typing_target(ev.target()) {
                    return;
                }
                let list = entries.get_untracked();
                let sel = selected.get_untracked();
                match ev.key().as_str() {
                    "j" => {
                        if !list.is_empty() {
                            set_selected.set((sel + 1).min(list.len() - 1));
                        }
                    }
                    "k" => set_selected.set(sel.saturating_sub(1)),
                    "e" => {
                        if let Some(entry) = list.get(sel) {
                            let s = session_k.clone();
                            let id = entry.id.clone();
                            act_k(Box::pin(async move { api::inbox_done(&s, &id).await }));
                        }
                    }
                    "s" => {
                        if let Some(entry) = list.get(sel) {
                            let s = session_k.clone();
                            let id = entry.id.clone();
                            let tomorrow = js_sys::Date::now() as i64 + 86_400_000;
                            act_k(Box::pin(async move {
                                api::inbox_snooze(&s, &id, tomorrow).await
                            }));
                        }
                    }
                    "Enter" => {
                        if let Some(entry) = list.get(sel) {
                            (nav_k.open)(PaneState::item(&entry.target_item_id));
                        }
                    }
                    _ => {}
                }
            }) as Box<dyn FnMut(web_sys::KeyboardEvent)>);
            let window = web_sys::window().expect("browser window");
            let _ = window.add_event_listener_with_callback(
                "keydown",
                handler.as_ref().unchecked_ref(),
            );
            handler.forget();
        });
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }

    let views = ["default", "signal", "noise", "snoozed", "done"];
    view! {
        <div class="surface">
            <div class="tabs">
                {views
                    .iter()
                    .map(|v| {
                        let v = *v;
                        view! {
                            <button
                                class=move || if view.get() == v { "tab active" } else { "tab" }
                                on:click=move |_| set_view.set(v.to_string())
                            >
                                {v}
                            </button>
                        }
                    })
                    .collect::<Vec<_>>()}
                <button
                    class="tab"
                    on:click={
                        let load = load.clone();
                        move |_| load()
                    }
                >
                    Refresh
                </button>
            </div>
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            {move || {
                entries
                    .get()
                    .is_empty()
                    .then(|| view! { <p class="muted">Nothing here.</p> })
            }}
            <ul class="entries">
                {move || {
                    let current_view = view.get();
                    entries
                        .get()
                        .into_iter()
                        .enumerate()
                        .map(|(i, entry)| {
                            let nav_row = nav.clone();
                            let act_row = act.clone();
                            let session_row = session.clone();
                            let entry_id = entry.id.clone();
                            let target_id = entry.target_item_id.clone();
                            let title = entry
                                .target_title
                                .clone()
                                .unwrap_or_else(|| "(untitled)".to_string());
                            let meta = format!(
                                "{} · {} · {}",
                                entry.target_type.clone().unwrap_or_default(),
                                entry.reasons.join(", "),
                                entry.classification
                            );
                            let unseen = entry.seen == "Unseen";
                            let drag_pane = PaneState::item(&target_id);
                            let drag_title = title.clone();
                            let begin_drag = nav_row.begin_drag.clone();
                            view! {
                                <li
                                    class=move || {
                                        if selected.get() == i { "entry selected" } else { "entry" }
                                    }
                                    on:click=move |_| set_selected.set(i)
                                >
                                    <div
                                        class="entry-main"
                                        on:pointerdown=move |ev| {
                                            (begin_drag)(
                                                drag_pane.clone(),
                                                drag_title.clone(),
                                                ev,
                                            )
                                        }
                                    >
                                        <span class=unseen.then_some("unseen")>{title}</span>
                                        <span class="muted">{meta}</span>
                                    </div>
                                    <div class="entry-actions">
                                        {(current_view != "done")
                                            .then(|| {
                                                let act_b = act_row.clone();
                                                let s = session_row.clone();
                                                let id = entry_id.clone();
                                                view! {
                                                    <button on:click=move |_| {
                                                        let s2 = s.clone();
                                                        let id2 = id.clone();
                                                        act_b(Box::pin(async move {
                                                            api::inbox_done(&s2, &id2).await
                                                        }));
                                                    }>Done</button>
                                                }
                                            })}
                                        {(current_view == "default")
                                            .then(|| {
                                                let act_b = act_row.clone();
                                                let s = session_row.clone();
                                                let id = entry_id.clone();
                                                view! {
                                                    <button on:click=move |_| {
                                                        let s2 = s.clone();
                                                        let id2 = id.clone();
                                                        let tomorrow =
                                                            js_sys::Date::now() as i64 + 86_400_000;
                                                        act_b(Box::pin(async move {
                                                            api::inbox_snooze(&s2, &id2, tomorrow)
                                                                .await
                                                        }));
                                                    }>Snooze</button>
                                                }
                                            })}
                                        {((current_view == "done" || current_view == "snoozed"))
                                            .then(|| {
                                                let act_b = act_row.clone();
                                                let s = session_row.clone();
                                                let id = entry_id.clone();
                                                view! {
                                                    <button on:click=move |_| {
                                                        let s2 = s.clone();
                                                        let id2 = id.clone();
                                                        act_b(Box::pin(async move {
                                                            api::inbox_reopen(&s2, &id2).await
                                                        }));
                                                    }>Reopen</button>
                                                }
                                            })}
                                        <button on:click={
                                            let nav_b = nav_row.clone();
                                            let target = target_id.clone();
                                            move |_| (nav_b.open)(PaneState::item(&target))
                                        }>Open</button>
                                    </div>
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()
                }}
            </ul>
            <p class="muted hint">{"Keys: j/k move · e done · s snooze · Enter open"}</p>
        </div>
    }
}

/* ------------------------------------------------ files */

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { ALPHABET[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { ALPHABET[n as usize & 63] as char } else { '=' });
    }
    out
}

#[component]
pub fn FilesPane(initial_file_id: Option<String>) -> impl IntoView {
    let session = session();
    let (files, set_files) = signal(Vec::<intendant_core_domain::FileRecord>::new());
    let (error, set_error) = signal(Option::<String>::None);

    let load = {
        let session = session.clone();
        Arc::new(move || {
            let session = session.clone();
            spawn_local(async move {
                match api::files(&session).await {
                    Ok(result) => set_files.set(result.files),
                    Err(e) => set_error.set(Some(err_text(&e, "failed"))),
                }
            });
        })
    };
    {
        let load = load.clone();
        Effect::new(move |_| load());
    }

    let on_upload = {
        let session = session.clone();
        let load = load.clone();
        move |ev: leptos::ev::Event| {
            let input = event_target::<web_sys::HtmlInputElement>(&ev);
            let Some(list) = input.files() else { return };
            let Some(file) = list.get(0) else { return };
            let session = session.clone();
            let load = load.clone();
            spawn_local(async move {
                let name = file.name();
                let content_type = {
                    let t = file.type_();
                    if t.is_empty() {
                        "application/octet-stream".to_string()
                    } else {
                        t
                    }
                };
                let buffer = match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
                    Ok(b) => b,
                    Err(_) => {
                        set_error.set(Some("upload failed".to_string()));
                        return;
                    }
                };
                let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
                let encoded = base64_encode(&bytes);
                match api::upload_file(&session, &name, &content_type, &encoded).await {
                    Ok(_) => load(),
                    Err(e) => set_error.set(Some(err_text(&e, "upload failed"))),
                }
            });
        }
    };

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <label class="upload">
                Upload a file
                <input type="file" on:change=on_upload />
            </label>
            {move || {
                files
                    .get()
                    .is_empty()
                    .then(|| view! { <p class="muted">No files yet.</p> })
            }}
            <ul class="entries">
                {move || {
                    files
                        .get()
                        .into_iter()
                        .map(|f| {
                            let id = f.item_id.to_hex();
                            let selected = initial_file_id.as_deref() == Some(id.as_str());
                            let meta = format!(
                                "{} · {} bytes · {:?}",
                                f.content_type, f.size, f.state
                            );
                            view! {
                                <li class=if selected { "entry selected" } else { "entry" }>
                                    <div class="entry-main">
                                        <span>{f.name.clone()}</span>
                                        <span class="muted">{meta}</span>
                                    </div>
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()
                }}
            </ul>
        </div>
    }
}

/* ------------------------------------------------ search */

#[component]
pub fn SearchPane(nav: crate::app::Nav) -> impl IntoView {
    let session = session();
    let (text, set_text) = signal(String::new());
    let (results, set_results) = signal(Vec::<SearchResultView>::new());
    let (error, set_error) = signal(Option::<String>::None);

    let run = {
        let session = session.clone();
        Arc::new(move || {
            let session = session.clone();
            let text_now = text.get_untracked();
            spawn_local(async move {
                match api::search(&session, &text_now).await {
                    Ok(result) => {
                        set_results.set(result.results);
                        set_error.set(None);
                    }
                    Err(e) => set_error.set(Some(err_text(&e, "search failed"))),
                }
            });
        })
    };

    view! {
        <div class="surface">
            <div class="search-box">
                <input
                    prop:value=move || text.get()
                    on:input=move |ev| set_text.set(event_target_value(&ev))
                    on:keydown={
                        let run = run.clone();
                        move |ev: leptos::ev::KeyboardEvent| {
                            if ev.key() == "Enter" {
                                run();
                            }
                        }
                    }
                    placeholder="Search — try type:Task or a title word"
                />
                <button on:click={
                    let run = run.clone();
                    move |_| run()
                }>Search</button>
            </div>
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <ul class="entries">
                {move || {
                    results
                        .get()
                        .into_iter()
                        .map(|r| {
                            let nav_row = nav.clone();
                            let drag_pane = PaneState::item(&r.item_id);
                            let drag_title = r.title.clone();
                            let begin_drag = nav_row.begin_drag.clone();
                            let open_id = r.item_id.clone();
                            let mut meta = r.item_type.clone();
                            if r.related {
                                meta.push_str(" · related");
                            }
                            if let Some(snippet) = &r.snippet {
                                meta.push_str(&format!(" — {snippet}"));
                            }
                            view! {
                                <li class="entry">
                                    <div
                                        class="entry-main"
                                        on:pointerdown=move |ev| {
                                            (begin_drag)(
                                                drag_pane.clone(),
                                                drag_title.clone(),
                                                ev,
                                            )
                                        }
                                    >
                                        <span>{r.title.clone()}</span>
                                        <span class="muted">{meta}</span>
                                    </div>
                                    <button on:click={
                                        let nav_b = nav.clone();
                                        move |_| (nav_b.open)(PaneState::item(&open_id))
                                    }>Open</button>
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()
                }}
            </ul>
        </div>
    }
}

/* ------------------------------------------------ command menu + keymap overlay */

#[component]
pub fn CommandMenu(close: Callback<()>, open: Callback<PaneState>) -> impl IntoView {
    let session = session();
    let (filter, set_filter) = signal(String::new());
    let (menu, set_menu) = signal(Option::<CommandMenuView>::None);

    // Refetch on every filter change (the React menu's effect
    // is keyed on the filter text).
    let session_fx = session.clone();
    Effect::new(move |_| {
        let filter_now = filter.get();
        let session = session_fx.clone();
        spawn_local(async move {
            if let Ok(m) = api::commands(&session, &filter_now).await {
                set_menu.set(Some(m));
            }
        });
    });

    view! {
        <div class="overlay" on:click=move |_| close.run(())>
            <div class="menu" on:click=|ev: leptos::ev::MouseEvent| ev.stop_propagation()>
                <input
                    autofocus
                    prop:value=move || filter.get()
                    on:input=move |ev| set_filter.set(event_target_value(&ev))
                    placeholder="Type a command or search…"
                />
                {move || {
                    menu.get().map(|menu| {
                        let commands = menu
                            .commands
                            .into_iter()
                            .map(|c| {
                                let session_c = session.clone();
                                let id = c.id.clone();
                                view! {
                                    <li>
                                        <button
                                            disabled=!c.enabled
                                            on:click=move |_| {
                                                if id.starts_with("create-") {
                                                    let ty = if id == "create-task" {
                                                        "Task"
                                                    } else {
                                                        "Document"
                                                    };
                                                    let s = session_c.clone();
                                                    let title = format!(
                                                        "Untitled {}",
                                                        ty.to_lowercase()
                                                    );
                                                    spawn_local(async move {
                                                        if let Ok(item) = api::create_item(
                                                                &s,
                                                                ty,
                                                                &title,
                                                            )
                                                            .await
                                                        {
                                                            open.run(PaneState::item(&item.id));
                                                        }
                                                    });
                                                } else {
                                                    close.run(());
                                                }
                                            }
                                        >
                                            {c.label.clone()}
                                        </button>
                                    </li>
                                }
                            })
                            .collect::<Vec<_>>();
                        let recent = menu
                            .recent
                            .into_iter()
                            .map(|r| {
                                let id = r.item_id.clone();
                                view! {
                                    <li>
                                        <button on:click=move |_| {
                                            open.run(PaneState::item(&id))
                                        }>
                                            {r.title.clone()}
                                            {" "}
                                            <span class="muted">{r.item_type.clone()}</span>
                                        </button>
                                    </li>
                                }
                            })
                            .collect::<Vec<_>>();
                        let people = menu
                            .people
                            .into_iter()
                            .map(|p| {
                                view! {
                                    <li>
                                        {p.display_name.clone()}
                                        {" "}
                                        <span class="muted">{p.email.clone()}</span>
                                    </li>
                                }
                            })
                            .collect::<Vec<_>>();
                        view! {
                            <>
                                <h3>Commands</h3>
                                <ul>{commands}</ul>
                                {(!recent.is_empty())
                                    .then(|| {
                                        view! {
                                            <>
                                                <h3>Recent</h3>
                                                <ul>{recent}</ul>
                                            </>
                                        }
                                    })}
                                {(!people.is_empty())
                                    .then(|| {
                                        view! {
                                            <>
                                                <h3>People</h3>
                                                <ul>{people}</ul>
                                            </>
                                        }
                                    })}
                            </>
                        }
                    })
                }}
            </div>
        </div>
    }
}

#[component]
pub fn KeymapOverlay(close: Callback<()>) -> impl IntoView {
    view! {
        <div class="overlay" on:click=move |_| close.run(())>
            <div
                class="menu keymap"
                on:click=|ev: leptos::ev::MouseEvent| ev.stop_propagation()
            >
                <h3>Go to (g, then a letter)</h3>
                <ul>
                    {GO_TO
                        .iter()
                        .map(|d| {
                            view! {
                                <li>
                                    <kbd>{format!("g {}", d.letter)}</kbd>
                                    {" "}
                                    {d.label}
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()}
                </ul>
                <h3>Shell</h3>
                <ul>
                    {SHELL_BINDINGS
                        .iter()
                        .map(|b| {
                            view! {
                                <li>
                                    <kbd>{b.0}</kbd>
                                    {" "}
                                    {b.1}
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()}
                </ul>
                <h3>Inbox</h3>
                <ul>
                    {INBOX_BINDINGS
                        .iter()
                        .map(|b| {
                            view! {
                                <li>
                                    <kbd>{b.0}</kbd>
                                    {" "}
                                    {b.1}
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()}
                </ul>
                <p class="muted">The keymap is fixed; there is no remapping.</p>
                <button on:click=move |_| close.run(())>Close</button>
            </div>
        </div>
    }
}

/* ------------------------------------------------ panes landing in later slices */

#[component]
fn PortingPane(title: &'static str) -> impl IntoView {
    view! {
        <div class="surface">
            <h2>{title}</h2>
            <p class="muted">This surface is being ported.</p>
        </div>
    }
}

#[component]
pub fn DocumentsPane(initial_document_id: Option<String>) -> impl IntoView {
    let _ = initial_document_id;
    view! { <PortingPane title="Documents" /> }
}

#[component]
pub fn TasksPane(initial_arg: Option<String>) -> impl IntoView {
    let _ = initial_arg;
    view! { <PortingPane title="Tasks" /> }
}

#[component]
pub fn DatabasesPane(initial_database_id: Option<String>) -> impl IntoView {
    let _ = initial_database_id;
    view! { <PortingPane title="Databases" /> }
}

#[component]
pub fn MessagesPane(initial_space_id: Option<String>) -> impl IntoView {
    let _ = initial_space_id;
    view! { <PortingPane title="Messages" /> }
}

#[component]
pub fn MailPane() -> impl IntoView {
    view! { <PortingPane title="Mail" /> }
}

#[component]
pub fn CalendarPane() -> impl IntoView {
    view! { <PortingPane title="Calendar" /> }
}

#[component]
pub fn CrmPane(initial_section: Option<String>) -> impl IntoView {
    let _ = initial_section;
    view! { <PortingPane title="CRM" /> }
}

#[component]
pub fn ImportsPane() -> impl IntoView {
    view! { <PortingPane title="Imports" /> }
}

#[component]
pub fn ExportPane() -> impl IntoView {
    view! { <PortingPane title="Export" /> }
}
