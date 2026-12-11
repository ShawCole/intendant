//! The surface panes (port of the React shell's pane
//! components). Session and navigation arrive by context (the
//! shell provides both); each pane owns its local state and
//! loads through the API client, exactly as the React panes do.
//!
//! Landed so far: Inbox, Files, Search, Documents, Tasks,
//! Databases, Messages, Mail, the command menu and the
//! keymap overlay. The remaining panes render a porting
//! placeholder with their final prop shapes and land in the
//! following slice.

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

/* ------------------------------------------------ documents */

#[component]
pub fn DocumentsPane(initial_document_id: Option<String>) -> impl IntoView {
    let session = session();
    let (documents, set_documents) = signal(Vec::<DocumentView>::new());
    let (open_id, set_open_id) = signal(Option::<String>::None);
    let (draft, set_draft) = signal(String::new());
    let (comment, set_comment) = signal(String::new());
    let (comments, set_comments) = signal(Vec::<DocumentCommentView>::new());
    let (notice, set_notice) = signal(Option::<String>::None);
    let (opened_from_pane, set_opened_from_pane) = signal(Option::<String>::None);

    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        Arc::new(move || {
            let session = session.clone();
            spawn_local(async move {
                match api::documents(&session).await {
                    Ok(result) => set_documents.set(result.documents),
                    Err(_) => set_notice.set(Some("Could not load documents.".to_string())),
                }
            });
        })
    };

    let open: Arc<dyn Fn(String) + Send + Sync> = {
        let session = session.clone();
        Arc::new(move |id: String| {
            let session = session.clone();
            spawn_local(async move {
                if let Ok(read) = api::get_document(&session, &id).await {
                    set_open_id.set(Some(id.clone()));
                    set_draft.set(read.document.body_text);
                    if let Ok(list) = api::document_comments(&session, &id).await {
                        set_comments.set(list.comments);
                    }
                }
            });
        })
    };

    {
        let load = load.clone();
        Effect::new(move |_| {
            load();
        });
    }

    // The pane beside the rail names the document to open
    // (Stage 1.1); open it once the list has loaded.
    {
        let open = open.clone();
        let initial = initial_document_id.clone();
        Effect::new(move |_| {
            let docs = documents.get();
            if let Some(want) = &initial {
                if opened_from_pane.get_untracked().as_ref() != Some(want)
                    && docs.iter().any(|d| &d.id == want)
                {
                    set_opened_from_pane.set(Some(want.clone()));
                    open(want.clone());
                }
            }
        });
    }

    let create: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let load = load.clone();
        let open = open.clone();
        Arc::new(move || {
            let session = session.clone();
            let load = load.clone();
            let open = open.clone();
            spawn_local(async move {
                if let Ok(created) = api::create_document(&session, "", "Untitled body").await {
                    load();
                    open(created.id);
                }
            });
        })
    };

    let save: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let load = load.clone();
        Arc::new(move || {
            let Some(id) = open_id.get_untracked() else { return };
            let session = session.clone();
            let load = load.clone();
            let body = draft.get_untracked();
            spawn_local(async move {
                if api::edit_document(&session, &id, &body).await.is_ok() {
                    load();
                }
            });
        })
    };

    let add_comment: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        Arc::new(move || {
            let Some(id) = open_id.get_untracked() else { return };
            let text = comment.get_untracked().trim().to_string();
            if text.is_empty() {
                return;
            }
            let session = session.clone();
            spawn_local(async move {
                if api::add_document_comment(&session, &id, &text).await.is_ok() {
                    set_comment.set(String::new());
                    if let Ok(list) = api::document_comments(&session, &id).await {
                        set_comments.set(list.comments);
                    }
                }
            });
        })
    };

    view! {
        <div class="surface">
            <h2>Documents</h2>
            {move || notice.get().map(|n| view! { <p class="notice">{n}</p> })}
            <button
                class="nav"
                on:click={
                    let create = create.clone();
                    move |_| create()
                }
            >
                New document
            </button>
            <ul class="entries">
                {move || {
                    let open = open.clone();
                    documents
                        .get()
                        .into_iter()
                        .map(|entry| {
                            let open = open.clone();
                            let id = entry.id.clone();
                            view! {
                                <li class="entry">
                                    <button
                                        class="nav"
                                        on:click=move |_| open(id.clone())
                                    >
                                        <span>
                                            {if entry.name.is_empty() {
                                                "(untitled)".to_string()
                                            } else {
                                                entry.name.clone()
                                            }}
                                        </span>
                                    </button>
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()
                }}
            </ul>
            {move || {
                open_id.get().map(|_| {
                    let save = save.clone();
                    let add_comment = add_comment.clone();
                    view! {
                        <div>
                            <textarea
                                rows="12"
                                cols="60"
                                prop:value=move || draft.get()
                                on:input=move |ev| set_draft.set(event_target_value(&ev))
                            ></textarea>
                            <button class="nav" on:click=move |_| save()>
                                Save body
                            </button>
                            <h3>Discussion</h3>
                            <ul class="entries">
                                {move || {
                                    comments
                                        .get()
                                        .into_iter()
                                        .map(|c| {
                                            view! {
                                                <li class="entry">
                                                    <span>{c.text.clone()}</span>
                                                </li>
                                            }
                                        })
                                        .collect::<Vec<_>>()
                                }}
                            </ul>
                            <input
                                prop:value=move || comment.get()
                                on:input=move |ev| set_comment.set(event_target_value(&ev))
                                placeholder="Add a document-level comment"
                            />
                            <button class="nav" on:click=move |_| add_comment()>
                                Comment
                            </button>
                        </div>
                    }
                })
            }}
        </div>
    }
}

/* ------------------------------------------- Stage 2 adapters
   The database engine's views are the metadata registry the
   Stage 2 components consume: field definitions carrying the
   registry's type names, rows whose cells are typed values.
   These adapters translate the wire shape into the component
   library's FieldDef / RecordData model. Wire value types:
   Text, TextArray, Phone, Select (values arrive typed
   "Choice"), Relation, Currency, DateTime, Number, Boolean. */

fn server_type_name(wire: &str) -> &'static str {
    match wire {
        "Text" => "Text",
        "TextArray" => "Array",
        "Phone" => "Phones",
        "Select" => "Select",
        "Relation" => "Relation",
        "Currency" => "Currency",
        "DateTime" => "DateTime",
        "Date" => "Date",
        "Number" => "Number",
        "Boolean" => "Boolean",
        "RichText" => "RichText",
        "Actor" => "Actor",
        "Json" => "Json",
        "UniqueId" => "UniqueId",
        _ => "Text",
    }
}

pub fn db_field_defs(view: &DatabaseDetailView) -> Vec<crate::crm::FieldDef> {
    view.fields
        .iter()
        .filter(|f| !f.system)
        .map(|f| {
            let mut ty = server_type_name(&f.field_type);
            // The contacts object's emails field is a text array
            // on the wire; its rendered form is the Emails
            // type's.
            if f.name == "emails" {
                ty = "Emails";
            }
            // A domain is the Links type's domain kind, however
            // the wire stores it.
            let is_domain = f.name == "domain";
            crate::crm::FieldDef {
                id: f.id.clone(),
                label: f.label.clone(),
                ty: if is_domain { "Links" } else { ty },
                options: f
                    .options
                    .iter()
                    .filter(|o| o.active)
                    .enumerate()
                    .map(|(j, o)| crate::crm::FieldOption {
                        value: o.value.clone(),
                        label: o.label.clone(),
                        stage: Some(((j % 5) + 1) as u8),
                    })
                    .collect(),
                group: None,
                link_domain: is_domain,
            }
        })
        .collect()
}

pub fn db_records(
    view: &DatabaseDetailView,
    names: &std::collections::HashMap<String, String>,
) -> Vec<crate::crm::RecordData> {
    use serde_json::Value;
    let rel_fields: std::collections::HashSet<&str> = view
        .fields
        .iter()
        .filter(|f| f.field_type == "Relation")
        .map(|f| f.id.as_str())
        .collect();
    view.rows
        .iter()
        .map(|row| {
            let mut values = serde_json::Map::new();
            for f in &view.fields {
                let cell = row.values.get(&f.id);
                let mut v: Value = cell
                    .and_then(|c| c.get("value"))
                    .cloned()
                    .unwrap_or(Value::Null);
                if rel_fields.contains(f.id.as_str()) {
                    // Two sources, one result: the cell itself
                    // carries the linked ids; the row's relations
                    // map (the server's bidirectional view)
                    // carries ids with labels. Prefer the cell's
                    // ids, resolve names from the caller's name
                    // map and the relations map.
                    let mut rel_names: Vec<(String, String)> = Vec::new();
                    if let Some(entries) = row
                        .relations
                        .get(&f.id)
                        .and_then(|r| r.as_array())
                    {
                        for entry in entries {
                            if let Some(s) = entry.as_str() {
                                rel_names.push((
                                    s.to_string(),
                                    names.get(s).cloned().unwrap_or_else(|| s.to_string()),
                                ));
                            } else if let Some(obj) = entry.as_object() {
                                if let Some(variant) = obj.values().next() {
                                    if let Some(target) =
                                        variant.get("target_id").and_then(|t| t.as_str())
                                    {
                                        let label = variant
                                            .get("label")
                                            .and_then(|l| l.as_str())
                                            .map(|l| l.to_string())
                                            .or_else(|| names.get(target).cloned())
                                            .unwrap_or_else(|| target.to_string());
                                        rel_names.push((target.to_string(), label));
                                    }
                                }
                            }
                        }
                    }
                    let cell_ids: Vec<String> = match &v {
                        Value::Array(items) => items
                            .iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect(),
                        _ => Vec::new(),
                    };
                    let ids: Vec<String> = if !cell_ids.is_empty() {
                        cell_ids
                    } else {
                        rel_names.iter().map(|(id, _)| id.clone()).collect()
                    };
                    v = Value::Array(
                        ids.iter()
                            .map(|id| {
                                let name = rel_names
                                    .iter()
                                    .find(|(rid, _)| rid == id)
                                    .map(|(_, n)| n.clone())
                                    .or_else(|| names.get(id).cloned())
                                    .unwrap_or_else(|| id.clone());
                                serde_json::json!({ "id": id, "name": name })
                            })
                            .collect(),
                    );
                } else if f.name == "domain" {
                    if let Some(s) = v.as_str() {
                        if !s.is_empty() {
                            v = serde_json::json!({ "domain": s });
                        }
                    }
                } else if f.field_type == "Currency" {
                    if let Some(o) = v.as_object() {
                        let micros = o
                            .get("micros")
                            .or_else(|| o.get("amount"))
                            .cloned()
                            .unwrap_or(serde_json::json!(0));
                        let code = o
                            .get("code")
                            .or_else(|| o.get("currency"))
                            .and_then(|c| c.as_str())
                            .unwrap_or("USD")
                            .to_string();
                        v = serde_json::json!({ "micros": micros, "code": code });
                    }
                }
                values.insert(f.id.clone(), v);
            }
            crate::crm::RecordData {
                id: row.id.clone(),
                values,
            }
        })
        .collect()
}

pub fn field_id_by_name(view: &DatabaseDetailView, name: &str) -> Option<String> {
    view.fields
        .iter()
        .find(|f| f.name == name)
        .map(|f| f.id.clone())
}

fn err_string(e: &api::ApiError) -> String {
    // The React panes surface String(error) — "Error: " plus
    // the message.
    format!("Error: {}", e.message)
}

/* ------------------------------------------------ databases */

#[component]
pub fn DatabasesPane(initial_database_id: Option<String>) -> impl IntoView {
    let session = session();
    let (database_id, set_database_id) = signal(Option::<String>::None);
    let (data, set_data) = signal(Option::<DatabaseDetailView>::None);
    let (name, set_name) = signal(String::new());
    let (row_label, set_row_label) = signal(String::new());
    let (error, set_error) = signal(Option::<String>::None);
    let (notice, set_notice) = signal(Option::<String>::None);
    let view_state = RwSignal::new(crate::crm::ViewState {
        filters: Vec::new(),
        sort: None,
        hidden_field_ids: Vec::new(),
    });
    let (selected, set_selected) = signal(Vec::<String>::new());

    let load: Arc<dyn Fn(String) + Send + Sync> = {
        let session = session.clone();
        Arc::new(move |id: String| {
            let session = session.clone();
            spawn_local(async move {
                match api::get_database(&session, &id).await {
                    Ok(detail) => {
                        set_data.set(Some(detail));
                        set_error.set(None);
                    }
                    Err(e) => set_error.set(Some(err_string(&e))),
                }
            });
        })
    };

    {
        let load = load.clone();
        Effect::new(move |_| {
            if let Some(id) = &initial_database_id {
                set_database_id.set(Some(id.clone()));
                load(id.clone());
            }
        });
    }

    let create: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let load = load.clone();
        Arc::new(move || {
            let trimmed = name.get_untracked().trim().to_string();
            if trimmed.is_empty() {
                return;
            }
            let session = session.clone();
            let load = load.clone();
            spawn_local(async move {
                match api::create_database(&session, &trimmed).await {
                    Ok(created) => {
                        set_database_id.set(Some(created.id.clone()));
                        load(created.id);
                    }
                    Err(e) => set_error.set(Some(err_string(&e))),
                }
            });
        })
    };

    let add_row: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let load = load.clone();
        Arc::new(move || {
            let (Some(db_id), Some(detail)) =
                (database_id.get_untracked(), data.get_untracked())
            else {
                return;
            };
            let label = row_label.get_untracked().trim().to_string();
            if label.is_empty() {
                return;
            }
            let Some(label_field) = detail
                .fields
                .iter()
                .find(|f| f.id == detail.database.label_field_id)
            else {
                return;
            };
            let field_id = label_field.id.clone();
            let session = session.clone();
            let load = load.clone();
            spawn_local(async move {
                let values = vec![serde_json::json!({
                    "field_id": field_id,
                    "value": { "type": "Text", "value": label },
                })];
                match api::add_database_row(&session, &db_id, values).await {
                    Ok(_) => {
                        set_row_label.set(String::new());
                        load(db_id);
                    }
                    Err(e) => set_error.set(Some(err_string(&e))),
                }
            });
        })
    };

    let view_sig: Signal<crate::crm::ViewState> = view_state.into();
    let selected_sig: Signal<Vec<String>> = selected.into();

    view! {
        <div class="surface">
            <h2>Databases</h2>
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            {move || notice.get().map(|n| view! { <p class="muted">{n}</p> })}
            {move || {
                if data.get().is_some() {
                    return view! { <></> }.into_any();
                }
                let create = create.clone();
                let create_enter = create.clone();
                view! {
                    <div class="row">
                        <crate::crm::TextInput
                            value=name.into()
                            on_change=Callback::new(move |v: String| set_name.set(v))
                            placeholder="New database name".to_string()
                            on_enter=Callback::new(move |_| create_enter())
                        />
                        <crate::components::PrimaryButton on_click=Callback::new(
                            move |_| create(),
                        )>
                            Create database
                        </crate::components::PrimaryButton>
                    </div>
                }
                    .into_any()
            }}
            {move || {
                data.get().map(|detail| {
                    let fields = db_field_defs(&detail);
                    let names: std::collections::HashMap<String, String> = detail
                        .rows
                        .iter()
                        .map(|r| (r.id.clone(), r.label.clone()))
                        .collect();
                    let records = db_records(&detail, &names);
                    let title_field_id = if fields
                        .iter()
                        .any(|f| f.id == detail.database.label_field_id)
                    {
                        detail.database.label_field_id.clone()
                    } else {
                        fields.first().map(|f| f.id.clone()).unwrap_or_default()
                    };
                    let visible_sig: Signal<Vec<crate::crm::RecordData>> = {
                        let records = records.clone();
                        let fields = fields.clone();
                        Signal::derive(move || {
                            crate::crm::apply_view(&records, &fields, &view_state.get())
                        })
                    };
                    let count_sig: Signal<usize> = {
                        let visible_sig = visible_sig;
                        Signal::derive(move || visible_sig.get().len())
                    };
                    let sort_sig: Signal<Option<crate::crm::ViewSort>> =
                        Signal::derive(move || view_state.get().sort);
                    let hidden_key: Signal<String> = Signal::derive(move || {
                        view_state.get().hidden_field_ids.join(",")
                    });
                    let fields_frame = fields.clone();
                    let add_row = add_row.clone();
                    let add_row_enter = add_row.clone();
                    view! {
                        <>
                            <h3>{detail.database.name.clone()}</h3>
                            <div class="stage2-frame">
                                <crate::crm::ViewBar
                                    view_name="All records".to_string()
                                    count=count_sig
                                    fields=fields_frame
                                    view=view_sig
                                    on_view_change=Callback::new(move |v| {
                                        view_state.set(v)
                                    })
                                />
                                {move || {
                                    let _ = hidden_key.get();
                                    let shown: Vec<crate::crm::FieldDef> = fields
                                        .iter()
                                        .filter(|f| {
                                            !view_state
                                                .get_untracked()
                                                .hidden_field_ids
                                                .contains(&f.id)
                                        })
                                        .cloned()
                                        .collect();
                                    view! {
                                        <>
                                            <crate::crm2::DataTable
                                                fields=shown.clone()
                                                records=visible_sig
                                                title_field_id=title_field_id.clone()
                                                sort=sort_sig
                                                on_sort_change=Callback::new(move |s| {
                                                    view_state.update(|v| v.sort = s)
                                                })
                                                selected_ids=selected_sig
                                                on_selection_change=Callback::new(
                                                    move |ids: Vec<String>| set_selected.set(ids),
                                                )
                                                on_add_column=Callback::new(move |_| {
                                                    set_notice.set(Some(
                                                        "Adding a field lands with the data-model surfaces (Stage 5); this database's fields are fixed at creation today."
                                                            .to_string(),
                                                    ))
                                                })
                                            />
                                            <crate::crm::AggregateFooter
                                                fields=shown
                                                records=visible_sig
                                            />
                                        </>
                                    }
                                }}
                            </div>
                            <div class="row">
                                <crate::crm::TextInput
                                    value=row_label.into()
                                    on_change=Callback::new(move |v: String| {
                                        set_row_label.set(v)
                                    })
                                    placeholder="New row label".to_string()
                                    on_enter=Callback::new(move |_| add_row_enter())
                                />
                                <crate::components::PrimaryButton on_click=Callback::new(
                                    move |_| add_row(),
                                )>
                                    Add row
                                </crate::components::PrimaryButton>
                            </div>
                        </>
                    }
                })
            }}
        </div>
    }
}

/* ------------------------------------------------ tasks */

fn task_status_field() -> crate::crm::FieldDef {
    let opt = |value: &str, stage: u8| crate::crm::FieldOption {
        value: value.to_string(),
        label: value.to_string(),
        stage: Some(stage),
    };
    crate::crm::FieldDef {
        id: "status".to_string(),
        label: "Status".to_string(),
        ty: "Select",
        options: vec![
            opt("Not Started", 2),
            opt("In Progress", 3),
            opt("In Review", 4),
            opt("Completed", 5),
            opt("Canceled", 1),
        ],
        group: None,
        link_domain: false,
    }
}

fn task_priority_field() -> crate::crm::FieldDef {
    let opt = |value: &str, stage: u8| crate::crm::FieldOption {
        value: value.to_string(),
        label: value.to_string(),
        stage: Some(stage),
    };
    crate::crm::FieldDef {
        id: "priority".to_string(),
        label: "Priority".to_string(),
        ty: "Select",
        options: vec![
            opt("Low", 2),
            opt("Medium", 3),
            opt("High", 1),
            opt("Urgent", 1),
        ],
        group: None,
        link_domain: false,
    }
}

#[component]
pub fn TasksPane(initial_arg: Option<String>) -> impl IntoView {
    let session = session();
    let (groups, set_groups) = signal(Vec::<TaskGroupView>::new());
    let (projects, set_projects) = signal(Vec::<ProjectView>::new());
    // The pane beside the rail steers this surface (Stage 1.1):
    // a view name picks the form, "project:<id>" filters to one
    // project, anything else is the plain all-tasks list.
    let initial_form = match initial_arg.as_deref() {
        Some("board") => "board",
        Some("timeline") => "timeline",
        _ => "list",
    };
    let (form, set_form) = signal(initial_form);
    let project_id: Option<String> = initial_arg
        .as_deref()
        .and_then(|a| a.strip_prefix("project:"))
        .map(|s| s.to_string());
    let (title, set_title) = signal(String::new());
    let (error, set_error) = signal(Option::<String>::None);
    let project_id_banner = project_id.clone();
    let project_id_filter = project_id;

    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        Arc::new(move || {
            let session = session.clone();
            let group_by = match form.get_untracked() {
                "board" => "status",
                "timeline" => "priority",
                _ => "none",
            };
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    let result = api::tasks(&session, "all", group_by).await?;
                    set_groups.set(result.groups);
                    let proj = api::projects(&session).await?;
                    set_projects.set(proj.projects);
                    Ok(())
                }
                .await;
                if let Err(e) = outcome {
                    set_error.set(Some(e.message));
                }
            });
        })
    };

    {
        let load = load.clone();
        Effect::new(move |_| {
            let _ = form.get();
            load();
        });
    }

    let create: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let load = load.clone();
        Arc::new(move || {
            let trimmed = title.get_untracked().trim().to_string();
            if trimmed.is_empty() {
                return;
            }
            let session = session.clone();
            let load = load.clone();
            spawn_local(async move {
                match api::create_task(&session, &trimmed).await {
                    Ok(_) => {
                        set_title.set(String::new());
                        load();
                    }
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };

    let cycle: Arc<dyn Fn(String, String) + Send + Sync> = {
        let session = session.clone();
        let load = load.clone();
        Arc::new(move |task_id: String, status: String| {
            const ORDER: [&str; 5] = [
                "Not Started",
                "In Progress",
                "In Review",
                "Completed",
                "Canceled",
            ];
            let next = ORDER[ORDER
                .iter()
                .position(|s| *s == status)
                .map(|i| (i + 1) % ORDER.len())
                .unwrap_or(0)];
            let session = session.clone();
            let load = load.clone();
            spawn_local(async move {
                match api::set_task_status(&session, &task_id, next).await {
                    Ok(_) => load(),
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <div class="row">
                {["list", "board", "timeline"]
                    .into_iter()
                    .map(|f| {
                        view! {
                            <button class="nav" on:click=move |_| set_form.set(f)>
                                {f}
                            </button>
                        }
                    })
                    .collect::<Vec<_>>()}
            </div>
            <div class="row">
                <input
                    prop:value=move || title.get()
                    on:input=move |ev| set_title.set(event_target_value(&ev))
                    on:keydown={
                        let create = create.clone();
                        move |ev: leptos::ev::KeyboardEvent| {
                            if ev.key() == "Enter" {
                                create();
                            }
                        }
                    }
                    placeholder="New task title"
                />
                <button
                    class="nav"
                    on:click={
                        let create = create.clone();
                        move |_| create()
                    }
                >
                    Create task
                </button>
            </div>
            {move || {
                let pid = project_id_banner.clone()?;
                let name = projects
                    .get()
                    .iter()
                    .find(|p| &p.id == &pid)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "the selected project".to_string());
                Some(view! { <p class="muted">Showing tasks in {name}.</p> })
            }}
            {move || {
                let visible_groups: Vec<TaskGroupView> = match &project_id_filter {
                    Some(pid) => groups
                        .get()
                        .into_iter()
                        .map(|mut g| {
                            g.tasks.retain(|t| t.project_id.as_ref() == Some(pid));
                            g
                        })
                        .filter(|g| !g.tasks.is_empty())
                        .collect(),
                    None => groups.get(),
                };
                if form.get() == "board" {
                    let records: Vec<crate::crm::RecordData> = visible_groups
                        .iter()
                        .flat_map(|g| g.tasks.iter())
                        .map(|t| crate::crm::RecordData {
                            id: t.id.clone(),
                            values: serde_json::json!({
                                "title": t.title,
                                "status": t.status,
                                "priority": t.priority,
                            })
                                .as_object()
                                .cloned()
                                .unwrap_or_default(),
                        })
                        .collect();
                    let records_sig: Signal<Vec<crate::crm::RecordData>> =
                        Signal::derive(move || records.clone());
                    let session_b = session.clone();
                    let load_b = load.clone();
                    view! {
                        <div class="stage2-frame">
                            <crate::crm2::KanbanBoard
                                group_field=task_status_field()
                                records=records_sig
                                card_fields=vec![task_priority_field()]
                                title_field_id="title".to_string()
                                on_move=Callback::new(move |(rec, to): (
                                    crate::crm::RecordData,
                                    String,
                                )| {
                                    let session = session_b.clone();
                                    let load = load_b.clone();
                                    spawn_local(async move {
                                        match api::set_task_status(&session, &rec.id, &to)
                                            .await
                                        {
                                            Ok(_) => load(),
                                            Err(e) => set_error.set(Some(e.message)),
                                        }
                                    });
                                })
                            />
                        </div>
                    }
                        .into_any()
                } else {
                    let form_now = form.get();
                    let cycle = cycle.clone();
                    view! {
                        <>
                            {visible_groups
                                .into_iter()
                                .map(|g| {
                                    let cycle = cycle.clone();
                                    view! {
                                        <div>
                                            {(form_now != "list").then(|| {
                                                view! { <h3>{g.label.clone()}</h3> }
                                            })}
                                            <ul class="entries">
                                                {g
                                                    .tasks
                                                    .into_iter()
                                                    .map(|task| {
                                                        let cycle = cycle.clone();
                                                        let meta = match &task.priority {
                                                            Some(p) => {
                                                                format!(
                                                                    "{} · {}",
                                                                    task.status, p
                                                                )
                                                            }
                                                            None => {
                                                                format!(
                                                                    "{} · priority unset",
                                                                    task.status
                                                                )
                                                            }
                                                        };
                                                        view! {
                                                            <li class="entry">
                                                                <div class="entry-main">
                                                                    <span>{task.title.clone()}</span>
                                                                    <span class="muted">{meta}</span>
                                                                </div>
                                                                <button
                                                                    class="nav"
                                                                    on:click=move |_| {
                                                                        cycle(
                                                                            task.id.clone(),
                                                                            task.status.clone(),
                                                                        )
                                                                    }
                                                                >
                                                                    Advance
                                                                </button>
                                                            </li>
                                                        }
                                                    })
                                                    .collect::<Vec<_>>()}
                                            </ul>
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </>
                    }
                        .into_any()
                }
            }}
            <h3>Projects</h3>
            <ul class="entries">
                {move || {
                    projects
                        .get()
                        .into_iter()
                        .map(|proj| {
                            view! {
                                <li class="entry">
                                    <div class="entry-main">
                                        <span>{proj.name.clone()}</span>
                                        <span class="muted">{proj.status.clone()}</span>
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

/* ------------------------------------------------ messages */

#[component]
pub fn MessagesPane(initial_space_id: Option<String>) -> impl IntoView {
    let session = session();
    let (spaces, set_spaces) = signal(Vec::<SpaceView>::new());
    let (directory, set_directory) = signal(Vec::<SpaceView>::new());
    let (selected, set_selected) = signal(Option::<String>::None);
    let (messages, set_messages) = signal(Vec::<MessageView>::new());
    let (draft, set_draft) = signal(String::new());
    let (channel_name, set_channel_name) = signal(String::new());
    let (thread, set_thread) = signal(Option::<ThreadView>::None);
    let (notice, set_notice) = signal(Option::<String>::None);

    let load_spaces: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let initial = initial_space_id.clone();
        Arc::new(move || {
            let session = session.clone();
            let initial = initial.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    let mine = api::messaging_spaces(&session).await?;
                    let all = api::messaging_directory(&session).await?;
                    set_spaces.set(mine.spaces.clone());
                    set_directory.set(all.spaces);
                    if selected.get_untracked().is_none() && !mine.spaces.is_empty() {
                        // The pane beside the rail names the
                        // space to open (Stage 1.1); without
                        // one, the first space stands.
                        let preferred = match &initial {
                            Some(want)
                                if mine.spaces.iter().any(|s| &s.id == want) =>
                            {
                                want.clone()
                            }
                            _ => mine.spaces[0].id.clone(),
                        };
                        set_selected.set(Some(preferred));
                    }
                    Ok(())
                }
                .await;
                if outcome.is_err() {
                    set_notice.set(Some("Could not load spaces.".to_string()));
                }
            });
        })
    };

    let load_messages: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        Arc::new(move || {
            let Some(space_id) = selected.get_untracked() else { return };
            let session = session.clone();
            spawn_local(async move {
                match api::space_messages(&session, &space_id, None).await {
                    Ok(result) => set_messages.set(result.messages),
                    Err(_) => {
                        set_notice.set(Some("Could not load messages.".to_string()))
                    }
                }
            });
        })
    };

    {
        let load_spaces = load_spaces.clone();
        Effect::new(move |_| {
            load_spaces();
        });
    }
    {
        let load_messages = load_messages.clone();
        Effect::new(move |_| {
            let _ = selected.get();
            load_messages();
        });
    }

    let send: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let load_messages = load_messages.clone();
        Arc::new(move || {
            let Some(space_id) = selected.get_untracked() else { return };
            let text = draft.get_untracked().trim().to_string();
            if text.is_empty() {
                return;
            }
            let session = session.clone();
            let load_messages = load_messages.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    api::send_message(&session, &space_id, &text, None).await?;
                    set_draft.set(String::new());
                    load_messages();
                    api::mark_space_read(&session, &space_id).await?;
                    Ok(())
                }
                .await;
                if outcome.is_err() {
                    set_notice.set(Some("Message was not sent.".to_string()));
                }
            });
        })
    };

    let open_thread: Arc<dyn Fn(MessageView) + Send + Sync> = {
        let session = session.clone();
        Arc::new(move |message: MessageView| {
            let session = session.clone();
            spawn_local(async move {
                match api::message_thread(&session, &message.id).await {
                    Ok(t) => set_thread.set(Some(t)),
                    Err(_) => {
                        set_notice.set(Some("Could not open the thread.".to_string()))
                    }
                }
            });
        })
    };

    let create_channel: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let load_spaces = load_spaces.clone();
        Arc::new(move || {
            let name = channel_name.get_untracked().trim().to_string();
            if name.is_empty() {
                return;
            }
            let session = session.clone();
            let load_spaces = load_spaces.clone();
            spawn_local(async move {
                if api::create_channel(&session, &name, "team").await.is_ok() {
                    set_channel_name.set(String::new());
                    load_spaces();
                }
            });
        })
    };

    let session_dir = session.clone();
    let load_spaces_dir = load_spaces.clone();
    let session_sel = session.clone();
    let open_thread_v = open_thread.clone();
    let load_messages_v = load_messages.clone();
    let send_v = send.clone();
    let load_spaces_v = load_spaces.clone();

    view! {
        <div class="surface">
            <h2>Messages</h2>
            {move || notice.get().map(|n| view! { <p class="notice">{n}</p> })}
            <div class="row">
                <input
                    prop:value=move || channel_name.get()
                    on:input=move |ev| set_channel_name.set(event_target_value(&ev))
                    on:keydown={
                        let create_channel = create_channel.clone();
                        move |ev: leptos::ev::KeyboardEvent| {
                            if ev.key() == "Enter" {
                                create_channel();
                            }
                        }
                    }
                    placeholder="New channel name"
                />
                <button
                    on:click={
                        let create_channel = create_channel.clone();
                        move |_| create_channel()
                    }
                >
                    Create channel
                </button>
            </div>
            <ul class="list">
                {move || {
                    spaces
                        .get()
                        .into_iter()
                        .map(|space| {
                            let id = space.id.clone();
                            view! {
                                <li>
                                    <button
                                        class="nav"
                                        on:click=move |_| set_selected.set(Some(id.clone()))
                                    >
                                        {space.name.clone()}
                                        {if space.archived { " (archived)" } else { "" }}
                                        {space
                                            .unread_count
                                            .filter(|n| *n > 0)
                                            .map(|n| {
                                                view! { <span class="badge">{n}</span> }
                                            })}
                                    </button>
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()
                }}
            </ul>
            {move || {
                let mine = spaces.get();
                let joinable: Vec<SpaceView> = directory
                    .get()
                    .into_iter()
                    .filter(|d| !mine.iter().any(|s| s.id == d.id))
                    .collect();
                (!joinable.is_empty()).then(|| {
                    let session_j = session_dir.clone();
                    let load_spaces = load_spaces_dir.clone();
                    view! {
                        <>
                            <h3>Directory</h3>
                            <ul class="list">
                                {joinable
                                    .into_iter()
                                    .map(|space| {
                                        let session = session_j.clone();
                                        let load_spaces = load_spaces.clone();
                                        let id = space.id.clone();
                                        view! {
                                            <li>
                                                {space.name.clone()} " "
                                                <button on:click=move |_| {
                                                    let session = session.clone();
                                                    let load_spaces = load_spaces.clone();
                                                    let id = id.clone();
                                                    spawn_local(async move {
                                                        if api::join_space(&session, &id)
                                                            .await
                                                            .is_ok()
                                                        {
                                                            load_spaces();
                                                        }
                                                    });
                                                }>Join</button>
                                            </li>
                                        }
                                    })
                                    .collect::<Vec<_>>()}
                            </ul>
                        </>
                    }
                })
            }}
            {move || {
                selected.get().map(|selected_id| {
                    let open_thread = open_thread_v.clone();
                    let load_messages = load_messages_v.clone();
                    let send = send_v.clone();
                    let load_spaces = load_spaces_v.clone();
                    let session_m = session_sel.clone();
                    let session_msgs = session_m.clone();
                    view! {
                        <>
                            <ul class="list">
                                {move || {
                                    let open_thread = open_thread.clone();
                                    let load_messages = load_messages.clone();
                                    let session_r = session_msgs.clone();
                                    messages
                                        .get()
                                        .into_iter()
                                        .map(|message| {
                                            let open_thread = open_thread.clone();
                                            let load_messages = load_messages.clone();
                                            let session_r = session_r.clone();
                                            let author: String = message
                                                .author_id
                                                .chars()
                                                .take(8)
                                                .collect();
                                            let thread_button = (message.reply_count > 0)
                                                .then(|| {
                                                    let open_thread = open_thread.clone();
                                                    let message_for_thread = message.clone();
                                                    let label = if message.collapsed_count > 0 {
                                                        format!(
                                                            "Thread ({}, {} more)",
                                                            message.reply_count,
                                                            message.collapsed_count
                                                        )
                                                    } else {
                                                        format!(
                                                            "Thread ({})",
                                                            message.reply_count
                                                        )
                                                    };
                                                    view! {
                                                        <button on:click=move |_| {
                                                            open_thread(message_for_thread.clone())
                                                        }>
                                                            {label}
                                                        </button>
                                                    }
                                                });
                                            view! {
                                                <li>
                                                    <span class="mono">{author}</span> " "
                                                    {if message.deleted {
                                                        view! { <em>Message deleted</em> }.into_any()
                                                    } else {
                                                        view! { <>{message.text.clone()}</> }
                                                            .into_any()
                                                    }}
                                                    {message
                                                        .edited_at
                                                        .map(|_| {
                                                            view! {
                                                                <span class="muted">" (edited)"</span>
                                                            }
                                                        })} " "
                                                    {message
                                                        .reactions
                                                        .iter()
                                                        .map(|r| {
                                                            let session = session_r.clone();
                                                            let load_messages = load_messages
                                                                .clone();
                                                            let mid = message.id.clone();
                                                            let symbol = r.symbol.clone();
                                                            let label = format!(
                                                                "{} {}",
                                                                r.symbol, r.count
                                                            );
                                                            view! {
                                                                <button on:click=move |_| {
                                                                    let session = session.clone();
                                                                    let load_messages = load_messages
                                                                        .clone();
                                                                    let mid = mid.clone();
                                                                    let symbol = symbol.clone();
                                                                    spawn_local(async move {
                                                                        if api::react_to_message(
                                                                                &session,
                                                                                &mid,
                                                                                &symbol,
                                                                            )
                                                                            .await
                                                                            .is_ok()
                                                                        {
                                                                            load_messages();
                                                                        }
                                                                    });
                                                                }>
                                                                    {label}
                                                                </button>
                                                            }
                                                        })
                                                        .collect::<Vec<_>>()}
                                                    <button on:click={
                                                        let session = session_r.clone();
                                                        let load_messages = load_messages.clone();
                                                        let mid = message.id.clone();
                                                        move |_| {
                                                            let session = session.clone();
                                                            let load_messages = load_messages
                                                                .clone();
                                                            let mid = mid.clone();
                                                            spawn_local(async move {
                                                                if api::react_to_message(
                                                                        &session,
                                                                        &mid,
                                                                        "👍",
                                                                    )
                                                                    .await
                                                                    .is_ok()
                                                                {
                                                                    load_messages();
                                                                }
                                                            });
                                                        }
                                                    }>
                                                        {"👍"}
                                                    </button>
                                                    {thread_button}
                                                </li>
                                            }
                                        })
                                        .collect::<Vec<_>>()
                                }}
                            </ul>
                            {move || {
                                thread.get().map(|t| {
                                    view! {
                                        <div>
                                            <h3>Thread</h3>
                                            <p>{t.root.text.clone()}</p>
                                            <ul class="list">
                                                {t
                                                    .replies
                                                    .iter()
                                                    .map(|reply| {
                                                        view! {
                                                            <li>{reply.text.clone()}</li>
                                                        }
                                                    })
                                                    .collect::<Vec<_>>()}
                                            </ul>
                                            <button on:click=move |_| set_thread.set(None)>
                                                Close thread
                                            </button>
                                        </div>
                                    }
                                })
                            }}
                            <div class="row">
                                <input
                                    prop:value=move || draft.get()
                                    on:input=move |ev| {
                                        set_draft.set(event_target_value(&ev))
                                    }
                                    placeholder="Write a message (drafts stay on this device)"
                                    on:keydown={
                                        let send = send.clone();
                                        move |ev: leptos::ev::KeyboardEvent| {
                                            if ev.key() == "Enter" {
                                                send();
                                            }
                                        }
                                    }
                                />
                                <button
                                    on:click={
                                        let send = send.clone();
                                        move |_| send()
                                    }
                                >
                                    Send
                                </button>
                                <button on:click={
                                    let session = session_m.clone();
                                    let load_spaces = load_spaces.clone();
                                    let selected_id = selected_id.clone();
                                    move |_| {
                                        let session = session.clone();
                                        let load_spaces = load_spaces.clone();
                                        let selected_id = selected_id.clone();
                                        spawn_local(async move {
                                            if api::mark_space_read(&session, &selected_id)
                                                .await
                                                .is_ok()
                                            {
                                                load_spaces();
                                            }
                                        });
                                    }
                                }>
                                    Mark read
                                </button>
                            </div>
                        </>
                    }
                })
            }}
        </div>
    }
}

/* ------------------------------------------------ mail */

/// The wire string for a serde snake_case enum — exactly what
/// the React pane renders for these fields.
fn wire_str<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(s)) => s,
        Ok(other) => other.to_string(),
        Err(_) => String::new(),
    }
}

type ActFuture = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<(), api::ApiError>>>,
>;

#[component]
pub fn MailPane() -> impl IntoView {
    let session = session();
    let (connections, set_connections) =
        signal(Vec::<intendant_core_domain::syncprov::ProviderConnection>::new());
    let (streams, set_streams) = signal(
        std::collections::HashMap::<
            String,
            Vec<intendant_core_domain::syncprov::SyncStream>,
        >::new(),
    );
    let (threads, set_threads) =
        signal(Vec::<intendant_core_domain::mail::MailThreadView>::new());
    let (open_thread, set_open_thread) =
        signal(Option::<MailThreadReadResponse>::None);
    let (drafts, set_drafts) =
        signal(Vec::<intendant_core_domain::mail::MailDraft>::new());
    let (sensitivity, set_sensitivity) = signal("conservative".to_string());
    let (account, set_account) = signal(String::new());
    let (to, set_to) = signal(String::new());
    let (subject, set_subject) = signal(String::new());
    let (body_text, set_body_text) = signal(String::new());
    let (error, set_error) = signal(Option::<String>::None);

    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        Arc::new(move || {
            let session = session.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    let conns = api::provider_connections(&session).await?;
                    let thread_list = api::mail_threads(&session).await?;
                    let draft_list = api::mail_drafts(&session).await?;
                    let sens = api::classification_sensitivity(&session).await?;
                    set_connections.set(conns.connections.clone());
                    set_threads.set(thread_list.threads);
                    set_drafts.set(draft_list.drafts);
                    set_sensitivity.set(wire_str(&sens.sensitivity));
                    let mut stream_map = std::collections::HashMap::new();
                    for conn in &conns.connections {
                        let result =
                            api::connection_streams(&session, &conn.id.to_hex())
                                .await?;
                        stream_map.insert(conn.id.to_hex(), result.streams);
                    }
                    set_streams.set(stream_map);
                    Ok(())
                }
                .await;
                if let Err(e) = outcome {
                    set_error.set(Some(e.message));
                }
            });
        })
    };

    {
        let load = load.clone();
        Effect::new(move |_| {
            load();
        });
    }

    // Every mail action runs, then the pane reloads; a failure
    // surfaces as the pane's error line.
    let act: Arc<dyn Fn(ActFuture) + Send + Sync> = {
        let load = load.clone();
        Arc::new(move |fut: ActFuture| {
            let load = load.clone();
            spawn_local(async move {
                match fut.await {
                    Ok(()) => load(),
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };

    let session_conns = session.clone();
    let session_threads = session.clone();
    let session_drafts = session.clone();
    let act_conns = act.clone();
    let act_threads = act.clone();
    let act_drafts = act.clone();
    let act_save = act.clone();
    let act_class = act.clone();

    let connect: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let act = act.clone();
        Arc::new(move || {
            let session = session.clone();
            let act = act.clone();
            let account_now = account.get_untracked();
            act(Box::pin(async move {
                api::connect_provider(
                    &session,
                    serde_json::json!({
                        "kind": "mail",
                        "account": account_now,
                        "scope": ["INBOX"],
                        "credential_ref": "vault:mail",
                    }),
                )
                .await?;
                Ok(())
            }));
        })
    };

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <h3>Accounts</h3>
            {move || {
                connections
                    .get()
                    .is_empty()
                    .then(|| view! { <p class="muted">No provider accounts connected.</p> })
            }}
            <ul class="entries">
                {move || {
                    let streams_now = streams.get();
                    connections
                        .get()
                        .into_iter()
                        .map(|conn| {
                            let conn_streams = streams_now
                                .get(&conn.id.to_hex())
                                .cloned()
                                .unwrap_or_default();
                            let meta = {
                                let mut m = wire_str(&conn.state);
                                if conn.source_disconnected {
                                    m.push_str(" · source disconnected");
                                }
                                if conn.parse_failures > 0 {
                                    m.push_str(&format!(
                                        " · {} unparseable",
                                        conn.parse_failures
                                    ));
                                }
                                m
                            };
                            let act_s = act_conns.clone();
                            let act_d = act_conns.clone();
                            let session_d = session_conns.clone();
                            let conn_id_d = conn.id.to_hex();
                            view! {
                                <li class="entry">
                                    <div class="entry-main">
                                        <span>
                                            {format!(
                                                "{} ({})",
                                                conn.external_account,
                                                wire_str(&conn.kind),
                                            )}
                                        </span>
                                        <span class="muted">{meta}</span>
                                    </div>
                                    {conn_streams
                                        .into_iter()
                                        .map(|stream| {
                                            let act = act_s.clone();
                                            let session = session_conns.clone();
                                            let stream_id = stream.id.to_hex();
                                            let mut smeta = format!(
                                                "{}: {}",
                                                stream.external_object_id,
                                                wire_str(&stream.state),
                                            );
                                            if !stream.backfill_complete {
                                                smeta.push_str(" · backfill incomplete");
                                            }
                                            if let Some(err) = &stream.last_error {
                                                smeta.push_str(&format!(" · last error: {err}"));
                                            }
                                            view! {
                                                <div class="entry-main">
                                                    <span class="muted">{smeta}</span>
                                                    <button on:click=move |_| {
                                                        let session = session.clone();
                                                        let stream_id = stream_id.clone();
                                                        act(Box::pin(async move {
                                                            api::run_backfill(&session, &stream_id)
                                                                .await?;
                                                            Ok(())
                                                        }));
                                                    }>
                                                        Sync
                                                    </button>
                                                </div>
                                            }
                                        })
                                        .collect::<Vec<_>>()}
                                    {(conn.state
                                        == intendant_core_domain::syncprov::ConnectionState::Connected)
                                        .then(|| {
                                            view! {
                                                <button on:click=move |_| {
                                                    let session = session_d.clone();
                                                    let conn_id_d = conn_id_d.clone();
                                                    act_d(Box::pin(async move {
                                                        api::disconnect_provider(
                                                                &session,
                                                                &conn_id_d,
                                                            )
                                                            .await?;
                                                        Ok(())
                                                    }));
                                                }>
                                                    Disconnect
                                                </button>
                                            }
                                        })}
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()
                }}
            </ul>
            <div class="composer">
                <input
                    placeholder="account email"
                    prop:value=move || account.get()
                    on:input=move |ev| set_account.set(event_target_value(&ev))
                    on:keydown={
                        let connect = connect.clone();
                        move |ev: leptos::ev::KeyboardEvent| {
                            if ev.key() == "Enter" {
                                connect();
                            }
                        }
                    }
                />
                <button
                    on:click={
                        let connect = connect.clone();
                        move |_| connect()
                    }
                >
                    Connect mail account
                </button>
            </div>
            <h3>Threads</h3>
            {move || {
                threads
                    .get()
                    .is_empty()
                    .then(|| view! { <p class="muted">No mail threads yet.</p> })
            }}
            <ul class="entries">
                {move || {
                    threads
                        .get()
                        .into_iter()
                        .map(|view| {
                            let act = act_threads.clone();
                            let session = session_threads.clone();
                            let item_id = view.thread.item_id.to_hex();
                            let subject = if view.thread.subject.is_empty() {
                                "(no subject)".to_string()
                            } else {
                                view.thread.subject.clone()
                            };
                            let mut meta = view.thread.folder.clone();
                            if view.sync_partial {
                                meta.push_str(" · sync partial");
                            }
                            if view.source_disconnected {
                                meta.push_str(" · source disconnected");
                            }
                            view! {
                                <li class="entry">
                                    <div class="entry-main">
                                        <button
                                            class="linklike"
                                            on:click=move |_| {
                                                let session = session.clone();
                                                let item_id = item_id.clone();
                                                act(Box::pin(async move {
                                                    let result = api::mail_thread(
                                                            &session,
                                                            &item_id,
                                                        )
                                                        .await?;
                                                    set_open_thread.set(Some(result));
                                                    Ok(())
                                                }));
                                            }
                                        >
                                            {subject}
                                        </button>
                                        <span class="muted">{meta}</span>
                                    </div>
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()
                }}
            </ul>
            {move || {
                open_thread.get().map(|open| {
                    view! {
                        <div class="thread-read">
                            <h4>{open.thread.subject.clone()}</h4>
                            {open
                                .messages
                                .iter()
                                .map(|message| {
                                    view! {
                                        <div class="entry">
                                            <div class="entry-main">
                                                <span>{message.from.clone()}</span>
                                                <span class="muted">
                                                    {wire_str(&message.direction)}
                                                </span>
                                            </div>
                                            <p>{message.body.clone()}</p>
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                })
            }}
            <h3>Drafts</h3>
            {move || {
                drafts
                    .get()
                    .into_iter()
                    .map(|draft| {
                        let mut meta = String::new();
                        if draft.author_is_agent {
                            meta.push_str("agent-authored");
                        }
                        if let Some(err) = &draft.last_send_error {
                            meta.push_str(&format!(" · last error: {err}"));
                        }
                        if draft.send_blocked {
                            meta.push_str(" · send blocked: outcome unresolved");
                        }
                        let act_a = act_drafts.clone();
                        let act_s = act_drafts.clone();
                        let session_a = session_drafts.clone();
                        let session_s = session_drafts.clone();
                        let id_a = draft.id.to_hex();
                        let id_s = draft.id.to_hex();
                        view! {
                            <div class="entry">
                                <div class="entry-main">
                                    <span>
                                        {format!(
                                            "{} → {}",
                                            draft.subject,
                                            draft.to.join(", "),
                                        )}
                                    </span>
                                    <span class="muted">{meta}</span>
                                </div>
                                {draft
                                    .author_is_agent
                                    .then(|| {
                                        view! {
                                            <button on:click=move |_| {
                                                let session = session_a.clone();
                                                let id_a = id_a.clone();
                                                act_a(Box::pin(async move {
                                                    api::approve_draft(&session, &id_a).await?;
                                                    Ok(())
                                                }));
                                            }>
                                                Approve
                                            </button>
                                        }
                                    })}
                                <button on:click=move |_| {
                                    let session = session_s.clone();
                                    let id_s = id_s.clone();
                                    act_s(Box::pin(async move {
                                        api::send_draft(&session, &id_s).await?;
                                        Ok(())
                                    }));
                                }>
                                    Send
                                </button>
                            </div>
                        }
                    })
                    .collect::<Vec<_>>()}
            }
            <div class="composer">
                <input
                    placeholder="to"
                    prop:value=move || to.get()
                    on:input=move |ev| set_to.set(event_target_value(&ev))
                />
                <input
                    placeholder="subject"
                    prop:value=move || subject.get()
                    on:input=move |ev| set_subject.set(event_target_value(&ev))
                />
                <textarea
                    placeholder="body"
                    prop:value=move || body_text.get()
                    on:input=move |ev| set_body_text.set(event_target_value(&ev))
                ></textarea>
                <button
                    disabled=move || connections.get().is_empty()
                    on:click={
                        let act = act_save.clone();
                        let session = session.clone();
                        move |_| {
                            let Some(first) = connections.get_untracked().first().cloned()
                            else {
                                return;
                            };
                            let session = session.clone();
                            let act = act.clone();
                            let body = serde_json::json!({
                                "connection_id": first.id.to_hex(),
                                "to": to
                                    .get_untracked()
                                    .split(',')
                                    .map(|part| part.trim().to_string())
                                    .filter(|part| !part.is_empty())
                                    .collect::<Vec<_>>(),
                                "subject": subject.get_untracked(),
                                "body": body_text.get_untracked(),
                            });
                            act(Box::pin(async move {
                                api::create_draft(&session, body).await?;
                                set_to.set(String::new());
                                set_subject.set(String::new());
                                set_body_text.set(String::new());
                                Ok(())
                            }));
                        }
                    }
                >
                    Save draft
                </button>
            </div>
            <h3>Classification</h3>
            <label class="theme-picker">
                Sensitivity
                <select
                    prop:value=move || sensitivity.get()
                    on:change={
                        let act = act_class.clone();
                        let session = session.clone();
                        move |ev| {
                            let value = event_target_value(&ev);
                            let session = session.clone();
                            act(Box::pin(async move {
                                api::set_classification_sensitivity(&session, &value)
                                    .await?;
                                Ok(())
                            }));
                        }
                    }
                >
                    <option value="off">Off</option>
                    <option value="conservative">Conservative</option>
                    <option value="aggressive">Aggressive</option>
                </select>
            </label>
        </div>
    }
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
