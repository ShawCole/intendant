//! The surface panes (port of the React shell's pane
//! components). Session and navigation arrive by context (the
//! shell provides both); each pane owns its local state and
//! loads through the API client, exactly as the React panes do.
//!
//! All thirteen panes are ported, plus the command menu
//! and the keymap overlay.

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

/// A pipeline reference for the CRM sidebar and pane,
/// mapped from the server's pipeline record (the list now
/// comes from GET /api/crm/pipelines; the device-local list
/// this replaces is gone).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct PipelineRef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub stages: Vec<String>,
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

    // Futures this pane spawns may complete after the pane has
    // been swapped away; their completions must not touch this
    // pane's state once it is gone (a read of disposed state
    // traps the wasm runtime). The load entry points check this
    // flag first — the same discipline as the listener rule in
    // entry 230.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let load = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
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
                    .then(|| view! { <p class="pane-empty">Nothing here.</p> })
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

    // Futures this pane spawns may complete after the pane has
    // been swapped away; their completions must not touch this
    // pane's state once it is gone (a read of disposed state
    // traps the wasm runtime). The load entry points check this
    // flag first — the same discipline as the listener rule in
    // entry 230.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let load = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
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
                    .then(|| view! { <p class="pane-empty">No files yet.</p> })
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
    // The focus timeout below outlives this component if the
    // menu closes within 30 ms of opening; the closure checks
    // this flag before touching the input ref (a read of
    // disposed state traps the wasm runtime).
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }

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

    let menu_ref = NodeRef::<leptos::html::Div>::new();
    let input_ref = NodeRef::<leptos::html::Input>::new();
    // Focus the search input on open (the CreateMenuModal
    // pattern): without it, keystrokes land on the rail button
    // that opened the menu and the arrow keys never arrive.
    Effect::new(move |_| {
        let alive = alive.clone();
        let cb = Closure::once(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            if let Some(input) = input_ref.get() {
                let _ = input.focus();
            }
        });
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                30,
            );
        }
        cb.forget();
    });
    // Arrow keys move focus among the menu's enabled buttons;
    // Enter then activates the focused row natively. From the
    // search input, ArrowDown steps into the list.
    let on_menu_key = move |ev: leptos::ev::KeyboardEvent| {
        let key = ev.key();
        if key != "ArrowDown" && key != "ArrowUp" {
            return;
        }
        let Some(div) = menu_ref.get() else { return };
        let Ok(list) = div.query_selector_all("button:not([disabled])") else {
            return;
        };
        let count = list.length() as i32;
        if count == 0 {
            return;
        }
        let document = web_sys::window()
            .and_then(|w| w.document())
            .expect("document");
        let active = document.active_element();
        let mut index: i32 = -1;
        for i in 0..count {
            if let Some(el) = list.item(i as u32) {
                if let Some(a) = &active {
                    if el.is_same_node(Some(a.as_ref())) {
                        index = i;
                        break;
                    }
                }
            }
        }
        let next = if key == "ArrowDown" {
            (index + 1).min(count - 1)
        } else {
            (index - 1).max(0)
        };
        if let Some(el) = list.item(next as u32) {
            if let Ok(html_el) = el.dyn_into::<web_sys::HtmlElement>() {
                ev.prevent_default();
                let _ = html_el.focus();
            }
        }
    };

    view! {
        <div class="overlay" on:click=move |_| close.run(())>
            <div
                class="menu"
                node_ref=menu_ref
                on:click=|ev: leptos::ev::MouseEvent| ev.stop_propagation()
                on:keydown=on_menu_key
            >
                <input
                    node_ref=input_ref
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
                                                    let s = session_c.clone();
                                                    if id == "create-task" {
                                                        spawn_local(async move {
                                                            let _ = api::create_task(
                                                                &s,
                                                                "Untitled task",
                                                            )
                                                            .await;
                                                            open.run(PaneState::surface(
                                                                "tasks",
                                                            ));
                                                        });
                                                    } else {
                                                        spawn_local(async move {
                                                            if let Ok(doc) =
                                                                api::create_document(
                                                                    &s,
                                                                    "Untitled document",
                                                                    "",
                                                                )
                                                                .await
                                                            {
                                                                open.run(PaneState::with_arg(
                                                                    "documents",
                                                                    &doc.id,
                                                                ));
                                                            }
                                                        });
                                                    }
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
                                let kind = r.item_type.clone();
                                view! {
                                    <li>
                                        <button on:click=move |_| {
                                            if kind == "Document" {
                                                open.run(PaneState::with_arg(
                                                    "documents",
                                                    &id,
                                                ));
                                            } else if kind == "Task" {
                                                open.run(PaneState::surface("tasks"));
                                            } else {
                                                open.run(PaneState::item(&id));
                                            }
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
                <button class="keymap-close" on:click=move |_| close.run(())>Close</button>
            </div>
        </div>
    }
}

/* ------------------------------------------------ panes landing in later slices */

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

    // Futures this pane spawns may complete after the pane has
    // been swapped away; their completions must not touch this
    // pane's state once it is gone (a read of disposed state
    // traps the wasm runtime). The load entry points check this
    // flag first — the same discipline as the listener rule in
    // entry 230.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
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
                class="nav primary"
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
                            <button class="nav primary" on:click=move |_| save()>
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

    // Futures this pane spawns may complete after the pane has
    // been swapped away; their completions must not touch this
    // pane's state once it is gone (a read of disposed state
    // traps the wasm runtime). The load entry points check this
    // flag first — the same discipline as the listener rule in
    // entry 230.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let load: Arc<dyn Fn(String) + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move |id: String| {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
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

    // Futures this pane spawns may complete after the pane has
    // been swapped away; their completions must not touch this
    // pane's state once it is gone (a read of disposed state
    // traps the wasm runtime). The load entry points check this
    // flag first — the same discipline as the listener rule in
    // entry 230.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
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
                    class="nav primary"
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

    // Futures this pane spawns may complete after the pane has
    // been swapped away; their completions must not touch this
    // pane's state once it is gone (a read of disposed state
    // traps the wasm runtime). The load entry points check this
    // flag first — the same discipline as the listener rule in
    // entry 230.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let load_spaces: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let initial = initial_space_id.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            let initial = initial.clone();
            let alive = alive.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    let mine = api::messaging_spaces(&session).await?;
                    let all = api::messaging_directory(&session).await?;
                    if alive.load(Ordering::Relaxed) {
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
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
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
                <button class="primary"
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
                                                                <button class="chip" on:click=move |_| {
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
                                                    <button class="chip" on:click={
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

    // Futures this pane spawns may complete after the pane has
    // been swapped away; their completions must not touch this
    // pane's state once it is gone (a read of disposed state
    // traps the wasm runtime). The load entry points check this
    // flag first — the same discipline as the listener rule in
    // entry 230.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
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
                    .then(|| view! { <p class="pane-empty">No provider accounts connected.</p> })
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
                <button class="primary"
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
                    .then(|| view! { <p class="pane-empty">No mail threads yet.</p> })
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

/* ------------------------------------------------ calendar */

fn iso_string(millis: i64) -> String {
    // JavaScript's Date.toISOString(): UTC, millisecond
    // precision, trailing Z.
    let days = millis.div_euclid(86_400_000);
    let rem = millis.rem_euclid(86_400_000);
    // civil-from-days (Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    let hh = rem / 3_600_000;
    let mm = (rem % 3_600_000) / 60_000;
    let ss = (rem % 60_000) / 1000;
    let ms = rem % 1000;
    format!("{year:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{ms:03}Z")
}

#[component]
pub fn CalendarPane() -> impl IntoView {
    let session = session();
    let (connections, set_connections) =
        signal(Vec::<intendant_core_domain::syncprov::ProviderConnection>::new());
    let (events, set_events) =
        signal(Vec::<intendant_core_domain::calendar::CalendarEventRec>::new());
    let (links, set_links) =
        signal(Vec::<intendant_core_domain::calendar::BookingLinkRec>::new());
    let (slots, set_slots) =
        signal(std::collections::HashMap::<String, Vec<(i64, i64)>>::new());
    let (account, set_account) = signal(String::new());
    let (guest_name, set_guest_name) = signal(String::new());
    let (guest_email, set_guest_email) = signal(String::new());
    let (error, set_error) = signal(Option::<String>::None);

    let now = js_sys::Date::now() as i64;
    let day_start = (now / 86_400_000) * 86_400_000;

    // Futures this pane spawns may complete after the pane has
    // been swapped away; their completions must not touch this
    // pane's state once it is gone (a read of disposed state
    // traps the wasm runtime). The load entry points check this
    // flag first — the same discipline as the listener rule in
    // entry 230.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    let conns = api::provider_connections(&session).await?;
                    let evts = api::calendar_events(
                        &session,
                        day_start - 86_400_000,
                        day_start + 7 * 86_400_000,
                    )
                    .await?;
                    set_connections.set(
                        conns
                            .connections
                            .into_iter()
                            .filter(|c| {
                                c.kind
                                    == intendant_core_domain::syncprov::ProviderKind::Calendar
                            })
                            .collect(),
                    );
                    set_events.set(evts.events);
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
                        "kind": "calendar",
                        "account": account_now,
                        "scope": ["CAL1"],
                        "credential_ref": "vault:cal",
                    }),
                )
                .await?;
                Ok(())
            }));
        })
    };

    let act_events = act.clone();
    let act_links = act.clone();
    let act_create = act.clone();
    let session_links = session.clone();
    let session_create = session.clone();

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <h3>Calendars</h3>
            {move || {
                connections
                    .get()
                    .is_empty()
                    .then(|| view! { <p class="pane-empty">No calendars connected.</p> })
            }}
            <ul class="entries">
                {move || {
                    connections
                        .get()
                        .into_iter()
                        .map(|conn| {
                            let mut meta = wire_str(&conn.state);
                            if conn.source_disconnected {
                                meta.push_str(" · source disconnected (booking paused)");
                            }
                            view! {
                                <li class="entry">
                                    <div class="entry-main">
                                        <span>{conn.external_account.clone()}</span>
                                        <span class="muted">{meta}</span>
                                    </div>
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
                <button class="primary"
                    on:click={
                        let connect = connect.clone();
                        move |_| connect()
                    }
                >
                    Connect calendar
                </button>
            </div>
            <h3>Events</h3>
            {move || {
                events
                    .get()
                    .is_empty()
                    .then(|| view! { <p class="pane-empty">No events in range.</p> })
            }}
            <ul class="entries">
                {move || {
                    events
                        .get()
                        .into_iter()
                        .map(|event| {
                            let act = act_events.clone();
                            let session = session.clone();
                            let item_id = event.item_id.to_hex();
                            let mut meta = format!(
                                "{} · {}",
                                iso_string(event.start_ms),
                                wire_str(&event.state),
                            );
                            if let Some(flag) = &event.association_flag {
                                meta.push_str(&format!(" · association flagged: {flag}"));
                            }
                            view! {
                                <li class="entry">
                                    <div class="entry-main">
                                        <span>{event.title.clone()}</span>
                                        <span class="muted">{meta}</span>
                                    </div>
                                    <button on:click=move |_| {
                                        let session = session.clone();
                                        let item_id = item_id.clone();
                                        act(Box::pin(async move {
                                            api::cancel_event(&session, &item_id).await?;
                                            Ok(())
                                        }));
                                    }>
                                        Cancel
                                    </button>
                                </li>
                            }
                        })
                        .collect::<Vec<_>>()
                }}
            </ul>
            <h3>Booking links</h3>
            {move || {
                let slots_now = slots.get();
                links
                    .get()
                    .into_iter()
                    .map(|link| {
                        let act_show = act_links.clone();
                        let act_pause = act_links.clone();
                        let act_book = act_links.clone();
                        let session_show = session_links.clone();
                        let session_pause = session_links.clone();
                        let session_book = session_links.clone();
                        let link_id = link.item_id.to_hex();
                        let link_slots = slots_now.get(&link_id).cloned().unwrap_or_default();
                        let paused = link.paused;
                        view! {
                            <div class="entry">
                                <div class="entry-main">
                                    <span>
                                        {format!(
                                            "{} ({}, {} min)",
                                            link.title,
                                            wire_str(&link.kind),
                                            link.duration_minutes,
                                        )}
                                    </span>
                                    <span class="muted">
                                        {if paused { "paused" } else { "live" }}
                                    </span>
                                </div>
                                <button on:click={
                                    let link_id = link_id.clone();
                                    move |_| {
                                        let session = session_show.clone();
                                        let link_id = link_id.clone();
                                        act_show(Box::pin(async move {
                                            let result = api::booking_slots(
                                                    &session,
                                                    &link_id,
                                                    day_start,
                                                )
                                                .await?;
                                            set_slots.update(|prev| {
                                                prev.insert(link_id.clone(), result.slots);
                                            });
                                            Ok(())
                                        }));
                                    }
                                }>
                                    {"Show today's slots"}
                                </button>
                                <button on:click={
                                    let link_id = link_id.clone();
                                    move |_| {
                                        let session = session_pause.clone();
                                        let link_id = link_id.clone();
                                        act_pause(Box::pin(async move {
                                            api::pause_booking_link(&session, &link_id, !paused)
                                                .await?;
                                            Ok(())
                                        }));
                                    }
                                }>
                                    {if paused { "Resume" } else { "Pause" }}
                                </button>
                                {link_slots
                                    .into_iter()
                                    .map(|(start, end)| {
                                        let act = act_book.clone();
                                        let session = session_book.clone();
                                        let link_id = link_id.clone();
                                        view! {
                                            <div class="entry-main">
                                                <span class="muted">
                                                    {format!(
                                                        "{} – {}",
                                                        iso_string(start),
                                                        iso_string(end),
                                                    )}
                                                </span>
                                                <button on:click=move |_| {
                                                    let session = session.clone();
                                                    let link_id = link_id.clone();
                                                    act(Box::pin(async move {
                                                        let outcome = api::book_slot(
                                                                &session,
                                                                &link_id,
                                                                serde_json::json!({
                                                                    "start_ms": start,
                                                                    "guest_name": guest_name
                                                                        .get_untracked(),
                                                                    "guest_email": guest_email
                                                                        .get_untracked(),
                                                                }),
                                                            )
                                                            .await?;
                                                        if let Some(flag) = &outcome
                                                            .booking
                                                            .association_flag
                                                        {
                                                            set_error.set(Some(format!(
                                                                "booked; CRM association flagged: {flag}"
                                                            )));
                                                        }
                                                        Ok(())
                                                    }));
                                                }>
                                                    Book as guest
                                                </button>
                                            </div>
                                        }
                                    })
                                    .collect::<Vec<_>>()}
                            </div>
                        }
                    })
                    .collect::<Vec<_>>()
            }}
            <div class="composer">
                <input
                    placeholder="guest name"
                    prop:value=move || guest_name.get()
                    on:input=move |ev| set_guest_name.set(event_target_value(&ev))
                />
                <input
                    placeholder="guest email"
                    prop:value=move || guest_email.get()
                    on:input=move |ev| set_guest_email.set(event_target_value(&ev))
                />
                <button
                    disabled=move || connections.get().is_empty()
                    on:click=move |_| {
                        let Some(first) = connections.get_untracked().first().cloned()
                        else {
                            return;
                        };
                        let session = session_create.clone();
                        let act = act_create.clone();
                        act(Box::pin(async move {
                            let result = api::create_booking_link(
                                    &session,
                                    serde_json::json!({
                                        "connection_id": first.id.to_hex(),
                                        "kind": "personal",
                                        "title": "Intro call",
                                        "duration_minutes": 60,
                                        "window_start_minute": 540,
                                        "window_end_minute": 1020,
                                        "weekdays": [0, 1, 2, 3, 4, 5, 6],
                                    }),
                                )
                                .await?;
                            set_links.update(|prev| prev.push(result.link));
                            Ok(())
                        }));
                    }
                >
                    Create booking link
                </button>
            </div>
        </div>
    }
}

/* ------------------------------------------------ crm */

#[derive(Clone)]
struct CrmObjects {
    companies: DatabaseDetailView,
    contacts: DatabaseDetailView,
    opportunities: DatabaseDetailView,
}

/// JavaScript's String(value) for the shapes the CRM pane
/// reads out of record values.
fn js_string(v: &serde_json::Value) -> String {
    use serde_json::Value;
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Array(items) => items
            .iter()
            .map(js_string)
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// A one-shot view handed through a ChildrenFn boundary:
/// the wrapped view renders on the first call and nothing
/// afterwards. For containers whose children must be
/// repeatable while the content is a one-shot composition
/// (the record panel's layout inside the slide-over, whose
/// open signal never toggles within one instance's life —
/// the outer closure rebuilds the panel per record).
fn once_children(
    view: leptos::prelude::AnyView,
) -> leptos::children::ChildrenFn {
    let cell = std::sync::Arc::new(std::sync::Mutex::new(Some(view)));
    std::sync::Arc::new(move || {
        cell.lock()
            .unwrap()
            .take()
            .unwrap_or_else(|| ().into_any())
    })
}

fn scroll_to_id(id: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
    {
        el.scroll_into_view();
    }
}

#[component]
pub fn CrmPane(
    initial_section: Option<String>,
    open: Callback<PaneState>,
) -> impl IntoView {
    let session = session();
    let (objects, set_objects) = signal(Option::<CrmObjects>::None);
    let (gated, set_gated) = signal(false);
    let (offers, set_offers) =
        signal(Vec::<intendant_core_domain::crm::EnrichmentOffer>::new());
    let (error, set_error) = signal(Option::<String>::None);
    let (open_id, set_open_id) = signal(Option::<String>::None);
    let (create_kind, set_create_kind) = signal(Option::<&'static str>::None);
    let (create_error, set_create_error) = signal(Option::<String>::None);
    let (timeline, set_timeline) =
        signal(Vec::<intendant_core_domain::crm::TimelineEntry>::new());
    let company_view = RwSignal::new(crate::crm::ViewState {
        filters: Vec::new(),
        sort: None,
        hidden_field_ids: Vec::new(),
    });
    let opp_view = RwSignal::new(crate::crm::ViewState {
        filters: Vec::new(),
        sort: None,
        hidden_field_ids: Vec::new(),
    });
    let (board_mode, set_board_mode) = signal(false);
    let (pipelines, set_pipelines) = signal(Vec::<PipelineRef>::new());
    let (pipeline_name, set_pipeline_name) = signal(String::new());
    let (pipeline_stages, set_pipeline_stages) =
        signal("New, Qualified, Won".to_string());
    let (pipeline_filter, set_pipeline_filter) = signal(Option::<String>::None);

    // Futures this pane spawns may complete after the pane has
    // been swapped away; their completions must not touch this
    // pane's state once it is gone (a read of disposed state
    // traps the wasm runtime). The load entry points check this
    // flag first — the same discipline as the listener rule in
    // entry 230.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    let list = api::databases(&session).await?;
                    let by_name = |n: &str| {
                        list.databases.iter().find(|d| d.name == n).cloned()
                    };
                    let (Some(c), Some(k), Some(o)) = (
                        by_name("Companies"),
                        by_name("Contacts"),
                        by_name("Opportunities"),
                    ) else {
                        set_gated.set(true);
                        set_objects.set(None);
                        return Ok(());
                    };
                    let cv = api::get_database(&session, &c.id).await?;
                    let kv = api::get_database(&session, &k.id).await?;
                    let ov = api::get_database(&session, &o.id).await?;
                    let q = api::crm_enrichment_queue(&session).await?;
                    set_objects.set(Some(CrmObjects {
                        companies: cv,
                        contacts: kv,
                        opportunities: ov,
                    }));
                    set_offers.set(q.offers);
                    if let Ok(pl) = api::crm_list_pipelines(&session).await {
                        set_pipelines.set(
                            pl.pipelines
                                .iter()
                                .map(|p| PipelineRef {
                                    id: p.id.to_hex(),
                                    name: p.name.clone(),
                                    stages:
                                        p.stages.iter().map(|s| s.label.clone()).collect(),
                                })
                                .collect(),
                        );
                    }
                    set_gated.set(false);
                    set_error.set(None);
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

    // The pane beside the rail steers this surface (Stage
    // 1.1): Sales rows that belong to other surfaces navigate
    // there; the rest scroll their section into view.
    {
        let initial = initial_section.clone();
        Effect::new(move |_| {
            let _ = objects.get();
            let Some(section) = &initial else { return };
            match section.as_str() {
                "tasks" => open.run(PaneState::surface("tasks")),
                "email" => open.run(PaneState::surface("mail")),
                "notes" => open.run(PaneState::surface("documents")),
                "calls" => open.run(PaneState::surface("calendar")),
                "import" => open.run(PaneState::surface("imports")),
                "export" => open.run(PaneState::surface("export")),
                "new-pipeline" => scroll_to_id("crm-pipelines"),
                _ => {
                    if let Some(rest) = section.strip_prefix("pipeline:") {
                        let want = format!("pipeline:{rest}");
                        if let Some(found) = pipelines
                            .get_untracked()
                            .iter()
                            .find(|p| format!("pipeline:{}", p.id) == want)
                        {
                            set_pipeline_filter.set(Some(found.name.clone()));
                        }
                        scroll_to_id("crm-opportunities");
                    } else {
                        scroll_to_id(&format!("crm-{section}"));
                    }
                }
            }
        });
    }

    // The open record's timeline.
    {
        let session_t = session.clone();
        Effect::new(move |_| {
            match open_id.get() {
                None => set_timeline.set(Vec::new()),
                Some(id) => {
                    let session = session_t.clone();
                    spawn_local(async move {
                        match api::crm_timeline(&session, &id).await {
                            Ok(result) => set_timeline.set(result.timeline),
                            Err(_) => set_timeline.set(Vec::new()),
                        }
                    });
                }
            }
        });
    }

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

    let setup: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let load = load.clone();
        Arc::new(move || {
            let session = session.clone();
            let load = load.clone();
            spawn_local(async move {
                match api::crm_setup(&session).await {
                    Ok(_) => load(),
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };

    let create_pipeline: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        Arc::new(move || {
            let stages: Vec<String> = pipeline_stages
                .get_untracked()
                .split(',')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .collect();
            let name = pipeline_name.get_untracked().trim().to_string();
            if name.is_empty() || stages.is_empty() {
                return;
            }
            let session = session.clone();
            spawn_local(async move {
                match api::crm_create_pipeline(&session, &name, stages.clone()).await {
                    Ok(result) => {
                        let next: Vec<PipelineRef> = pipelines
                            .get_untracked()
                            .into_iter()
                            .chain([PipelineRef {
                                id: result.pipeline.id.to_hex(),
                                name: name.clone(),
                                stages,
                            }])
                            .collect();
                        set_pipelines.set(next);
                        set_pipeline_name.set(String::new());
                    }
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };

    let act_main = act.clone();
    let act_panel = act.clone();
    let session_main = session.clone();
    let session_panel = session.clone();
    let session_create = session.clone();
    let load_create = load.clone();
    let company_view_sig: Signal<crate::crm::ViewState> = company_view.into();
    let opp_view_sig: Signal<crate::crm::ViewState> = opp_view.into();
    let pipeline_filter_sig: Signal<Option<String>> = pipeline_filter.into();

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            {move || {
                gated.get().then(|| {
                    let setup = setup.clone();
                    view! {
                        <div class="cmp-empty-action">
                            <crate::components::EmptyStateFull
                                headline="Set up the CRM to start".to_string()
                                copy="Companies, people and pipelines live in the CRM objects. Set them up to start tracking your relationships."
                                    .to_string()
                            />
                            <crate::components::PrimaryButton on_click=Callback::new(
                                move |_| setup(),
                            )>
                                Set up CRM
                            </crate::components::PrimaryButton>
                        </div>
                    }
                })
            }}
            {move || {
                let objs = objects.get()?;
                let names: std::collections::HashMap<String, String> = [&objs.companies, &objs.contacts, &objs.opportunities]
                    .iter()
                    .flat_map(|view| view.rows.iter().map(|r| (r.id.clone(), r.label.clone())))
                    .collect();
                let company_fields_all = db_field_defs(&objs.companies);
                let company_fields: Vec<crate::crm::FieldDef> = company_fields_all
                    .iter()
                    .filter(|f| f.ty != "Relation")
                    .cloned()
                    .collect();
                let company_records = db_records(&objs.companies, &names);
                let company_title_id = objs.companies.database.label_field_id.clone();
                let people_fields_all = db_field_defs(&objs.contacts);
                let people_fields: Vec<crate::crm::FieldDef> = people_fields_all
                    .iter()
                    .filter(|f| f.ty != "Relation")
                    .cloned()
                    .collect();
                let people_records = db_records(&objs.contacts, &names);
                let people_title_id = objs.contacts.database.label_field_id.clone();
                let opp_fields_all = db_field_defs(&objs.opportunities);
                let opp_records_raw = db_records(&objs.opportunities, &names);
                let opp_stage_id = field_id_by_name(&objs.opportunities, "stage");
                let opp_pipeline_id = field_id_by_name(&objs.opportunities, "pipeline");
                let opp_stage_values: Vec<String> = {
                    let mut seen: Vec<String> = Vec::new();
                    if let Some(stage_id) = &opp_stage_id {
                        for r in &opp_records_raw {
                            let v = js_string(&r.get(stage_id));
                            if !v.is_empty() && !seen.contains(&v) {
                                seen.push(v);
                            }
                        }
                    }
                    seen
                };
                let opp_fields: Vec<crate::crm::FieldDef> = opp_fields_all
                    .iter()
                    .map(|f| {
                        if opp_stage_id.as_ref() == Some(&f.id) {
                            let mut f2 = f.clone();
                            f2.ty = "Select";
                            f2.options = opp_stage_values
                                .iter()
                                .enumerate()
                                .map(|(i, v)| crate::crm::FieldOption {
                                    value: v.clone(),
                                    label: v.clone(),
                                    stage: Some(((i % 5) + 1) as u8),
                                })
                                .collect();
                            f2
                        } else {
                            f.clone()
                        }
                    })
                    .collect();
                let opp_title_id = objs.opportunities.database.label_field_id.clone();
                let stage_field = field_id_by_name(&objs.companies, "stage")
                    .and_then(|id| company_fields_all.iter().find(|f| f.id == id).cloned());

                let company_records_sig: Signal<Vec<crate::crm::RecordData>> = {
                    let records = company_records.clone();
                    Signal::derive(move || records.clone())
                };
                let visible_companies_sig: Signal<Vec<crate::crm::RecordData>> = {
                    let records = company_records.clone();
                    let fields = company_fields_all.clone();
                    Signal::derive(move || {
                        crate::crm::apply_view(&records, &fields, &company_view.get())
                    })
                };
                let company_count_sig: Signal<usize> = {
                    let visible = visible_companies_sig;
                    Signal::derive(move || visible.get().len())
                };
                let company_sort_sig: Signal<Option<crate::crm::ViewSort>> =
                    Signal::derive(move || company_view.get().sort);
                let company_hidden_key: Signal<String> = Signal::derive(move || {
                    company_view.get().hidden_field_ids.join(",")
                });
                let people_records_sig: Signal<Vec<crate::crm::RecordData>> = {
                    let records = people_records.clone();
                    Signal::derive(move || records.clone())
                };
                let opp_records_sig: Signal<Vec<crate::crm::RecordData>> = {
                    let raw = opp_records_raw.clone();
                    let pipeline_id = opp_pipeline_id.clone();
                    Signal::derive(move || {
                        match pipeline_filter.get() {
                            Some(filter) => raw
                                .iter()
                                .filter(|r| {
                                    pipeline_id.as_ref().map(|pid| {
                                        js_string(&r.get(pid)) == filter
                                    }) == Some(true)
                                })
                                .cloned()
                                .collect(),
                            None => raw.clone(),
                        }
                    })
                };
                let visible_opps_sig: Signal<Vec<crate::crm::RecordData>> = {
                    let records_sig = opp_records_sig;
                    let fields = opp_fields.clone();
                    Signal::derive(move || {
                        crate::crm::apply_view(&records_sig.get(), &fields, &opp_view.get())
                    })
                };
                let opp_count_sig: Signal<usize> = {
                    let visible = visible_opps_sig;
                    Signal::derive(move || visible.get().len())
                };
                let opp_sort_sig: Signal<Option<crate::crm::ViewSort>> =
                    Signal::derive(move || opp_view.get().sort);
                let opp_hidden_key: Signal<String> = Signal::derive(move || {
                    opp_view.get().hidden_field_ids.join(",")
                });

                let act_board = act_main.clone();
                let act_enrich = act_main.clone();
                let session_board = session_main.clone();
                let session_enrich = session_main.clone();
                let company_fields_frame = company_fields_all.clone();
                let opp_fields_frame = opp_fields.clone();
                let stage_field_for_board = stage_field.clone();
                let board_card_fields: Vec<crate::crm::FieldDef> = match &stage_field {
                    Some(sf) => company_fields
                        .iter()
                        .filter(|f| f.id != sf.id)
                        .cloned()
                        .collect(),
                    None => company_fields.clone(),
                };

                Some(view! {
                    <>
                        <h3 id="crm-companies">Companies</h3>
                        <div class="row">
                            <crate::components::SecondaryButton on_click=Callback::new(
                                move |_| set_board_mode.update(|v| *v = !*v),
                            )>
                                {move || if board_mode.get() { "Show table" } else { "Show board" }}
                            </crate::components::SecondaryButton>
                            <crate::components::PrimaryButton
                                icon="plus"
                                on_click=Callback::new(move |_| {
                                    set_create_error.set(None);
                                    set_create_kind.set(Some("company"));
                                })
                            >
                                New company
                            </crate::components::PrimaryButton>
                        </div>
                        {move || {
                            let company_fields = company_fields.clone();
                            let company_title_id = company_title_id.clone();
                            if board_mode.get() {
                                if let Some(sf) = &stage_field_for_board {
                                    let act = act_board.clone();
                                    let session = session_board.clone();
                                    return view! {
                                        <div class="stage2-frame">
                                            <crate::crm2::KanbanBoard
                                                group_field=sf.clone()
                                                records=company_records_sig
                                                card_fields=board_card_fields.clone()
                                                title_field_id=company_title_id.clone()
                                                on_move=Callback::new(move |(rec, to): (
                                                    crate::crm::RecordData,
                                                    String,
                                                )| {
                                                    let session = session.clone();
                                                    act(Box::pin(async move {
                                                        api::crm_set_stage(
                                                                &session,
                                                                &rec.id,
                                                                Some(&to),
                                                            )
                                                            .await?;
                                                        Ok(())
                                                    }));
                                                })
                                                on_open_record=Callback::new(move |rec: crate::crm::RecordData| {
                                                    set_open_id.set(Some(rec.id.clone()))
                                                })
                                            />
                                        </div>
                                    }
                                        .into_any();
                                }
                            }
                            let fields_frame = company_fields_frame.clone();
                            view! {
                                <div class="stage2-frame">
                                    <crate::crm::ViewBar
                                        view_name="All Companies".to_string()
                                        count=company_count_sig
                                        fields=fields_frame
                                        view=company_view_sig
                                        on_view_change=Callback::new(move |v| {
                                            company_view.set(v)
                                        })
                                    />
                                    {move || {
                                        let _ = company_hidden_key.get();
                                        let shown: Vec<crate::crm::FieldDef> = company_fields
                                            .iter()
                                            .filter(|f| {
                                                !company_view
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
                                                    records=visible_companies_sig
                                                    title_field_id=company_title_id.clone()
                                                    sort=company_sort_sig
                                                    on_sort_change=Callback::new(move |s| {
                                                        company_view.update(|v| v.sort = s)
                                                    })
                                                    on_open_record=Callback::new(
                                                        move |rec: crate::crm::RecordData| {
                                                            set_open_id.set(Some(rec.id.clone()))
                                                        },
                                                    )
                                                />
                                                <crate::crm::AggregateFooter
                                                    fields=shown
                                                    records=visible_companies_sig
                                                />
                                            </>
                                        }
                                    }}
                                </div>
                            }
                                .into_any()
                        }}

                        <h3 id="crm-people">People</h3>
                        <div class="row">
                            <crate::components::PrimaryButton
                                icon="plus"
                                on_click=Callback::new(move |_| {
                                    set_create_error.set(None);
                                    set_create_kind.set(Some("contact"));
                                })
                            >
                                New person
                            </crate::components::PrimaryButton>
                        </div>
                        <div class="stage2-frame">
                            <crate::crm2::DataTable
                                fields=people_fields.clone()
                                records=people_records_sig
                                title_field_id=people_title_id.clone()
                            />
                            <crate::crm::AggregateFooter
                                fields=people_fields.clone()
                                records=people_records_sig
                            />
                        </div>

                        <h3 id="crm-opportunities">Opportunities</h3>
                        <div class="row">
                            <crate::components::PrimaryButton
                                icon="plus"
                                on_click=Callback::new(move |_| {
                                    set_create_error.set(None);
                                    set_create_kind.set(Some("opportunity"));
                                })
                            >
                                New opportunity
                            </crate::components::PrimaryButton>
                            {move || {
                                let ps = pipelines.get();
                                (!ps.is_empty()).then(|| {
                                    let options: Vec<crate::crm::FieldOption> = ps
                                        .iter()
                                        .map(|p| crate::crm::FieldOption::new(&p.name, &p.name))
                                        .collect();
                                    view! {
                                        <crate::crm::SelectField
                                            value=pipeline_filter_sig
                                            options=options
                                            on_change=Callback::new(move |v: Option<String>| {
                                                set_pipeline_filter.set(v)
                                            })
                                            variant="pill"
                                            placeholder="All pipelines"
                                        />
                                    }
                                })
                            }}
                        </div>
                        <div class="stage2-frame">
                            <crate::crm::ViewBar
                                view_name="Pipeline".to_string()
                                count=opp_count_sig
                                fields=opp_fields_frame
                                view=opp_view_sig
                                on_view_change=Callback::new(move |v| opp_view.set(v))
                            />
                            {move || {
                                let _ = opp_hidden_key.get();
                                let shown: Vec<crate::crm::FieldDef> = opp_fields
                                    .iter()
                                    .filter(|f| {
                                        !opp_view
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
                                            records=visible_opps_sig
                                            title_field_id=opp_title_id.clone()
                                            sort=opp_sort_sig
                                            on_sort_change=Callback::new(move |s| {
                                                opp_view.update(|v| v.sort = s)
                                            })
                                            on_add_column=Callback::new(move |_| {
                                                set_error.set(Some(
                                                    "Adding a field lands with the data-model surfaces (Stage 5)."
                                                        .to_string(),
                                                ))
                                            })
                                            row_numbers=true
                                        />
                                        <crate::crm::AggregateFooter
                                            fields=shown
                                            records=visible_opps_sig
                                        />
                                    </>
                                }
                            }}
                        </div>

                        <h3 id="crm-pipelines">Pipelines</h3>
                        <div class="row">
                            <crate::crm::TextInput
                                value=pipeline_name.into()
                                on_change=Callback::new(move |v: String| {
                                    set_pipeline_name.set(v)
                                })
                                placeholder="Pipeline name".to_string()
                            />
                            <crate::crm::TextInput
                                value=pipeline_stages.into()
                                on_change=Callback::new(move |v: String| {
                                    set_pipeline_stages.set(v)
                                })
                                placeholder="Stages, comma separated".to_string()
                            />
                            <crate::components::PrimaryButton on_click=Callback::new(
                                {
                                    let create_pipeline = create_pipeline.clone();
                                    move |_| create_pipeline()
                                },
                            )>
                                Create pipeline
                            </crate::components::PrimaryButton>
                        </div>
                        {move || {
                            let ps = pipelines.get();
                            if ps.is_empty() {
                                view! {
                                    <crate::components::InlineEmptyText>
                                        No pipelines yet
                                    </crate::components::InlineEmptyText>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <ul class="entries">
                                        {ps
                                            .into_iter()
                                            .map(|p| {
                                                view! {
                                                    <li class="entry">
                                                        <div class="entry-main">
                                                            <span>{p.name.clone()}</span>
                                                            <span class="muted">
                                                                {p.stages.join(" → ")}
                                                            </span>
                                                        </div>
                                                    </li>
                                                }
                                            })
                                            .collect::<Vec<_>>()}
                                    </ul>
                                }
                                    .into_any()
                            }
                        }}

                        {move || {
                            let list = offers.get();
                            (!list.is_empty()).then(|| {
                                view! {
                                    <>
                                        <h3 id="crm-enrichment">Enrichment review queue</h3>
                                        {list
                                            .into_iter()
                                            .map(|offer| {
                                                let act = act_enrich.clone();
                                                let session = session_enrich.clone();
                                                let offer_id = offer.id.to_hex();
                                                view! {
                                                    <div class="entry">
                                                        <span class="muted">
                                                            {format!(
                                                                "{} from {}",
                                                                offer.field_name, offer.source,
                                                            )}
                                                        </span>
                                                        <crate::components::SecondaryButton on_click=Callback::new(
                                                            move |_| {
                                                                let session = session.clone();
                                                                let offer_id = offer_id.clone();
                                                                act(Box::pin(async move {
                                                                    api::crm_apply_enrichment(
                                                                            &session,
                                                                            &offer_id,
                                                                        )
                                                                        .await?;
                                                                    Ok(())
                                                                }));
                                                            },
                                                        )>
                                                            Accept value
                                                        </crate::components::SecondaryButton>
                                                    </div>
                                                }
                                            })
                                            .collect::<Vec<_>>()}
                                    </>
                                }
                            })
                        }}
                    </>
                })
            }}
            {move || {
                let objs = objects.get()?;
                let open_rec_id = open_id.get()?;
                let names: std::collections::HashMap<String, String> = [&objs.companies, &objs.contacts, &objs.opportunities]
                    .iter()
                    .flat_map(|view| view.rows.iter().map(|r| (r.id.clone(), r.label.clone())))
                    .collect();
                let company_fields_all = db_field_defs(&objs.companies);
                let company_records = db_records(&objs.companies, &names);
                let record = company_records.iter().find(|r| r.id == open_rec_id)?.clone();
                let visible_companies = crate::crm::apply_view(
                    &company_records,
                    &company_fields_all,
                    &company_view.get_untracked(),
                );
                let open_index = visible_companies
                    .iter()
                    .position(|r| r.id == record.id)
                    .map(|i| i as i64)
                    .unwrap_or(-1);
                let company_title_id = objs.companies.database.label_field_id.clone();
                let title = {
                    let t = js_string(&record.get(&company_title_id));
                    if t.is_empty() { "Record".to_string() } else { t }
                };
                let stage_field = field_id_by_name(&objs.companies, "stage")
                    .and_then(|id| company_fields_all.iter().find(|f| f.id == id).cloned());
                let last_interaction_id = field_id_by_name(&objs.companies, "lastInteraction");
                let open_last = last_interaction_id
                    .as_ref()
                    .and_then(|id| record.get(id).as_i64());
                let entries = timeline.get();
                let latest = entries.iter().max_by_key(|e| e.at).cloned();
                let meta = open_last.map(|ms| {
                    let mut m = format!(
                        "Last interacted {}",
                        crate::crm::format_date_value(&serde_json::json!(ms), true),
                    );
                    if let Some(l) = &latest {
                        m.push_str(&format!(" · via {}", l.source));
                    }
                    m
                });
                let domain_id = field_id_by_name(&objs.companies, "domain");
                let domain_label = domain_id
                    .as_ref()
                    .and_then(|id| record.get(id).get("domain").and_then(|d| d.as_str()).map(|s| s.to_string()))
                    .unwrap_or_else(|| "No domain".to_string());
                let people_records = db_records(&objs.contacts, &names);
                let people_title_id = objs.contacts.database.label_field_id.clone();
                let linked_people: Vec<crate::crm::LinkedRecord> = {
                    let company_rel_id = field_id_by_name(&objs.contacts, "company");
                    let contacts_rel_id = field_id_by_name(&objs.companies, "contacts");
                    let mut out: Vec<crate::crm::LinkedRecord> = Vec::new();
                    if let Some(crid) = &contacts_rel_id {
                        out.extend(crate::crm::as_linked_records(&record.get(crid)));
                    }
                    if let Some(crid) = &company_rel_id {
                        for p in &people_records {
                            if crate::crm::as_linked_records(&p.get(crid))
                                .iter()
                                .any(|x| x.id == record.id)
                            {
                                let name = js_string(&p.get(&people_title_id));
                                out.push(crate::crm::LinkedRecord {
                                    id: p.id.clone(),
                                    name: if name.is_empty() { p.id.clone() } else { name },
                                });
                            }
                        }
                    }
                    let mut seen = std::collections::HashSet::new();
                    out.into_iter()
                        .filter(|x| seen.insert(x.id.clone()))
                        .collect()
                };
                let linked_opps: Vec<crate::crm::LinkedRecord> = {
                    let opp_company_id = field_id_by_name(&objs.opportunities, "company");
                    let opp_title_id = objs.opportunities.database.label_field_id.clone();
                    let opp_records = db_records(&objs.opportunities, &names);
                    match opp_company_id {
                        Some(ocid) => opp_records
                            .iter()
                            .filter(|o| {
                                crate::crm::as_linked_records(&o.get(&ocid))
                                    .iter()
                                    .any(|x| x.id == record.id)
                            })
                            .map(|o| {
                                let name = js_string(&o.get(&opp_title_id));
                                crate::crm::LinkedRecord {
                                    id: o.id.clone(),
                                    name: if name.is_empty() { o.id.clone() } else { name },
                                }
                            })
                            .collect(),
                        None => Vec::new(),
                    }
                };
                let general_fields: Vec<crate::crm::FieldDef> = company_fields_all
                    .iter()
                    .filter(|f| f.ty != "Relation" && f.ty != "Select")
                    .cloned()
                    .collect();
                let record_for_stage = record.clone();
                let act_stage = act_panel.clone();
                let session_stage = session_panel.clone();
                let record_for_general = record.clone();
                let act_general = act_panel.clone();
                let session_general = session_panel.clone();
                let visible_for_nav = visible_companies.clone();
                let visible_for_prev = visible_companies.clone();
                let header_name = js_string(&record.get(&company_title_id));
                let header = match meta {
                    Some(meta_text) => view! {
                        <crate::crm2::RecordHeader
                            name=header_name
                            meta=meta_text
                            quick_actions=vec![
                            crate::crm2::QuickAction {
                                label: domain_label,
                                icon: Some("globe"),
                            },
                            crate::crm2::QuickAction {
                                label: "Email".to_string(),
                                icon: Some("mail"),
                            },
                            crate::crm2::QuickAction {
                                label: "Task".to_string(),
                                icon: Some("tasks"),
                            },
                        ]
                        />
                    }
                        .into_any(),
                    None => view! {
                        <crate::crm2::RecordHeader
                            name=header_name
                            quick_actions=vec![
                                crate::crm2::QuickAction {
                                    label: domain_label.clone(),
                                    icon: Some("globe"),
                                },
                                crate::crm2::QuickAction {
                                    label: "Email".to_string(),
                                    icon: Some("mail"),
                                },
                                crate::crm2::QuickAction {
                                    label: "Task".to_string(),
                                    icon: Some("tasks"),
                                },
                            ]
                        />
                    }
                        .into_any(),
                };
                let actions = view! {
                    <crate::crm2::RecordIconCluster
                        has_prev={open_index > 0}
                        has_next={
                            open_index >= 0
                                && (open_index as usize)
                                    < visible_for_nav.len().saturating_sub(1)
                        }
                        on_prev=Callback::new(move |_| {
                            if open_index > 0 {
                                if let Some(prev) = visible_for_prev.get((open_index - 1) as usize) {
                                    set_open_id.set(Some(prev.id.clone()));
                                }
                            }
                        })
                        on_next=Callback::new(move |_| {
                            if open_index >= 0
                                && (open_index as usize) < visible_for_nav.len().saturating_sub(1)
                            {
                                if let Some(next) = visible_for_nav.get((open_index + 1) as usize) {
                                    set_open_id.set(Some(next.id.clone()));
                                }
                            }
                        })
                    />
                };
                let left = view! {
                    <>
                        <crate::crm2::FieldGroupSection title="General".to_string()>
                            {general_fields
                                .iter()
                                .map(|f| {
                                    let editable = !matches!(
                                        f.ty,
                                        "Relation" | "Actor" | "Formula" | "Files" | "Json"
                                            | "Select"
                                    );
                                    if editable {
                                        let act_cell = act_general.clone();
                                        let session_cell = session_general.clone();
                                        let rec_id = record_for_general.id.clone();
                                        let field_id = f.id.clone();
                                        let field_ty = f.ty;
                                        let cell_commit = Callback::new(
                                            move |v: serde_json::Value| {
                                                let session = session_cell.clone();
                                                let rec_id = rec_id.clone();
                                                let field_id = field_id.clone();
                                                let wire = crate::crm::cell_wire_value(
                                                    field_ty,
                                                    &v,
                                                );
                                                act_cell(Box::pin(async move {
                                                    api::set_cell(
                                                        &session, &rec_id, &field_id, &wire,
                                                    )
                                                    .await?;
                                                    Ok(())
                                                }));
                                            },
                                        );
                                        view! {
                                            <crate::crm2::FieldRow
                                                field=f.clone()
                                                value=record_for_general.get(&f.id)
                                                editable=true
                                                on_commit=cell_commit
                                            />
                                        }
                                            .into_any()
                                    } else {
                                        view! {
                                            <crate::crm2::FieldRow
                                                field=f.clone()
                                                value=record_for_general.get(&f.id)
                                            />
                                        }
                                            .into_any()
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </crate::crm2::FieldGroupSection>
                        {stage_field.map(|sf| {
                            let act = act_stage.clone();
                            let session = session_stage.clone();
                            let rec_id = record_for_stage.id.clone();
                            let stage_commit = Callback::new(
                                move |v: serde_json::Value| {
                                    let session = session.clone();
                                    let rec_id = rec_id.clone();
                                    act(Box::pin(async move {
                                        let stage = match &v {
                                            serde_json::Value::String(s) => {
                                                Some(s.clone())
                                            }
                                            _ => None,
                                        };
                                        api::crm_set_stage(
                                                &session,
                                                &rec_id,
                                                stage.as_deref(),
                                            )
                                            .await?;
                                        Ok(())
                                    }));
                                },
                            );
                            view! {
                                <crate::crm2::FieldGroupSection title="Business".to_string()>
                                    <crate::crm2::FieldRow
                                        field=sf.clone()
                                        value=record_for_stage.get(&sf.id)
                                        editable=true
                                        on_commit=stage_commit.clone()
                                    />
                                </crate::crm2::FieldGroupSection>
                            }
                        })}
                        <crate::crm2::RelationSection
                            title="People".to_string()
                            records=linked_people
                        />
                        <crate::crm2::RelationSection
                            title="Opportunities".to_string()
                            records=linked_opps
                        />
                    </>
                };
                let tab_content: crate::crm2::ViewFn = {
                    let entries = entries.clone();
                    std::sync::Arc::new(move || {
                        if entries.is_empty() {
                            view! {
                                <crate::components::InlineEmptyText>
                                    No interactions yet
                                </crate::components::InlineEmptyText>
                            }
                                .into_any()
                        } else {
                            view! {
                                <div>
                                    {entries
                                        .iter()
                                        .map(|entry| {
                                            view! {
                                                <p class="muted">
                                                    {format!(
                                                        "{} · {} · {}",
                                                        entry.target_kind,
                                                        entry.source,
                                                        crate::crm::format_date_value(
                                                            &serde_json::json!(entry.at),
                                                            true,
                                                        ),
                                                    )}
                                                </p>
                                            }
                                        })
                                        .collect::<Vec<_>>()}
                                </div>
                            }
                                .into_any()
                        }
                    })
                };
                let layout = view! {
                        <crate::crm2::RecordPageLayout
                            header=header
                            left=left.into_any()
                            tabs=vec![
                                crate::shell::RecordTab {
                                    id: "timeline".to_string(),
                                    label: "Timeline".to_string(),
                                },
                                crate::shell::RecordTab {
                                    id: "notes".to_string(),
                                    label: "Notes".to_string(),
                                },
                            ]
                            active_tab=Signal::derive(move || "timeline".to_string())
                            on_tab_select=Callback::new(move |_: String| {})
                            tab_content=tab_content
                            actions=actions.into_any()
                        />
                };
                Some(view! {
                    <crate::crm2::RecordSidePanel
                        open=Signal::derive(move || true)
                        title=title
                        on_close=Callback::new(move |_| set_open_id.set(None))
                        children=once_children(layout.into_any())
                    />
                })
            }}
            {move || {
                let kind = create_kind.get()?;
                let _err_present = create_error.get().is_some();
                let objs = objects.get_untracked()?;
                let names: std::collections::HashMap<String, String> = [&objs.companies, &objs.contacts, &objs.opportunities]
                    .iter()
                    .flat_map(|view| view.rows.iter().map(|r| (r.id.clone(), r.label.clone())))
                    .collect();
                let company_fields_all = db_field_defs(&objs.companies);
                let company_records = db_records(&objs.companies, &names);
                let company_title_id = objs.companies.database.label_field_id.clone();
                let fields: Vec<crate::crm::FieldDef> = match kind {
                    "company" => company_fields_all
                        .iter()
                        .filter(|f| {
                            let fname = objs
                                .companies
                                .fields
                                .iter()
                                .find(|x| x.id == f.id)
                                .map(|x| x.name.as_str())
                                .unwrap_or("");
                            ["name", "domain", "stage"].contains(&fname)
                        })
                        .cloned()
                        .collect(),
                    "contact" => {
                        let company_id = field_id_by_name(&objs.contacts, "company");
                        db_field_defs(&objs.contacts)
                            .iter()
                            .filter(|f| f.ty != "Relation" || Some(&f.id) == company_id.as_ref())
                            .map(|f| {
                                if Some(&f.id) == company_id.as_ref() {
                                    let mut f2 = f.clone();
                                    f2.ty = "Select";
                                    f2.options = company_records
                                        .iter()
                                        .map(|c| {
                                            let label = js_string(&c.get(&company_title_id));
                                            crate::crm::FieldOption {
                                                value: c.id.clone(),
                                                label: if label.is_empty() {
                                                    c.id.clone()
                                                } else {
                                                    label
                                                },
                                                stage: None,
                                            }
                                        })
                                        .collect();
                                    f2
                                } else {
                                    f.clone()
                                }
                            })
                            .collect()
                    }
                    _ => {
                        let company_id = field_id_by_name(&objs.opportunities, "company");
                        db_field_defs(&objs.opportunities)
                            .iter()
                            .map(|f| {
                                if Some(&f.id) == company_id.as_ref() {
                                    let mut f2 = f.clone();
                                    f2.ty = "Select";
                                    f2.options = company_records
                                        .iter()
                                        .map(|c| {
                                            let label = js_string(&c.get(&company_title_id));
                                            crate::crm::FieldOption {
                                                value: c.id.clone(),
                                                label: if label.is_empty() {
                                                    c.id.clone()
                                                } else {
                                                    label
                                                },
                                                stage: None,
                                            }
                                        })
                                        .collect();
                                    f2
                                } else {
                                    f.clone()
                                }
                            })
                            .collect()
                    }
                };
                let (object_name, icon) = match kind {
                    "company" => ("Company", "building"),
                    "contact" => ("Person", "user"),
                    _ => ("Opportunity", "card"),
                };
                let session_s = session_create.clone();
                let load_s = load_create.clone();
                let on_close_cb = Callback::new(move |_| {
                    set_create_kind.set(None);
                    set_create_error.set(None);
                });
                let on_submit_cb = Callback::new(
                    move |values: std::collections::HashMap<String, serde_json::Value>| {
                            let session = session_s.clone();
                            let load = load_s.clone();
                            let objs = objs.clone();
                            spawn_local(async move {
                                set_create_error.set(None);
                                let outcome: Result<Option<String>, api::ApiError> = async {
                                    match kind {
                                        "company" => {
                                            let name_id = field_id_by_name(&objs.companies, "name");
                                            let domain_id = field_id_by_name(&objs.companies, "domain");
                                            let stage_id = field_id_by_name(&objs.companies, "stage");
                                            let name_val = name_id
                                                .as_ref()
                                                .map(|id| js_string(values.get(id).unwrap_or(&serde_json::Value::Null)))
                                                .unwrap_or_default();
                                            if name_val.trim().is_empty() {
                                                return Ok(Some("A company needs a name.".to_string()));
                                            }
                                            let domain_val = domain_id
                                                .as_ref()
                                                .and_then(|id| {
                                                    values
                                                        .get(id)
                                                        .and_then(|v| v.get("domain"))
                                                        .and_then(|d| d.as_str())
                                                        .map(|s| s.to_string())
                                                })
                                                .unwrap_or_default();
                                            let created = api::crm_create_company(
                                                    &session,
                                                    name_val.trim(),
                                                    &domain_val,
                                                )
                                                .await?;
                                            let created_id = created.company.id.to_hex();
                                            if let Some(sid) = &stage_id {
                                                if let Some(stage_val) = values
                                                    .get(sid)
                                                    .and_then(|v| v.as_str())
                                                {
                                                    api::crm_set_stage(
                                                            &session,
                                                            &created_id,
                                                            Some(stage_val),
                                                        )
                                                        .await?;
                                                }
                                            }
                                            set_create_kind.set(None);
                                            load();
                                            set_open_id.set(Some(created_id));
                                            Ok(None)
                                        }
                                        "contact" => {
                                            let name_id = field_id_by_name(&objs.contacts, "name");
                                            let emails_id = field_id_by_name(&objs.contacts, "emails");
                                            let company_id = field_id_by_name(&objs.contacts, "company");
                                            let name_val = name_id
                                                .as_ref()
                                                .map(|id| js_string(values.get(id).unwrap_or(&serde_json::Value::Null)))
                                                .unwrap_or_default();
                                            if name_val.trim().is_empty() {
                                                return Ok(Some("A person needs a name.".to_string()));
                                            }
                                            let emails: Vec<String> = emails_id
                                                .as_ref()
                                                .and_then(|id| values.get(id))
                                                .map(|v| match v {
                                                    serde_json::Value::Array(items) => items
                                                        .iter()
                                                        .map(js_string)
                                                        .collect(),
                                                    serde_json::Value::String(s) => s
                                                        .split(',')
                                                        .map(|part| part.trim().to_string())
                                                        .filter(|part| !part.is_empty())
                                                        .collect(),
                                                    _ => Vec::new(),
                                                })
                                                .unwrap_or_default();
                                            let company_val = company_id
                                                .as_ref()
                                                .and_then(|id| values.get(id))
                                                .and_then(|v| v.as_str())
                                                .map(|s| s.to_string());
                                            api::crm_create_contact(
                                                    &session,
                                                    name_val.trim(),
                                                    emails,
                                                    company_val.as_deref(),
                                                )
                                                .await?;
                                            set_create_kind.set(None);
                                            load();
                                            Ok(None)
                                        }
                                        _ => {
                                            let mut typed: Vec<serde_json::Value> = Vec::new();
                                            for f in &objs.opportunities.fields {
                                                if f.system {
                                                    continue;
                                                }
                                                let Some(v) = values.get(&f.id) else {
                                                    continue;
                                                };
                                                if v.is_null()
                                                    || v.as_str().map(|s| s.is_empty()).unwrap_or(false)
                                                {
                                                    continue;
                                                }
                                                if f.field_type == "Relation" {
                                                    typed.push(serde_json::json!({
                                                        "field_id": f.id,
                                                        "value": {
                                                            "type": "Relation",
                                                            "value": [js_string(v)],
                                                        },
                                                    }));
                                                } else if f.field_type == "Currency" {
                                                    let micros = v
                                                        .get("micros")
                                                        .cloned()
                                                        .unwrap_or(serde_json::json!(0));
                                                    let code = v
                                                        .get("code")
                                                        .and_then(|c| c.as_str())
                                                        .unwrap_or("USD");
                                                    typed.push(serde_json::json!({
                                                        "field_id": f.id,
                                                        "value": {
                                                            "type": "Currency",
                                                            "value": { "micros": micros, "code": code },
                                                        },
                                                    }));
                                                } else {
                                                    typed.push(serde_json::json!({
                                                        "field_id": f.id,
                                                        "value": { "type": f.field_type, "value": v },
                                                    }));
                                                }
                                            }
                                            api::add_database_row(
                                                    &session,
                                                    &objs.opportunities.database.id,
                                                    typed,
                                                )
                                                .await?;
                                            set_create_kind.set(None);
                                            load();
                                            Ok(None)
                                        }
                                    }
                                }
                                .await;
                                match outcome {
                                    Ok(None) => {}
                                    Ok(Some(msg)) => set_create_error.set(Some(msg)),
                                    Err(e) => set_create_error.set(Some(e.message)),
                                }
                            });
                        }
                );
                let panel_error = create_error.get_untracked();
                Some(match panel_error {
                    Some(err_text) => view! {
                        <crate::crm2::CreateRecordPanel
                            open=Signal::derive(move || true)
                            object_name=object_name.to_string()
                            icon=icon
                            fields=fields.clone()
                            error=err_text
                            on_close=on_close_cb
                            on_submit=on_submit_cb
                        />
                    }
                        .into_any(),
                    None => view! {
                        <crate::crm2::CreateRecordPanel
                            open=Signal::derive(move || true)
                            object_name=object_name.to_string()
                            icon=icon
                            fields=fields
                            on_close=on_close_cb
                            on_submit=on_submit_cb
                        />
                    }
                        .into_any(),
                })
            }}
        </div>
    }
}

/* ------------------------------------------------ imports */

#[component]
pub fn ImportsPane() -> impl IntoView {
    let session = session();
    let (target_id, set_target_id) = signal(String::new());
    let (objects_json, set_objects_json) = signal(
        "[{ \"source_id\": \"L1\", \"fields\": { \"name\": \"Ann\", \"email\": \"ann@x.com\" } }]"
            .to_string(),
    );
    let (mapping_json, set_mapping_json) = signal(String::new());
    let (plan_id, set_plan_id) = signal(String::new());
    let (preview, set_preview) =
        signal(Vec::<intendant_core_domain::imports::PreviewEntry>::new());
    let (batch, set_batch) =
        signal(Option::<intendant_core_domain::imports::ImportBatch>::None);
    let (report, set_report) = signal(String::new());
    let (error, set_error) = signal(Option::<String>::None);

    let act: Arc<dyn Fn(ActFuture) + Send + Sync> = Arc::new(move |fut: ActFuture| {
        spawn_local(async move {
            if let Err(e) = fut.await {
                set_error.set(Some(e.message));
            }
        });
    });

    let parse = |text: &str| -> Result<serde_json::Value, api::ApiError> {
        serde_json::from_str(text).map_err(|e| api::ApiError {
            status: 0,
            class: "parse_error".to_string(),
            message: e.to_string(),
        })
    };

    let act_map = act.clone();
    let act_stage = act.clone();
    let act_exec = act.clone();
    let act_undo = act.clone();
    let act_report = act.clone();
    let session_map = session.clone();
    let session_stage = session.clone();
    let session_exec = session.clone();
    let session_undo = session.clone();
    let session_report = session.clone();

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <h3>Imports</h3>
            <p class="muted">
                {"Nothing imports without a Plan and a preview: stage the Plan, read the preview, then execute. The Batch outcome must match the preview."}
            </p>
            <div class="composer">
                <input
                    placeholder="target object id (from the Databases pane)"
                    prop:value=move || target_id.get()
                    on:input=move |ev| set_target_id.set(event_target_value(&ev))
                />
                <button on:click=move |_| {
                    let session = session_map.clone();
                    let target = target_id.get_untracked();
                    act_map(Box::pin(async move {
                        let view = api::get_database(&session, &target).await?;
                        let name_field = view
                            .fields
                            .iter()
                            .find(|f| f.name == "name")
                            .or_else(|| view.fields.first())
                            .ok_or_else(|| api::ApiError {
                                status: 0,
                                class: "empty".to_string(),
                                message: "the target object has no fields".to_string(),
                            })?;
                        let mut mapping = vec![serde_json::json!({
                            "source_field": "name",
                            "target": name_field.id,
                        })];
                        if let Some(email_field) =
                            view.fields.iter().find(|f| f.name == "email")
                        {
                            mapping.push(serde_json::json!({
                                "source_field": "email",
                                "target": email_field.id,
                            }));
                        }
                        set_mapping_json.set(
                            serde_json::to_string(&mapping).unwrap_or_default(),
                        );
                        Ok(())
                    }));
                }>
                    Map name/email fields
                </button>
            </div>
            <textarea
                rows="5"
                prop:value=move || objects_json.get()
                on:input=move |ev| set_objects_json.set(event_target_value(&ev))
                placeholder="objects JSON"
            ></textarea>
            <textarea
                rows="2"
                prop:value=move || mapping_json.get()
                on:input=move |ev| set_mapping_json.set(event_target_value(&ev))
                placeholder="mapping JSON"
            ></textarea>
            <div class="composer">
                <button class="primary" on:click=move |_| {
                    let session = session_stage.clone();
                    let target = target_id.get_untracked();
                    let mapping_text = mapping_json.get_untracked();
                    let objects_text = objects_json.get_untracked();
                    act_stage(Box::pin(async move {
                        let mapping = parse(&mapping_text)?;
                        let objects = parse(&objects_text)?;
                        let result = api::stage_import(
                                &session,
                                serde_json::json!({
                                    "source_kind": "json",
                                    "target": { "kind": "object", "id": target },
                                    "mapping": mapping,
                                    "objects": objects,
                                    "duplicate_policy": "skip",
                                }),
                            )
                            .await?;
                        let pid = result.plan.id.to_hex();
                        set_plan_id.set(pid.clone());
                        let preview_result = api::import_preview(&session, &pid).await?;
                        set_preview.set(preview_result.preview);
                        Ok(())
                    }));
                }>
                    {"Stage plan + preview"}
                </button>
                <button class="primary"
                    disabled=move || plan_id.get().is_empty()
                    on:click=move |_| {
                        let session = session_exec.clone();
                        let pid = plan_id.get_untracked();
                        act_exec(Box::pin(async move {
                            let result = api::execute_import(&session, &pid).await?;
                            set_batch.set(Some(result.batch));
                            Ok(())
                        }));
                    }
                >
                    Execute import
                </button>
                <button
                    disabled=move || batch.get().is_none()
                    on:click=move |_| {
                        let Some(b) = batch.get_untracked() else { return };
                        let session = session_undo.clone();
                        let item_id = b.item_id.to_hex();
                        act_undo(Box::pin(async move {
                            let result = api::undo_import(&session, &item_id).await?;
                            set_batch.set(Some(result.batch));
                            Ok(())
                        }));
                    }
                >
                    Undo batch
                </button>
                <button
                    disabled=move || batch.get().is_none()
                    on:click=move |_| {
                        let Some(b) = batch.get_untracked() else { return };
                        let session = session_report.clone();
                        let item_id = b.item_id.to_hex();
                        act_report(Box::pin(async move {
                            let result = api::import_failure_report(&session, &item_id)
                                .await?;
                            set_report.set(result.report);
                            Ok(())
                        }));
                    }
                >
                    Failure report
                </button>
            </div>
            {move || {
                let entries = preview.get();
                (!entries.is_empty()).then(|| {
                    view! {
                        <>
                            <h4>Preview</h4>
                            {entries
                                .iter()
                                .map(|entry| {
                                    view! {
                                        <p class="muted">
                                            {format!(
                                                "{}: {} — {}",
                                                entry.source_id,
                                                wire_str(&entry.class),
                                                entry.reason,
                                            )}
                                        </p>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </>
                    }
                })
            }}
            {move || {
                batch.get().map(|b| {
                    view! {
                        <>
                            <h4>{format!("Batch: {}", b.state)}</h4>
                            {b
                                .notification
                                .as_ref()
                                .map(|n| view! { <p class="muted">{n.clone()}</p> })}
                            {b
                                .outcomes
                                .iter()
                                .map(|outcome| {
                                    view! {
                                        <p class="muted">
                                            {format!(
                                                "{}: {} — {}",
                                                outcome.source_id, outcome.outcome, outcome.reason,
                                            )}
                                        </p>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </>
                    }
                })
            }}
            {move || {
                let r = report.get();
                (!r.is_empty()).then(|| view! { <pre class="muted">{r}</pre> })
            }}
        </div>
    }
}

/* ------------------------------------------------ export */

fn format_bytes(bytes: u64) -> String {
    if bytes >= (1 << 30) {
        format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64)
    } else if bytes >= (1 << 20) {
        format!("{:.1} MB", bytes as f64 / (1u64 << 20) as f64)
    } else {
        format!("{bytes} B")
    }
}

fn download_text(filename: &str, text: &str) {
    use wasm_bindgen::JsCast;
    let parts = js_sys::Array::new();
    parts.push(&wasm_bindgen::JsValue::from_str(text));
    let Ok(blob) = web_sys::Blob::new_with_str_sequence(&parts) else {
        return;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return;
    };
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        if let Ok(anchor) = doc.create_element("a") {
            if let Ok(anchor) = anchor.dyn_into::<web_sys::HtmlAnchorElement>() {
                anchor.set_href(&url);
                anchor.set_download(filename);
                anchor.click();
            }
        }
    }
    let _ = web_sys::Url::revoke_object_url(&url);
}

#[component]
pub fn ExportPane() -> impl IntoView {
    let session = session();
    let (plans, set_plans) =
        signal(Vec::<intendant_core_domain::distribution::PlanDefinition>::new());
    let (status, set_status) =
        signal(Option::<intendant_core_domain::distribution::EntitlementStatus>::None);
    let (exports, set_exports) = signal(Vec::<ExportRecordView>::new());
    let (verified, set_verified) =
        signal(std::collections::HashMap::<String, bool>::new());
    let (error, set_error) = signal(Option::<String>::None);

    // Futures this pane spawns may complete after the pane has
    // been swapped away; their completions must not touch this
    // pane's state once it is gone (a read of disposed state
    // traps the wasm runtime). The load entry points check this
    // flag first — the same discipline as the listener rule in
    // entry 230.
    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }
    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    let p = api::plans(&session).await?;
                    let s = api::entitlements(&session).await?;
                    let e = api::exports(&session).await?;
                    set_plans.set(p.plans);
                    set_status.set(Some(s.status));
                    set_exports.set(e.exports);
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

    let act_assign = act.clone();
    let act_run = act.clone();
    let act_entry = act.clone();
    let session_assign = session.clone();
    let session_run = session.clone();
    let session_entry = session.clone();

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <h3>Plans</h3>
            {move || {
                let status_now = status.get();
                plans
                    .get()
                    .into_iter()
                    .map(|plan| {
                        let mut line = format!(
                            "{}: ${}/seat/mo annual",
                            plan.name,
                            (plan.price_cents_annual as f64 / 100.0).round() as i64,
                        );
                        if let Some(monthly) = plan.price_cents_monthly {
                            line.push_str(&format!(
                                ", ${} monthly",
                                (monthly as f64 / 100.0).round() as i64,
                            ));
                        }
                        line.push_str(&format!(
                            " · {} storage/seat · ",
                            format_bytes(plan.storage_bytes_per_seat),
                        ));
                        line.push_str(&match plan.connected_mail_accounts {
                            None => "unlimited mail accounts".to_string(),
                            Some(n) => format!("{n} mail accounts"),
                        });
                        line.push_str(&format!(
                            " · {} AI credits/seat/mo",
                            plan.ai_credits_per_seat_month,
                        ));
                        let show_assign = status_now
                            .as_ref()
                            .map(|s| s.plan.id != plan.id)
                            .unwrap_or(true);
                        let seats = status_now.as_ref().map(|s| s.seats).unwrap_or(1);
                        let act = act_assign.clone();
                        let session = session_assign.clone();
                        let plan_id = plan.id.clone();
                        view! {
                            <p class="muted">
                                {line}
                                {show_assign.then(|| {
                                    view! {
                                        <button on:click=move |_| {
                                            let session = session.clone();
                                            let plan_id = plan_id.clone();
                                            act(Box::pin(async move {
                                                api::assign_plan(&session, &plan_id, seats as i64)
                                                    .await?;
                                                Ok(())
                                            }));
                                        }>
                                            Assign
                                        </button>
                                    }
                                })}
                            </p>
                        }
                    })
                    .collect::<Vec<_>>()
            }}
            {move || {
                status.get().map(|s| {
                    let mut line = format!(
                        "Current: {} · storage {} of {} · mail accounts {}",
                        s.plan.name,
                        format_bytes(s.storage_used_bytes),
                        format_bytes(s.storage_limit_bytes),
                        s.mail_accounts_used,
                    );
                    if let Some(limit) = s.mail_accounts_limit {
                        line.push_str(&format!(" of {limit}"));
                    }
                    view! { <p class="muted">{line}</p> }
                })
            }}
            <h3>Workspace export</h3>
            <p class="muted">
                {"Administrator-only and point-in-time: the manifest states what the bundle holds, and a failed export is reported failed — never partial-as-complete."}
            </p>
            <button class="primary" on:click=move |_| {
                let session = session_run.clone();
                act_run(Box::pin(async move {
                    api::create_export(&session).await?;
                    Ok(())
                }));
            }>
                Run export
            </button>
            {move || {
                let verified_now = verified.get();
                exports
                    .get()
                    .into_iter()
                    .map(|entry| {
                        let manifest = entry
                            .manifest
                            .iter()
                            .map(|m| format!("{}: {}", m.class, m.count))
                            .collect::<Vec<_>>()
                            .join(" · ");
                        let mut meta = manifest;
                        if let Some(reason) = &entry.failure_reason {
                            meta.push_str(&format!(" · failed: {reason}"));
                        }
                        if let Some(v) = verified_now.get(&entry.item_id) {
                            meta.push_str(&format!(" · verified: {}", if *v { "yes" } else { "NO" }));
                        }
                        let act_v = act_entry.clone();
                        let act_d = act_entry.clone();
                        let act_x = act_entry.clone();
                        let session_v = session_entry.clone();
                        let session_d = session_entry.clone();
                        let session_x = session_entry.clone();
                        let id_v = entry.item_id.clone();
                        let id_d = entry.item_id.clone();
                        let id_x = entry.item_id.clone();
                        view! {
                            <div class="entry">
                                <div class="entry-main">
                                    <span>
                                        {format!(
                                            "{} · as of {}",
                                            entry.state,
                                            iso_string(entry.as_of),
                                        )}
                                    </span>
                                    <span class="muted">{meta}</span>
                                </div>
                                <button on:click=move |_| {
                                    let session = session_v.clone();
                                    let id = id_v.clone();
                                    act_v(Box::pin(async move {
                                        let result = api::verify_export(&session, &id).await?;
                                        set_verified.update(|prev| {
                                            prev.insert(id.clone(), result.verified);
                                        });
                                        Ok(())
                                    }));
                                }>
                                    Verify
                                </button>
                                <button on:click=move |_| {
                                    let session = session_d.clone();
                                    let id = id_d.clone();
                                    act_d(Box::pin(async move {
                                        let result = api::download_export(&session, &id).await?;
                                        download_text("workspace-export.json", &result.artefact);
                                        Ok(())
                                    }));
                                }>
                                    Download
                                </button>
                                <button on:click=move |_| {
                                    let session = session_x.clone();
                                    let id = id_x.clone();
                                    act_x(Box::pin(async move {
                                        api::delete_export(&session, &id).await?;
                                        Ok(())
                                    }));
                                }>
                                    Delete
                                </button>
                            </div>
                        }
                    })
                    .collect::<Vec<_>>()
            }}
        </div>
    }
}
