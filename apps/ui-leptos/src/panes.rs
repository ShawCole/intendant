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
use crate::crm2::Composer;
use crate::icons::Icon;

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
    #[serde(default)]
    pub stage_ids: Vec<String>,
    #[serde(default)]
    pub tracks: String,
}

fn err_text(e: &api::ApiError, fallback: &str) -> String {
    if e.message.is_empty() {
        fallback.to_string()
    } else {
        e.message.clone()
    }
}

/* ------------------------------------------------ inbox */

fn inbox_rel_time(millis: i64) -> String {
    let diff = (js_sys::Date::now() as i64 - millis).max(0);
    let mins = diff / 60_000;
    if mins < 1 {
        "just now".to_string()
    } else if mins < 60 {
        format!("{mins}m ago")
    } else if mins < 1440 {
        format!("{}h ago", mins / 60)
    } else {
        format!("{}d ago", mins / 1440)
    }
}

fn inbox_wake_label(millis: i64) -> String {
    js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(millis as f64))
        .to_date_string()
        .as_string()
        .unwrap_or_default()
}

#[component]
pub fn InboxPane(initial_view: String, active: Signal<bool>, nav: crate::app::Nav) -> impl IntoView {
    let session = session();
    let (view, _set_view) = signal(initial_view);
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

    view! {
        <div class="surface">
            <div class="row inbox-actions">
                <span class="muted">
                    {move || match view.get().as_str() {
                        "signal" => "Signal — what likely needs you",
                        "noise" => "Noise — classified low priority",
                        "snoozed" => "Snoozed — parked until they wake",
                        "done" => "Done — triaged away",
                        _ => "Default — everything, newest first",
                    }}
                </span>
                <button
                    class="nav"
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
                let list = entries.get();
                if list.is_empty() {
                    return None;
                }
                let unseen = list.iter().filter(|e| e.seen == "Unseen").count();
                Some(view! {
                    <p class="muted inbox-summary">
                        {format!("{} entries · {} unseen", list.len(), unseen)}
                    </p>
                })
            }}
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
                            let mut meta = format!(
                                "{} · {} · {} · {}",
                                entry.target_type.clone().unwrap_or_default(),
                                entry.reasons.join(", "),
                                entry.classification,
                                inbox_rel_time(entry.activity_at)
                            );
                            if let Some(wake) = entry.snooze_wake_at {
                                meta.push_str(&format!(" · wakes {}", inbox_wake_label(wake)));
                            }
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

fn truncate_chars(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        out.push_str("…");
    }
    out
}

/// Files (path item 23): the list, and a detail view with
/// a real preview — images render from the download route,
/// text shows the extracted text — plus the file's sharing
/// posture stated from its record (this domain has no
/// per-file grant route; a file is shared with the
/// workspace, or inherits its source item's sharing).
#[component]
pub fn FilesPane(initial_file_id: Option<String>) -> impl IntoView {
    let session = session();
    let (files, set_files) = signal(Vec::<intendant_core_domain::FileRecord>::new());
    let (selected, set_selected) = signal(initial_file_id.clone());
    let (preview, set_preview) = signal(Option::<String>::None);
    let (error, set_error) = signal(Option::<String>::None);

    // Futures this pane spawns may complete after the pane
    // has been swapped away; their completions must not
    // touch this pane's state once it is gone (a read of
    // disposed state traps the wasm runtime).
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

    // Load an image preview whenever the selection lands
    // on an image file.
    {
        let session = session.clone();
        let alive = alive.clone();
        Effect::new(move |_| {
            let Some(id) = selected.get() else { return };
            let Some(record) = files
                .get()
                .into_iter()
                .find(|f| f.item_id.to_hex() == id)
            else {
                return;
            };
            if !record.content_type.starts_with("image/") {
                set_preview.set(None);
                return;
            }
            let session = session.clone();
            let alive = alive.clone();
            spawn_local(async move {
                if let Ok(bytes) = api::download_file_bytes(&session, &id).await {
                    if alive.load(Ordering::Relaxed) {
                        let encoded = base64_encode(&bytes);
                        set_preview.set(Some(format!(
                            "data:{};base64,{}",
                            record.content_type, encoded
                        )));
                    }
                }
            });
        });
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
        <div class="surface files">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <label class="upload">
                <span class="upload-title">"Upload a file"</span>
                <span class="upload-hint">
                    "Choose a file from this device — it lands in the workspace library."
                </span>
                <input class="file-hidden" type="file" on:change=on_upload />
            </label>
            <div class="files-layout">
                <div class="files-list">
                    {move || {
                        let items = files.get();
                        if items.is_empty() {
                            return view! {
                                <p class="pane-empty">"No files yet. Upload the first one above."</p>
                            }
                                .into_any();
                        }
                        items
                            .into_iter()
                            .map(|f| {
                                let id = f.item_id.to_hex();
                                let is_sel = selected.get_untracked().as_deref()
                                    == Some(id.as_str());
                                let meta = format!(
                                    "{} · {} bytes · {:?}",
                                    f.content_type, f.size, f.state
                                );
                                view! {
                                    <button
                                        type="button"
                                        class=if is_sel {
                                            "file-row file-row-selected"
                                        } else {
                                            "file-row"
                                        }
                                        on:click=move |_| set_selected.set(Some(id.clone()))
                                    >
                                        <span class="file-tile" aria-hidden="true">
                                            <Icon name="document" size=15 />
                                        </span>
                                        <span class="doc-row-main">
                                            <span>{f.name.clone()}</span>
                                            <span class="muted">{meta}</span>
                                        </span>
                                    </button>
                                }
                                    .into_any()
                            })
                            .collect::<Vec<_>>()
                            .into_any()
                    }}
                </div>
                <section class="files-detail">
                    {move || {
                        let id = selected.get()?;
                        let f = files.get().into_iter().find(|f| f.item_id.to_hex() == id)?;
                        let sharing = if f.inherits_source_sharing {
                            "Inherits its source item's sharing".to_string()
                        } else {
                            "Shared with the workspace".to_string()
                        };
                        Some(
                            view! {
                                <div class="file-detail">
                                    <h3>{f.name.clone()}</h3>
                                    <dl class="file-meta">
                                        <div><dt>"Type"</dt><dd>{f.content_type.clone()}</dd></div>
                                        <div><dt>"Size"</dt><dd>{format!("{} bytes", f.size)}</dd></div>
                                        <div><dt>"State"</dt><dd>{format!("{:?}", f.state)}</dd></div>
                                        <div><dt>"Origin"</dt><dd>{format!("{:?}", f.origin)}</dd></div>
                                        <div><dt>"Version"</dt><dd>{f.version.to_string()}</dd></div>
                                        <div>
                                            <dt>"Uploaded"</dt>
                                            <dd>{msg_time(f.created_at)}</dd>
                                        </div>
                                        <div>
                                            <dt>"Fingerprint"</dt>
                                            <dd class="mono">
                                                {f.fingerprint.chars().take(16).collect::<String>()}
                                            </dd>
                                        </div>
                                        <div><dt>"Sharing"</dt><dd>{sharing}</dd></div>
                                    </dl>
                                    {move || {
                                        preview.get().map(|src| {
                                            view! {
                                                <img
                                                    class="file-preview-img"
                                                    src=src
                                                    alt="File preview"
                                                />
                                            }
                                        })
                                    }}
                                    {f
                                        .extracted_text
                                        .clone()
                                        .map(|text| {
                                            view! {
                                                <div class="file-preview-text">
                                                    <div class="msg-side-head">
                                                        "Extracted text"
                                                    </div>
                                                    <pre>{truncate_chars(&text, 4000)}</pre>
                                                </div>
                                            }
                                        })}
                                    {f
                                        .extraction_failed
                                        .then(|| {
                                            view! {
                                                <p class="muted">
                                                    "Text extraction failed for this file."
                                                </p>
                                            }
                                        })}
                                </div>
                            }
                                .into_any(),
                        )
                    }}
                </section>
            </div>
        </div>
    }
}

/* ------------------------------------------------ search */

fn recent_searches() -> Vec<String> {
    let Some(storage) = web_sys::window()
        .and_then(|w| w.local_storage().ok())
        .flatten()
    else {
        return Vec::new();
    };
    let Some(raw) = storage.get_item("intendant.recentSearches").ok().flatten() else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_recent_search(query: &str) {
    let query = query.trim();
    if query.is_empty() {
        return;
    }
    let Some(storage) = web_sys::window()
        .and_then(|w| w.local_storage().ok())
        .flatten()
    else {
        return;
    };
    let mut list = recent_searches();
    list.retain(|q| q != query);
    list.insert(0, query.to_string());
    list.truncate(8);
    if let Ok(raw) = serde_json::to_string(&list) {
        let _ = storage.set_item("intendant.recentSearches", &raw);
    }
}

#[component]
pub fn SearchPane(nav: crate::app::Nav) -> impl IntoView {
    let session = session();
    let (text, set_text) = signal(String::new());
    let (scope, set_scope) = signal("all".to_string());
    let (results, set_results) = signal(Vec::<SearchResultView>::new());
    let (error, set_error) = signal(Option::<String>::None);
    let (searched, set_searched) = signal(false);
    let (recents, set_recents) = signal(recent_searches());

    let run = {
        let session = session.clone();
        Arc::new(move || {
            let session = session.clone();
            let raw = text.get_untracked();
            let scope_now = scope.get_untracked();
            let query = if scope_now != "all" && !raw.contains("type:") {
                format!("type:{scope_now} {raw}")
            } else {
                raw.clone()
            };
            spawn_local(async move {
                match api::search(&session, &query).await {
                    Ok(result) => {
                        set_results.set(result.results);
                        set_error.set(None);
                        set_searched.set(true);
                        save_recent_search(&raw);
                        set_recents.set(recent_searches());
                    }
                    Err(e) => set_error.set(Some(err_text(&e, "search failed"))),
                }
            });
        })
    };

    const SCOPES: [(&str, &str); 10] = [
        ("all", "All"),
        ("Task", "Tasks"),
        ("Document", "Documents"),
        ("Message", "Messages"),
        ("File", "Files"),
        ("Company", "Companies"),
        ("Contact", "Contacts"),
        ("Opportunity", "Opportunities"),
        ("CalendarEvent", "Events"),
        ("MailThread", "Mail"),
    ];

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
            <div class="search-scopes">
                {SCOPES
                    .into_iter()
                    .map(|(value, label)| {
                        view! {
                            <button
                                class=move || {
                                    if scope.get() == value {
                                        "chip active"
                                    } else {
                                        "chip"
                                    }
                                }
                                on:click=move |_| set_scope.set(value.to_string())
                            >
                                {label}
                            </button>
                        }
                    })
                    .collect::<Vec<_>>()}
            </div>
            {move || {
                let list = recents.get();
                if list.is_empty() {
                    return None;
                }
                let run = run.clone();
                Some(view! {
                    <div class="search-recents">
                        <span class="muted">Recent:</span>
                        {list
                            .into_iter()
                            .map(|q| {
                                let run = run.clone();
                                let q_set = q.clone();
                                view! {
                                    <button
                                        class="chip"
                                        on:click=move |_| {
                                            set_text.set(q_set.clone());
                                            run();
                                        }
                                    >
                                        {q}
                                    </button>
                                }
                            })
                            .collect::<Vec<_>>()}
                    </div>
                })
            }}
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            {move || {
                if !searched.get() {
                    return view! {
                        <p class="muted search-hint">
                            "Operators: type: status: priority: assignee: author: tag: from: to: due: created: — quote a phrase to match it exactly, prefix a term with - to exclude it."
                        </p>
                    }
                        .into_any();
                }
                let all = results.get();
                if all.is_empty() {
                    return view! { <p class="pane-empty">No results.</p> }.into_any();
                }
                // Group by item type, in first-appearance
                // order, keeping the server's ranking inside
                // each group.
                let mut groups: Vec<(String, Vec<SearchResultView>)> = Vec::new();
                for r in all {
                    match groups.iter_mut().find(|(t, _)| *t == r.item_type) {
                        Some((_, rows)) => rows.push(r),
                        None => groups.push((r.item_type.clone(), vec![r])),
                    }
                }
                view! {
                    <>
                        {groups
                            .into_iter()
                            .map(|(item_type, rows)| {
                                let count = rows.len();
                                view! {
                                    <div class="search-group">
                                        <h3>{format!("{item_type} · {count}")}</h3>
                                        <ul class="entries">
                                            {rows
                                                .into_iter()
                                                .map(|r| {
                                                    let nav_row = nav.clone();
                                                    let drag_pane = PaneState::item(&r.item_id);
                                                    let drag_title = r.title.clone();
                                                    let begin_drag = nav_row.begin_drag.clone();
                                                    let open_id = r.item_id.clone();
                                                    let mut meta = String::new();
                                                    if r.related {
                                                        meta.push_str("related");
                                                    }
                                                    if let Some(snippet) = &r.snippet {
                                                        if !meta.is_empty() {
                                                            meta.push_str(" · ");
                                                        }
                                                        meta.push_str(snippet);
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
                                                .collect::<Vec<_>>()}
                                        </ul>
                                    </div>
                                }
                            })
                            .collect::<Vec<_>>()}
                    </>
                }
                    .into_any()
            }}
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

/// Documents (card 41): a document list, a composed editor
/// header (title, updated line, fork provenance), the
/// append-only history panel with restore and fork, a
/// markdown export view, and the discussion on the library
/// Composer. Sharing rides workspace membership in this
/// domain — there is no per-document grant route, and the
/// header said so rather than inventing one — the grant
/// routes arrived with the Phase E sharing pass, and the
/// SharePanel below is the per-document surface for them.
/* ------------------------------------------------ sharing */

/// The share panel for one item: direct grants to members
/// and public links. Everything shown comes from the
/// item's real grant records; a public link's token is
/// displayed exactly once, at creation or regeneration,
/// because only its hash is stored.
#[component]
pub fn SharePanel(item_id: String) -> impl IntoView {
    let session = session();
    let (grants, set_grants) = signal(Vec::<GrantView>::new());
    let (links, set_links) = signal(Vec::<PublicLinkView>::new());
    let (members, set_members) = signal(Vec::<MemberView>::new());
    let (pick_user, set_pick_user) = signal(String::new());
    let (pick_level, set_pick_level) = signal("Editor".to_string());
    let (fresh_token, set_fresh_token) = signal(Option::<String>::None);
    let (error, set_error) = signal(Option::<String>::None);

    let act: Arc<dyn Fn(ActFuture) + Send + Sync> = Arc::new(move |fut: ActFuture| {
        spawn_local(async move {
            if let Err(e) = fut.await {
                set_error.set(Some(e.message));
            }
        });
    });

    let item_load = item_id.clone();
    let load = {
        let session_l = session.clone();
        let act_l = act.clone();
        move || {
            let session = session_l.clone();
            let item = item_load.clone();
            act_l(Box::pin(async move {
                let shares = api::item_shares(&session, &item).await?;
                set_grants.set(shares.grants);
                set_links.set(shares.links);
                if let Ok(m) = api::list_members(&session).await {
                    set_members.set(m.members);
                }
                Ok(())
            }));
        }
    };
    load();

    let act_grant = act.clone();
    let session_grant = session.clone();
    let item_grant = item_id.clone();
    let load_grant = load.clone();
    let act_revoke = act.clone();
    let session_revoke = session.clone();
    let load_revoke = load.clone();
    let act_link = act.clone();
    let session_link = session.clone();
    let item_link = item_id.clone();
    let load_link = load.clone();
    let act_links = act.clone();
    let session_links = session.clone();
    let load_links = load.clone();

    view! {
        <div style="margin-top:16px">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <div class="msg-side-head">"Share"</div>
            <div class="row">
                <select on:change=move |ev| set_pick_user.set(event_target_value(&ev))>
                    <option value="">"Choose a member"</option>
                    {move || {
                        members
                            .get()
                            .iter()
                            .map(|m| {
                                view! {
                                    <option value=m.user_id.clone()>
                                        {m.email.clone()}
                                    </option>
                                }
                            })
                            .collect::<Vec<_>>()
                    }}
                </select>
                <select on:change=move |ev| set_pick_level.set(event_target_value(&ev))>
                    <option value="Viewer">"Viewer"</option>
                    <option value="Commenter">"Commenter"</option>
                    <option value="Editor" selected>"Editor"</option>
                    <option value="Owner">"Owner"</option>
                </select>
                <button on:click=move |_| {
                    let session = session_grant.clone();
                    let item = item_grant.clone();
                    let load = load_grant.clone();
                    let user = pick_user.get_untracked();
                    let level = pick_level.get_untracked();
                    if user.is_empty() {
                        set_error.set(Some("Choose a member first.".to_string()));
                        return;
                    }
                    act_grant(Box::pin(async move {
                        api::grant_item_access(
                                &session, &item,
                                serde_json::json!({ "user_id": user, "level": level }),
                            )
                            .await?;
                        load();
                        Ok(())
                    }));
                }>
                    "Share"
                </button>
            </div>
            {move || {
                let act = act_revoke.clone();
                let session = session_revoke.clone();
                let load = load_revoke.clone();
                let members_now = members.get();
                let list = grants.get();
                if list.is_empty() {
                    view! { <p class="muted">"Not shared with anyone yet."</p> }.into_any()
                } else {
                    view! {
                        <div>
                            {list
                                .iter()
                                .map(|grant| {
                                    let act = act.clone();
                                    let session = session.clone();
                                    let load = load.clone();
                                    let grant_id = grant.id.clone();
                                    let who = members_now
                                        .iter()
                                        .find(|m| m.user_id == grant.grantee_user_id)
                                        .map(|m| m.email.clone())
                                        .unwrap_or_else(|| grant.grantee_user_id.clone());
                                    let active = grant.state == "Active";
                                    view! {
                                        <div class="row">
                                            <span>
                                                {format!("{} · {} · {}", who, grant.level, grant.state)}
                                            </span>
                                            {active.then(|| {
                                                view! {
                                                    <button on:click=move |_| {
                                                        let session = session.clone();
                                                        let load = load.clone();
                                                        let gid = grant_id.clone();
                                                        act(Box::pin(async move {
                                                            api::revoke_grant(&session, &gid).await?;
                                                            load();
                                                            Ok(())
                                                        }));
                                                    }>
                                                        "Revoke"
                                                    </button>
                                                }
                                            })}
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                        .into_any()
                }
            }}
            <div class="msg-side-head">"Public link"</div>
            <p class="muted">
                "Anyone with the link can view this item — no account needed. The link itself is shown once; only its hash is kept."
            </p>
            {move || {
                fresh_token.get().map(|token| {
                    view! {
                        <p>
                            <input
                                readonly
                                style="width:100%"
                                prop:value=token
                            />
                        </p>
                    }
                })
            }}
            <div class="row">
                <button on:click=move |_| {
                    let session = session_link.clone();
                    let item = item_link.clone();
                    let load = load_link.clone();
                    act_link(Box::pin(async move {
                        let created = api::create_public_link(&session, &item).await?;
                        set_fresh_token.set(Some(created.token));
                        load();
                        Ok(())
                    }));
                }>
                    "Create public link"
                </button>
            </div>
            {move || {
                let act = act_links.clone();
                let session = session_links.clone();
                let load = load_links.clone();
                let list = links.get();
                view! {
                    <div>
                        {list
                            .iter()
                            .map(|link| {
                                let act_r = act.clone();
                                let session_r = session.clone();
                                let act_v = act.clone();
                                let session_v = session.clone();
                                let load_v = load.clone();
                                let link_id = link.id.clone();
                                let link_id_revoke = link.id.clone();
                                let active = link.state == "Active";
                                view! {
                                    <div class="row">
                                        <span class="muted">
                                            {format!("Link · {}", link.state)}
                                        </span>
                                        {active.then(|| {
                                            view! {
                                                <span class="row">
                                                    <button on:click=move |_| {
                                                        let session = session_r.clone();
                                                        let lid = link_id.clone();
                                                        act_r(Box::pin(async move {
                                                            let created = api::regenerate_public_link(
                                                                    &session, &lid,
                                                                )
                                                                .await?;
                                                            if let Some(tok) = created.get("token").and_then(|v| v.as_str()) {
                                                                set_fresh_token.set(Some(tok.to_string()));
                                                            }
                                                            Ok(())
                                                        }));
                                                    }>
                                                        "Regenerate"
                                                    </button>
                                                    <button on:click=move |_| {
                                                        let session = session_v.clone();
                                                        let load = load_v.clone();
                                                        let lid = link_id_revoke.clone();
                                                        act_v(Box::pin(async move {
                                                            api::revoke_public_link(&session, &lid)
                                                                .await?;
                                                            load();
                                                            Ok(())
                                                        }));
                                                    }>
                                                        "Revoke"
                                                    </button>
                                                </span>
                                            }
                                        })}
                                    </div>
                                }
                            })
                            .collect::<Vec<_>>()}
                    </div>
                }
            }}
        </div>
    }
}

#[component]
pub fn DocumentsPane(initial_document_id: Option<String>) -> impl IntoView {
    let session = session();
    let (documents, set_documents) = signal(Vec::<DocumentView>::new());
    let (open_id, set_open_id) = signal(Option::<String>::None);
    let (draft, set_draft) = signal(String::new());
    let (comments, set_comments) = signal(Vec::<DocumentCommentView>::new());
    let (versions, set_versions) = signal(Vec::<VersionView>::new());
    let (show_history, set_show_history) = signal(false);
    let (export_md, set_export_md) = signal(Option::<String>::None);
    let (notice, set_notice) = signal(Option::<String>::None);
    let (opened_from_pane, set_opened_from_pane) = signal(Option::<String>::None);

    // Futures this pane spawns may complete after the pane
    // has been swapped away; their completions must not
    // touch this pane's state once it is gone (a read of
    // disposed state traps the wasm runtime).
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

    let load_history: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        Arc::new(move || {
            let Some(id) = open_id.get_untracked() else { return };
            let session = session.clone();
            spawn_local(async move {
                if let Ok(result) = api::document_history(&session, &id).await {
                    set_versions.set(result.versions);
                }
            });
        })
    };

    let open: Arc<dyn Fn(String) + Send + Sync> = {
        let session = session.clone();
        let load_history = load_history.clone();
        Arc::new(move |id: String| {
            let session = session.clone();
            let load_history = load_history.clone();
            spawn_local(async move {
                if let Ok(read) = api::get_document(&session, &id).await {
                    set_open_id.set(Some(id.clone()));
                    set_draft.set(read.document.body_text);
                    set_export_md.set(None);
                    if let Ok(list) = api::document_comments(&session, &id).await {
                        set_comments.set(list.comments);
                    }
                    if show_history.get_untracked() {
                        load_history();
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
        let load_history = load_history.clone();
        Arc::new(move || {
            let Some(id) = open_id.get_untracked() else { return };
            let session = session.clone();
            let load = load.clone();
            let load_history = load_history.clone();
            let body = draft.get_untracked();
            spawn_local(async move {
                if api::edit_document(&session, &id, &body).await.is_ok() {
                    load();
                    if show_history.get_untracked() {
                        load_history();
                    }
                }
            });
        })
    };

    let add_comment: Arc<dyn Fn(String) + Send + Sync> = {
        let session = session.clone();
        Arc::new(move |text: String| {
            let Some(id) = open_id.get_untracked() else { return };
            let session = session.clone();
            spawn_local(async move {
                if api::add_document_comment(&session, &id, &text).await.is_ok() {
                    if let Ok(list) = api::document_comments(&session, &id).await {
                        set_comments.set(list.comments);
                    }
                }
            });
        })
    };

    let open_v = open.clone();
    let hist_load_history = load_history.clone();
    let hist_open = open.clone();
    let hist_load = load.clone();
    let hist_session = session.clone();
    let save_v = save.clone();
    let create_v = create.clone();
    let load_history_v = load_history.clone();
    let load_v = load.clone();
    let add_comment_v = add_comment.clone();
    let session_exp = session.clone();

    view! {
        <div class="surface doc">
            {move || notice.get().map(|n| view! { <p class="notice">{n}</p> })}
            <div class="doc-layout">
                <aside class="doc-list">
                    <button
                        class="primary"
                        on:click={
                            let create = create_v.clone();
                            move |_| create()
                        }
                    >
                        "New document"
                    </button>
                    <div class="msg-channel-list">
                        {move || {
                            let open = open_v.clone();
                            let items = documents.get();
                            if items.is_empty() {
                                return view! {
                                    <p class="muted">"No documents yet."</p>
                                }
                                    .into_any();
                            }
                            items
                                .into_iter()
                                .map(|entry| {
                                    let open = open.clone();
                                    let id = entry.id.clone();
                                    let is_open = open_id.get_untracked().as_deref()
                                        == Some(entry.id.as_str());
                                    view! {
                                        <button
                                            type="button"
                                            class=if is_open {
                                                "msg-channel-row msg-channel-selected"
                                            } else {
                                                "msg-channel-row"
                                            }
                                            on:click=move |_| open(id.clone())
                                        >
                                            <span class="doc-row-main">
                                                <span>
                                                    {if entry.name.is_empty() {
                                                        "(untitled)".to_string()
                                                    } else {
                                                        entry.name.clone()
                                                    }}
                                                </span>
                                                <span class="muted">
                                                    {msg_time(entry.updated_at)}
                                                </span>
                                            </span>
                                        </button>
                                    }
                                        .into_any()
                                })
                                .collect::<Vec<_>>()
                                .into_any()
                        }}
                    </div>
                </aside>
                <section class="doc-main">
                    {move || {
                        let oid = open_id.get()?;
                        let doc = documents
                            .get()
                            .into_iter()
                            .find(|d| d.id == oid);
                        let save = save_v.clone();
                        let save_click = save.clone();
                        let load_history = load_history_v.clone();
                        let load_main = load_v.clone();
                        let add_comment = add_comment_v.clone();
                        let add_comment_send = add_comment.clone();
                        let session = session_exp.clone();
                        let oid_export = oid.clone();
                        let header = doc.map(|doc| {
                            view! {
                                <header class="doc-header">
                                    <h3>
                                        {if doc.name.is_empty() {
                                            "(untitled)".to_string()
                                        } else {
                                            doc.name.clone()
                                        }}
                                    </h3>
                                    <p class="muted">
                                        {format!(
                                            "Updated {} · owner {} · shared with the workspace",
                                            msg_time(doc.updated_at),
                                            author_short(&doc.owner_id),
                                        )}
                                        {doc
                                            .forked_from
                                            .map(|f| {
                                                format!(
                                                    " · forked from document {} at v{}",
                                                    author_short(&f.document_id),
                                                    f.version,
                                                )
                                            })}
                                    </p>
                                </header>
                            }
                        })
                        .map(|h| h.into_any())
                        .unwrap_or_else(|| view! { <span></span> }.into_any());
                        Some(
                            view! {
                                <>
                                    {header}
                                    <div class="row">
                                        <button class="primary" on:click=move |_| save_click()>
                                            "Save body"
                                        </button>
                                        <button
                                            type="button"
                                            on:click={
                                                let load_history = load_history.clone();
                                                move |_| {
                                                    let now = !show_history.get_untracked();
                                                    set_show_history.set(now);
                                                    if now {
                                                        load_history();
                                                    }
                                                }
                                            }
                                        >
                                            "History"
                                        </button>
                                        <button
                                            type="button"
                                            on:click=move |_| {
                                                if export_md.get_untracked().is_some() {
                                                    set_export_md.set(None);
                                                    return;
                                                }
                                                let session = session.clone();
                                                let oid = oid_export.clone();
                                                spawn_local(async move {
                                                    if let Ok(md) = api::export_document(
                                                            &session, &oid,
                                                        )
                                                        .await
                                                    {
                                                        set_export_md.set(Some(md.markdown));
                                                    }
                                                });
                                            }
                                        >
                                            "Export"
                                        </button>
                                    </div>
                                    <textarea
                                        class="doc-editor"
                                        rows="16"
                                        prop:value=move || draft.get()
                                        on:input=move |ev| {
                                            set_draft.set(event_target_value(&ev))
                                        }
                                    ></textarea>
                                    <SharePanel item_id=oid.clone() />
                                    {move || {
                                        export_md.get().map(|md| {
                                            view! {
                                                <div class="doc-export">
                                                    <div class="msg-side-head">"Markdown export"</div>
                                                    <pre>{md}</pre>
                                                </div>
                                            }
                                        })
                                    }}
                                    <h3>"Discussion"</h3>
                                    <div class="doc-comments">
                                        {move || {
                                            let items = comments.get();
                                            if items.is_empty() {
                                                return view! {
                                                    <p class="muted">"No comments yet."</p>
                                                }
                                                    .into_any();
                                            }
                                            items
                                                .into_iter()
                                                .map(|c| {
                                                    view! {
                                                        <div class="msg-reply">
                                                            <span class="msg-author">
                                                                {author_short(&c.author_id)}
                                                            </span> <span class="muted">
                                                                {msg_time(c.created_at)}
                                                            </span> " " <span>{c.text.clone()}</span>
                                                            {c
                                                                .resolved
                                                                .then(|| {
                                                                    view! {
                                                                        <span class="badge">"resolved"</span>
                                                                    }
                                                                })}
                                                        </div>
                                                    }
                                                        .into_any()
                                                })
                                                .collect::<Vec<_>>()
                                                .into_any()
                                        }}
                                    </div>
                                    <Composer
                                        variant="discussion"
                                        on_send=Callback::new(move |text: String| {
                                            add_comment_send(text)
                                        })
                                    />
                                </>
                            }
                                .into_any(),
                        )
                    }}
                </section>
                {move || {
                    if !show_history.get() || open_id.get().is_none() {
                        return view! { <span></span> }.into_any();
                    }
                    let load_history = hist_load_history.clone();
                    let open = hist_open.clone();
                    let load = hist_load.clone();
                    let session = hist_session.clone();
                    view! {
                        <div class="doc-history">
                            <div class="msg-side-head">"History"</div>
                            {move || {
                                let items = versions.get();
                                if items.is_empty() {
                                    return view! {
                                        <p class="muted">"No versions yet."</p>
                                    }
                                        .into_any();
                                }
                                let load_history = load_history.clone();
                                let open = open.clone();
                                let load = load.clone();
                                let session = session.clone();
                                items
                                    .into_iter()
                                    .rev()
                                    .map(|v| {
                                        let load_history = load_history.clone();
                                        let open_r = open.clone();
                                        let open_f = open.clone();
                                        let load_f = load.clone();
                                        let session_r = session.clone();
                                        let session_f = session.clone();
                                        let oid = open_id
                                            .get_untracked()
                                            .unwrap_or_default();
                                        let oid_r = oid.clone();
                                        let oid_f = oid.clone();
                                        let ordinal = v.ordinal;
                                        view! {
                                            <div class="doc-version">
                                                <span class="doc-version-main">
                                                    <span>
                                                        {format!(
                                                            "v{} · {}",
                                                            v.ordinal,
                                                            if v.name.is_empty() {
                                                                "(untitled)".to_string()
                                                            } else {
                                                                v.name.clone()
                                                            },
                                                        )}
                                                    </span>
                                                    <span class="muted">
                                                        {format!(
                                                            "{} · {}",
                                                            author_short(&v.primary_editor),
                                                            msg_time(v.created_at),
                                                        )}
                                                        {v
                                                            .restored_from
                                                            .map(|r| {
                                                                format!(" · restored from v{r}")
                                                            })}
                                                    </span>
                                                </span>
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        let session = session_r.clone();
                                                        let load_history = load_history
                                                            .clone();
                                                        let open = open_r.clone();
                                                        let oid = oid_r.clone();
                                                        spawn_local(async move {
                                                            if api::restore_document_version(
                                                                    &session, &oid, ordinal,
                                                                )
                                                                .await
                                                                .is_ok()
                                                            {
                                                                open(oid);
                                                                load_history();
                                                            }
                                                        });
                                                    }
                                                >
                                                    "Restore"
                                                </button>
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        let session = session_f.clone();
                                                        let load = load_f.clone();
                                                        let open = open_f.clone();
                                                        let oid_f = oid_f.clone();
                                                        spawn_local(async move {
                                                            if let Ok(fork) = api::fork_document_version(
                                                                    &session, &oid_f, ordinal,
                                                                )
                                                                .await
                                                            {
                                                                load();
                                                                open(fork.id);
                                                            }
                                                        });
                                                    }
                                                >
                                                    "Fork"
                                                </button>
                                            </div>
                                        }
                                            .into_any()
                                    })
                                    .collect::<Vec<_>>()
                                    .into_any()
                            }}
                        </div>
                    }
                        .into_any()
                }}
            </div>
        </div>
    }
}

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
    let (draft_fields, set_draft_fields) = signal(Vec::<serde_json::Value>::new());
    let (show_fields, set_show_fields) = signal(false);
    let (rename_target, set_rename_target) = signal(Option::<String>::None);
    let (rename_text, set_rename_text) = signal(String::new());
    let (new_field_label, set_new_field_label) = signal(String::new());
    let (new_field_type, set_new_field_type) = signal("text".to_string());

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
                    Ok(mut detail) => {
                        // db_fields carries soft-deleted
                        // fields; the table and the fields
                        // manager show live fields only.
                        detail.fields.retain(|f| f.state != "Deleted");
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
            let specs = draft_fields.get_untracked();
            spawn_local(async move {
                let result = if specs.is_empty() {
                    api::create_database(&session, &trimmed).await
                } else {
                    api::create_database_with_fields(
                        &session,
                        &trimmed,
                        serde_json::Value::Array(specs),
                    )
                    .await
                };
                match result {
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

    let add_field: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let load = load.clone();
        Arc::new(move || {
            let (Some(db_id), label) = (
                database_id.get_untracked(),
                new_field_label.get_untracked().trim().to_string(),
            ) else {
                return;
            };
            if label.is_empty() {
                return;
            }
            let ty = new_field_type.get_untracked();
            let slug = {
                let mut out = String::new();
                for (wi, word) in label
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| !w.is_empty())
                    .enumerate()
                {
                    if wi == 0 {
                        out.push_str(&word.to_lowercase());
                    } else {
                        let mut chars = word.chars();
                        if let Some(first) = chars.next() {
                            out.extend(first.to_uppercase());
                            out.push_str(&chars.as_str().to_lowercase());
                        }
                    }
                }
                if out.is_empty() {
                    out.push_str("field");
                }
                out
            };
            let mut spec = serde_json::json!({
                "name": slug,
                "label": label,
                "type": ty,
            });
            if ty == "select" || ty == "multi_select" {
                spec["options"] = serde_json::json!([
                    { "value": "open", "label": "Open" },
                    { "value": "done", "label": "Done" },
                ]);
            }
            let session = session.clone();
            let load = load.clone();
            spawn_local(async move {
                match api::add_database_field(&session, &db_id, spec).await {
                    Ok(_) => {
                        set_new_field_label.set(String::new());
                        load(db_id);
                    }
                    Err(e) => set_error.set(Some(err_string(&e))),
                }
            });
        })
    };

    let rename_field: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let load = load.clone();
        Arc::new(move || {
            let (Some(db_id), Some(field_id), label) = (
                database_id.get_untracked(),
                rename_target.get_untracked(),
                rename_text.get_untracked().trim().to_string(),
            ) else {
                return;
            };
            if label.is_empty() {
                return;
            }
            let session = session.clone();
            let load = load.clone();
            spawn_local(async move {
                match api::rename_database_field(&session, &field_id, &label).await {
                    Ok(_) => {
                        set_rename_target.set(None);
                        load(db_id);
                    }
                    Err(e) => set_error.set(Some(err_string(&e))),
                }
            });
        })
    };

    let delete_field: Arc<dyn Fn(String) + Send + Sync> = {
        let session = session.clone();
        let load = load.clone();
        Arc::new(move |field_id: String| {
            let Some(db_id) = database_id.get_untracked() else { return };
            let session = session.clone();
            let load = load.clone();
            spawn_local(async move {
                match api::delete_database_field(&session, &field_id).await {
                    Ok(_) => load(db_id),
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
                    <div class="db-create">
                        <div class="msg-side-head">"1 · Start from a template or blank"</div>
                        <div class="row">
                            <button
                                type="button"
                                on:click=move |_| {
                                    set_draft_fields.set(vec![
                                        serde_json::json!({"name": "name", "label": "Name", "type": "text"}),
                                    ]);
                                }
                            >
                                "Blank"
                            </button>
                            <button
                                type="button"
                                on:click=move |_| {
                                    set_draft_fields.set(vec![
                                        serde_json::json!({"name": "title", "label": "Title", "type": "text"}),
                                        serde_json::json!({"name": "status", "label": "Status", "type": "select", "options": [
                                            {"value": "to_do", "label": "To do"},
                                            {"value": "in_progress", "label": "In progress"},
                                            {"value": "done", "label": "Done"},
                                        ]}),
                                        serde_json::json!({"name": "dueDate", "label": "Due date", "type": "date"}),
                                        serde_json::json!({"name": "priority", "label": "Priority", "type": "select", "options": [
                                            {"value": "low", "label": "Low"},
                                            {"value": "medium", "label": "Medium"},
                                            {"value": "high", "label": "High"},
                                        ]}),
                                    ]);
                                }
                            >
                                "Tasks tracker"
                            </button>
                            <button
                                type="button"
                                on:click=move |_| {
                                    set_draft_fields.set(vec![
                                        serde_json::json!({"name": "name", "label": "Name", "type": "text"}),
                                        serde_json::json!({"name": "email", "label": "Email", "type": "email"}),
                                        serde_json::json!({"name": "phone", "label": "Phone", "type": "phone"}),
                                        serde_json::json!({"name": "company", "label": "Company", "type": "text"}),
                                    ]);
                                }
                            >
                                "Contacts"
                            </button>
                        </div>
                        <div class="msg-side-head">"2 · Name it"</div>
                        <crate::crm::TextInput
                            value=name.into()
                            on_change=Callback::new(move |v: String| set_name.set(v))
                            placeholder="New database name".to_string()
                            on_enter=Callback::new(move |_| create_enter())
                        />
                        <div class="msg-side-head">"3 · Fields"</div>
                        <div class="db-draft-fields">
                            {move || {
                                draft_fields
                                    .get()
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, spec)| {
                                        let label = spec["label"].as_str().unwrap_or("").to_string();
                                        let ty = spec["type"].as_str().unwrap_or("text").to_string();
                                        view! {
                                            <div class="db-draft-row">
                                                <input
                                                    prop:value=label
                                                    placeholder="Field label"
                                                    on:input=move |ev| {
                                                        let v = event_target_value(&ev);
                                                        let slug = {
                                                                    let mut out = String::new();
                                                                    for (wi, word) in v
                                                                        .split(|c: char| !c.is_alphanumeric())
                                                                        .filter(|w| !w.is_empty())
                                                                        .enumerate()
                                                                    {
                                                                        if wi == 0 {
                                                                            out.push_str(&word.to_lowercase());
                                                                        } else {
                                                                            let mut chars = word.chars();
                                                                            if let Some(first) = chars.next() {
                                                                                out.extend(first.to_uppercase());
                                                                                out.push_str(&chars.as_str().to_lowercase());
                                                                            }
                                                                        }
                                                                    }
                                                                    if out.is_empty() {
                                                                        out.push_str("field");
                                                                    }
                                                                    out
                                                                };
                                                        set_draft_fields.update(|fields| {
                                                            if let Some(f) = fields.get_mut(i) {
                                                                f["label"] = serde_json::json!(v);
                                                                f["name"] = serde_json::json!(slug);
                                                            }
                                                        });
                                                    }
                                                />
                                                <select
                                                    prop:value=ty
                                                    on:change=move |ev| {
                                                        let v = event_target_value(&ev);
                                                        set_draft_fields.update(|fields| {
                                                            if let Some(f) = fields.get_mut(i) {
                                                                f["type"] = serde_json::json!(v);
                                                            }
                                                        });
                                                    }
                                                >
                                                    <option value="text">"Text"</option>
                                                    <option value="long_text">"Long text"</option>
                                                    <option value="number">"Number"</option>
                                                    <option value="checkbox">"Checkbox"</option>
                                                    <option value="date">"Date"</option>
                                                    <option value="date_time">"Date & time"</option>
                                                    <option value="select">"Select"</option>
                                                    <option value="multi_select">"Multi-select"</option>
                                                    <option value="currency">"Currency"</option>
                                                    <option value="rating">"Rating"</option>
                                                    <option value="url">"URL"</option>
                                                    <option value="email">"Email"</option>
                                                    <option value="phone">"Phone"</option>
                                                </select>
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        set_draft_fields.update(|fields| {
                                                            if i < fields.len() {
                                                                fields.remove(i);
                                                            }
                                                        });
                                                    }
                                                >
                                                    "Remove"
                                                </button>
                                            </div>
                                        }
                                    })
                                    .collect::<Vec<_>>()
                            }}
                        </div>
                        <div class="row">
                            <button
                                type="button"
                                on:click=move |_| {
                                    set_draft_fields.update(|fields| {
                                        fields.push(serde_json::json!({
                                            "name": "field",
                                            "label": "Field",
                                            "type": "text",
                                        }));
                                    });
                                }
                            >
                                "Add field"
                            </button>
                            <span class="muted">
                                "Select fields created here start with Open / Done options."
                            </span>
                        </div>
                        <div class="row">
                            <crate::components::PrimaryButton on_click=Callback::new(
                                move |_| create(),
                            )>
                                Create database
                            </crate::components::PrimaryButton>
                        </div>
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
                    let add_field_d = add_field.clone();
                    let rename_field_d = rename_field.clone();
                    let delete_field_d = delete_field.clone();
                    view! {
                        <>
                            <h3>{detail.database.name.clone()}</h3>
                            <div class="row">
                                <button
                                    type="button"
                                    on:click=move |_| {
                                        set_show_fields.update(|v| *v = !*v)
                                    }
                                >
                                    "Fields"
                                </button>
                            </div>
                            {move || {
                                if !show_fields.get() {
                                    return view! { <></> }.into_any();
                                }
                                let Some(detail_now) = data.get() else {
                                    return view! { <></> }.into_any();
                                };
                                let add_field = add_field_d.clone();
                                let rename_field = rename_field_d.clone();
                                let delete_field = delete_field_d.clone();
                                view! {
                                    <div class="db-fields-panel">
                                        {detail_now
                                            .fields
                                            .iter()
                                            .map(|f| {
                                                let delete_field = delete_field.clone();
                                                let fid = f.id.clone();
                                                let fid_r = fid.clone();
                                                view! {
                                                    <div class="db-field-row">
                                                        <span class="db-field-main">
                                                            <span>{f.label.clone()}</span>
                                                            <span class="muted">
                                                                {f.field_type.clone()}
                                                                {f
                                                                    .system
                                                                    .then(|| " · system".to_string())}
                                                            </span>
                                                        </span>
                                                        <button
                                                            type="button"
                                                            on:click={
                                                                let label = f.label.clone();
                                                                move |_| {
                                                                    set_rename_target
                                                                        .set(Some(fid_r.clone()));
                                                                    set_rename_text.set(label.clone());
                                                                }
                                                            }
                                                        >
                                                            "Rename"
                                                        </button>
                                                        <button
                                                            type="button"
                                                            on:click=move |_| delete_field(fid.clone())
                                                        >
                                                            "Delete"
                                                        </button>
                                                    </div>
                                                }
                                            })
                                            .collect::<Vec<_>>()}
                                        {move || {
                                            rename_target.get().map(|_| {
                                                let rename_field = rename_field.clone();
                                                view! {
                                                    <div class="row">
                                                        <input
                                                            prop:value=move || rename_text.get()
                                                            on:input=move |ev| {
                                                                set_rename_text
                                                                    .set(event_target_value(&ev))
                                                            }
                                                            placeholder="New field label"
                                                        />
                                                        <button
                                                            class="primary"
                                                            on:click=move |_| rename_field()
                                                        >
                                                            "Save rename"
                                                        </button>
                                                        <button
                                                            type="button"
                                                            on:click=move |_| {
                                                                set_rename_target.set(None)
                                                            }
                                                        >
                                                            "Cancel"
                                                        </button>
                                                    </div>
                                                }
                                            })
                                        }}
                                        <div class="row">
                                            <input
                                                prop:value=move || new_field_label.get()
                                                on:input=move |ev| {
                                                    set_new_field_label
                                                        .set(event_target_value(&ev))
                                                }
                                                placeholder="New field label"
                                            />
                                            <select
                                                prop:value=move || new_field_type.get()
                                                on:change=move |ev| {
                                                    set_new_field_type
                                                        .set(event_target_value(&ev))
                                                }
                                            >
                                                <option value="text">"Text"</option>
                                                <option value="long_text">"Long text"</option>
                                                <option value="number">"Number"</option>
                                                <option value="checkbox">"Checkbox"</option>
                                                <option value="date">"Date"</option>
                                                <option value="date_time">"Date & time"</option>
                                                <option value="select">"Select"</option>
                                                <option value="multi_select">"Multi-select"</option>
                                                <option value="currency">"Currency"</option>
                                                <option value="rating">"Rating"</option>
                                                <option value="url">"URL"</option>
                                                <option value="email">"Email"</option>
                                                <option value="phone">"Phone"</option>
                                            </select>
                                            <button class="primary" on:click=move |_| add_field()>
                                                "Add field"
                                            </button>
                                        </div>
                                    </div>
                                }
                                    .into_any()
                            }}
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
                                                    set_show_fields.set(true)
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
    let done_only = initial_arg.as_deref() == Some("done");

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
                    let mut loaded_groups = result.groups;
                    if done_only {
                        for g in &mut loaded_groups {
                            g.tasks.retain(|task| task.status == "Completed");
                        }
                        loaded_groups.retain(|g| !g.tasks.is_empty());
                    }
                    set_groups.set(loaded_groups);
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

    let (open_task, set_open_task) = signal(Option::<TaskView>::None);
    let (comments, set_comments) = signal(Vec::<DiscussionCommentView>::new());
    let (edit_title, set_edit_title) = signal(String::new());
    let (edit_desc, set_edit_desc) = signal(String::new());
    let (project_name, set_project_name) = signal(String::new());

    let load_comments: Arc<dyn Fn(String) + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move |task_id: String| {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            spawn_local(async move {
                if let Ok(result) = api::task_comments(&session, &task_id).await {
                    set_comments.set(result.comments);
                }
            });
        })
    };
    let open_detail: Arc<dyn Fn(TaskView) + Send + Sync> = {
        let load_comments = load_comments.clone();
        Arc::new(move |task: TaskView| {
            set_edit_title.set(task.title.clone());
            set_edit_desc.set(task.description_text.clone());
            let id = task.id.clone();
            set_open_task.set(Some(task));
            load_comments(id);
        })
    };

    // The detail card's render closure takes its own
    // clones so the groups/board closures keep theirs.
    let detail_session = session.clone();
    let detail_load = load.clone();
    let detail_comments = load_comments.clone();
    let project_session = session.clone();
    let project_load = load.clone();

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
                            <button
                                class="nav"
                                class:active=move || form.get() == f
                                on:click=move |_| set_form.set(f)
                            >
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
                let task = open_task.get()?;
                let session_d = detail_session.clone();
                let load_d = detail_load.clone();
                let load_comments_d = detail_comments.clone();
                let task_id = task.id.clone();
                let status_now = task.status.clone();
                let priority_now = task.priority.clone().unwrap_or_default();
                let due_now = task.due_date.clone().unwrap_or_default();
                let project_label = task
                    .project_id
                    .as_ref()
                    .and_then(|pid| {
                        projects
                            .get()
                            .iter()
                            .find(|p| &p.id == pid)
                            .map(|p| p.name.clone())
                    })
                    .unwrap_or_else(|| "No project".to_string());
                let assignee_count = task.assignees.len();
                Some(view! {
                    <div class="task-detail">
                        <div class="task-detail-head">
                            <h3>{task.title.clone()}</h3>
                            <button class="nav" on:click=move |_| set_open_task.set(None)>
                                Close
                            </button>
                        </div>
                        <div class="row">
                            <input
                                prop:value=move || edit_title.get()
                                on:input=move |ev| set_edit_title.set(event_target_value(&ev))
                                placeholder="Task title"
                            />
                            <button
                                class="nav"
                                on:click={
                                    let session = session_d.clone();
                                    let load = load_d.clone();
                                    let id = task_id.clone();
                                    move |_| {
                                        let session = session.clone();
                                        let load = load.clone();
                                        let id = id.clone();
                                        let title = edit_title.get_untracked();
                                        spawn_local(async move {
                                            match api::rename_task(&session, &id, &title).await {
                                                Ok(updated) => {
                                                    set_open_task.set(Some(updated));
                                                    load();
                                                }
                                                Err(e) => set_error.set(Some(e.message)),
                                            }
                                        });
                                    }
                                }
                            >
                                Save title
                            </button>
                        </div>
                        <div class="row task-detail-fields">
                            <label>
                                "Status "
                                <select
                                    prop:value=status_now
                                    on:change={
                                        let session = session_d.clone();
                                        let load = load_d.clone();
                                        let id = task_id.clone();
                                        move |ev| {
                                            let session = session.clone();
                                            let load = load.clone();
                                            let id = id.clone();
                                            let value = event_target_value(&ev);
                                            spawn_local(async move {
                                                match api::set_task_status(&session, &id, &value)
                                                    .await
                                                {
                                                    Ok(updated) => {
                                                        set_open_task.set(Some(updated));
                                                        load();
                                                    }
                                                    Err(e) => set_error.set(Some(e.message)),
                                                }
                                            });
                                        }
                                    }
                                >
                                    {["Not Started", "In Progress", "In Review", "Completed", "Canceled"]
                                        .into_iter()
                                        .map(|s| view! { <option value=s>{s}</option> })
                                        .collect::<Vec<_>>()}
                                </select>
                            </label>
                            <label>
                                "Priority "
                                <select
                                    prop:value=priority_now
                                    on:change={
                                        let session = session_d.clone();
                                        let load = load_d.clone();
                                        let id = task_id.clone();
                                        move |ev| {
                                            let session = session.clone();
                                            let load = load.clone();
                                            let id = id.clone();
                                            let value = event_target_value(&ev);
                                            spawn_local(async move {
                                                let priority =
                                                    if value.is_empty() { None } else { Some(value.as_str()) };
                                                match api::set_task_priority(&session, &id, priority)
                                                    .await
                                                {
                                                    Ok(updated) => {
                                                        set_open_task.set(Some(updated));
                                                        load();
                                                    }
                                                    Err(e) => set_error.set(Some(e.message)),
                                                }
                                            });
                                        }
                                    }
                                >
                                    <option value="">"No priority"</option>
                                    {["Low", "Medium", "High", "Urgent"]
                                        .into_iter()
                                        .map(|s| view! { <option value=s>{s}</option> })
                                        .collect::<Vec<_>>()}
                                </select>
                            </label>
                            <label>
                                "Due "
                                <input
                                    type="date"
                                    prop:value=due_now
                                    on:change={
                                        let session = session_d.clone();
                                        let load = load_d.clone();
                                        let id = task_id.clone();
                                        move |ev| {
                                            let session = session.clone();
                                            let load = load.clone();
                                            let id = id.clone();
                                            let value = event_target_value(&ev);
                                            spawn_local(async move {
                                                let due =
                                                    if value.is_empty() { None } else { Some(value.as_str()) };
                                                match api::set_task_due(&session, &id, due).await {
                                                    Ok(updated) => {
                                                        set_open_task.set(Some(updated));
                                                        load();
                                                    }
                                                    Err(e) => set_error.set(Some(e.message)),
                                                }
                                            });
                                        }
                                    }
                                />
                            </label>
                        </div>
                        <p class="muted">
                            {format!("{project_label} · {assignee_count} assignee(s)")}
                        </p>
                        <textarea
                            class="task-desc"
                            rows="3"
                            prop:value=move || edit_desc.get()
                            on:input=move |ev| set_edit_desc.set(event_target_value(&ev))
                            placeholder="Description"
                        ></textarea>
                        <div class="row">
                            <button
                                class="nav"
                                on:click={
                                    let session = session_d.clone();
                                    let id = task_id.clone();
                                    move |_| {
                                        let session = session.clone();
                                        let id = id.clone();
                                        let text = edit_desc.get_untracked();
                                        spawn_local(async move {
                                            match api::set_task_description(&session, &id, &text)
                                                .await
                                            {
                                                Ok(updated) => set_open_task.set(Some(updated)),
                                                Err(e) => set_error.set(Some(e.message)),
                                            }
                                        });
                                    }
                                }
                            >
                                Save description
                            </button>
                            <button
                                class="nav danger"
                                on:click={
                                    let session = session_d.clone();
                                    let load = load_d.clone();
                                    let id = task_id.clone();
                                    move |_| {
                                        let session = session.clone();
                                        let load = load.clone();
                                        let id = id.clone();
                                        spawn_local(async move {
                                            match api::delete_task(&session, &id).await {
                                                Ok(_) => {
                                                    set_open_task.set(None);
                                                    load();
                                                }
                                                Err(e) => set_error.set(Some(e.message)),
                                            }
                                        });
                                    }
                                }
                            >
                                Delete task
                            </button>
                        </div>
                        <h4>Comments</h4>
                        <ul class="entries">
                            {move || {
                                comments
                                    .get()
                                    .into_iter()
                                    .map(|c| {
                                        let when = inbox_rel_time(c.created_at);
                                        view! {
                                            <li class="entry">
                                                <div class="entry-main">
                                                    <span>{c.text.clone()}</span>
                                                    <span class="muted">
                                                        {format!("{} · {}", &c.author_id[..8.min(c.author_id.len())], when)}
                                                    </span>
                                                </div>
                                            </li>
                                        }
                                    })
                                    .collect::<Vec<_>>()
                            }}
                        </ul>
                        <crate::crm2::Composer
                            variant="comment"
                            on_send=Callback::new({
                                let session = session_d.clone();
                                let load_comments = load_comments_d.clone();
                                let id = task_id.clone();
                                move |text: String| {
                                    let session = session.clone();
                                    let load_comments = load_comments.clone();
                                    let id = id.clone();
                                    spawn_local(async move {
                                        if api::add_task_comment(&session, &id, &text)
                                            .await
                                            .is_ok()
                                        {
                                            load_comments(id);
                                        }
                                    });
                                }
                            })
                        />
                    </div>
                })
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
                                                        let mut meta = match &task.priority {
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
                                                        if let Some(due) = &task.due_date {
                                                            meta.push_str(&format!(" · due {due}"));
                                                            let overdue = task
                                                                .due_millis
                                                                .map(|m| {
                                                                    m < js_sys::Date::now() as i64
                                                                        && task.status != "Completed"
                                                                        && task.status != "Canceled"
                                                                })
                                                                .unwrap_or(false);
                                                            if overdue {
                                                                meta.push_str(" · overdue");
                                                            }
                                                        }
                                                        let task_open = task.clone();
                                                        view! {
                                                            <li class="entry">
                                                                <div
                                                                    class="entry-main"
                                                                    on:click={
                                                                        let open_detail = open_detail.clone();
                                                                        move |_| open_detail(task_open.clone())
                                                                    }
                                                                >
                                                                    <span>{task.title.clone()}</span>
                                                                    <span class="muted">{meta}</span>
                                                                </div>
                                                                <button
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
            <div class="row">
                <input
                    prop:value=move || project_name.get()
                    on:input=move |ev| set_project_name.set(event_target_value(&ev))
                    placeholder="New project name"
                />
                <button
                    class="nav"
                    on:click={
                        let session = project_session.clone();
                        let load = project_load.clone();
                        move |_| {
                            let name_now = project_name.get_untracked().trim().to_string();
                            if name_now.is_empty() {
                                return;
                            }
                            let session = session.clone();
                            let load = load.clone();
                            spawn_local(async move {
                                match api::create_project(&session, &name_now).await {
                                    Ok(_) => {
                                        set_project_name.set(String::new());
                                        load();
                                    }
                                    Err(e) => set_error.set(Some(e.message)),
                                }
                            });
                        }
                    }
                >
                    Create project
                </button>
            </div>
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

/* --------------------------------------------- messages */

fn msg_time(millis: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(millis as f64));
    let s: String = d.to_locale_string("en-US", &js_sys::Object::new()).into();
    s
}

fn author_short(id: &str) -> String {
    id.chars().take(8).collect()
}

fn author_initial(id: &str) -> String {
    id.chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".to_string())
}

fn author_hue(id: &str) -> u32 {
    id.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32)) % 360
}

/// Messages (cards 39–40): a channel column, a channel
/// header, composed message rows, a thread panel, and the
/// library Composer for both the channel and thread replies.
#[component]
pub fn MessagesPane(initial_space_id: Option<String>) -> impl IntoView {
    let session = session();
    let (spaces, set_spaces) = signal(Vec::<SpaceView>::new());
    let (directory, set_directory) = signal(Vec::<SpaceView>::new());
    {
        let initial = initial_space_id.clone();
        Effect::new(move |_| {
            let _ = directory.get();
            if initial.as_deref() == Some("directory") {
                scroll_to_id("msg-directory");
            }
        });
    }
    let (selected, set_selected) = signal(Option::<String>::None);
    let (messages, set_messages) = signal(Vec::<MessageView>::new());
    let (channel_name, set_channel_name) = signal(String::new());
    let (thread, set_thread) = signal(Option::<ThreadView>::None);
    let (notice, set_notice) = signal(Option::<String>::None);

    // Futures this pane spawns may complete after the pane
    // has been swapped away; their completions must not
    // touch this pane's state once it is gone (a read of
    // disposed state traps the wasm runtime).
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
                    Err(_) => set_notice.set(Some("Could not load messages.".to_string())),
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
            set_thread.set(None);
            load_messages();
        });
    }

    let send_text: Arc<dyn Fn(String) + Send + Sync> = {
        let session = session.clone();
        let load_messages = load_messages.clone();
        let load_spaces = load_spaces.clone();
        Arc::new(move |text: String| {
            let Some(space_id) = selected.get_untracked() else { return };
            let session = session.clone();
            let load_messages = load_messages.clone();
            let load_spaces = load_spaces.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    api::send_message(&session, &space_id, &text, None).await?;
                    load_messages();
                    api::mark_space_read(&session, &space_id).await?;
                    load_spaces();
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
                    Err(_) => set_notice.set(Some("Could not open the thread.".to_string())),
                }
            });
        })
    };

    let reply_text: Arc<dyn Fn(String) + Send + Sync> = {
        let session = session.clone();
        let load_messages = load_messages.clone();
        Arc::new(move |text: String| {
            let Some(space_id) = selected.get_untracked() else { return };
            let Some(root_id) = thread.get_untracked().map(|t| t.root.id) else {
                return;
            };
            let session = session.clone();
            let load_messages = load_messages.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    api::send_message(&session, &space_id, &text, Some(&root_id)).await?;
                    if let Ok(t) = api::message_thread(&session, &root_id).await {
                        set_thread.set(Some(t));
                    }
                    load_messages();
                    Ok(())
                }
                .await;
                if outcome.is_err() {
                    set_notice.set(Some("Reply was not sent.".to_string()));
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
    let open_thread_v = open_thread.clone();
    let load_messages_v = load_messages.clone();
    let send_v = send_text.clone();
    let reply_v = reply_text.clone();
    let load_spaces_v = load_spaces.clone();
    let session_head = session.clone();

    view! {
        <div class="surface msg">
            {move || notice.get().map(|n| view! { <p class="notice">{n}</p> })}
            <div class="msg-layout">
                <aside class="msg-channels">
                    <div class="msg-side-head">"Channels"</div>
                    <div class="msg-channel-list">
                        {move || {
                            let items = spaces.get();
                            if items.is_empty() {
                                return view! {
                                    <p class="muted">"No channels yet. Create the first one below."</p>
                                }
                                    .into_any();
                            }
                            items
                                .into_iter()
                                .map(|space| {
                                    let id = space.id.clone();
                                    let is_sel = selected.get_untracked().as_deref()
                                        == Some(space.id.as_str());
                                    view! {
                                        <button
                                            type="button"
                                            class=if is_sel {
                                                "msg-channel-row msg-channel-selected"
                                            } else {
                                                "msg-channel-row"
                                            }
                                            on:click=move |_| set_selected.set(Some(id.clone()))
                                        >
                                            <span class="msg-channel-name">
                                                {if space.name.is_empty() {
                                                    "Untitled".to_string()
                                                } else {
                                                    space.name.clone()
                                                }}
                                                {if space.archived {
                                                    " (archived)".to_string()
                                                } else {
                                                    String::new()
                                                }}
                                            </span>
                                            {space
                                                .unread_count
                                                .filter(|n| *n > 0)
                                                .map(|n| {
                                                    view! { <span class="badge">{n}</span> }
                                                })}
                                        </button>
                                    }
                                        .into_any()
                                })
                                .collect::<Vec<_>>()
                                .into_any()
                        }}
                    </div>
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
                                    <div class="msg-side-head" id="msg-directory">"Directory"</div>
                                    <div class="msg-channel-list">
                                        {joinable
                                            .into_iter()
                                            .map(|space| {
                                                let session = session_j.clone();
                                                let load_spaces = load_spaces.clone();
                                                let id = space.id.clone();
                                                view! {
                                                    <div class="msg-dir-row">
                                                        <span>{space.name.clone()}</span>
                                                        <button
                                                            type="button"
                                                            on:click=move |_| {
                                                                let session = session.clone();
                                                                let load_spaces = load_spaces
                                                                    .clone();
                                                                let id = id.clone();
                                                                spawn_local(async move {
                                                                    if api::join_space(
                                                                            &session, &id,
                                                                        )
                                                                        .await
                                                                        .is_ok()
                                                                    {
                                                                        load_spaces();
                                                                    }
                                                                });
                                                            }
                                                        >
                                                            "Join"
                                                        </button>
                                                    </div>
                                                }
                                            })
                                            .collect::<Vec<_>>()}
                                    </div>
                                </>
                            }
                        })
                    }}
                    <div class="msg-create">
                        <input
                            prop:value=move || channel_name.get()
                            on:input=move |ev| {
                                set_channel_name.set(event_target_value(&ev))
                            }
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
                            class="primary"
                            on:click={
                                let create_channel = create_channel.clone();
                                move |_| create_channel()
                            }
                        >
                            "Create"
                        </button>
                    </div>
                </aside>
                <section class="msg-convo">
                    {move || {
                        let selected_id = selected.get()?;
                        let space = spaces
                            .get()
                            .into_iter()
                            .find(|s| s.id == selected_id);
                        let open_thread = open_thread_v.clone();
                        let load_messages = load_messages_v.clone();
                        let send = send_v.clone();
                        let reply = reply_v.clone();
                        let load_spaces = load_spaces_v.clone();
                        let session_m = session_head.clone();
                        let session_msgs = session_m.clone();
                        let header = space.map(|space| {
                            let session = session_m.clone();
                            let load_spaces = load_spaces.clone();
                            let sid = selected_id.clone();
                            view! {
                                <header class="msg-header">
                                    <div class="msg-header-main">
                                        <span class="msg-header-name">
                                            {format!("# {}", space.name)}
                                        </span>
                                        <span class="muted">{space.kind.clone()}</span>
                                    </div>
                                    <button
                                        type="button"
                                        on:click=move |_| {
                                            let session = session.clone();
                                            let load_spaces = load_spaces.clone();
                                            let sid = sid.clone();
                                            spawn_local(async move {
                                                if api::mark_space_read(&session, &sid)
                                                    .await
                                                    .is_ok()
                                                {
                                                    load_spaces();
                                                }
                                            });
                                        }
                                    >
                                        "Mark read"
                                    </button>
                                </header>
                            }
                        });
                        Some(
                            view! {
                                <>
                                    {header}
                                    <div class="msg-list">
                                        {move || {
                                            let open_thread = open_thread.clone();
                                            let load_messages = load_messages.clone();
                                            let session_r = session_msgs.clone();
                                            let items = messages.get();
                                            if items.is_empty() {
                                                return view! {
                                                    <p class="muted">
                                                        "No messages yet. Start the conversation below."
                                                    </p>
                                                }
                                                    .into_any();
                                            }
                                            items
                                                .into_iter()
                                                .map(|message| {
                                                    message_row(
                                                        message,
                                                        session_r.clone(),
                                                        load_messages.clone(),
                                                        open_thread.clone(),
                                                    )
                                                })
                                                .collect::<Vec<_>>()
                                                .into_any()
                                        }}
                                    </div>
                                    {move || {
                                        thread.get().map(|t| {
                                            let reply = reply.clone();
                                            view! {
                                                <div class="msg-thread">
                                                    <div class="msg-thread-head">
                                                        <span>"Thread"</span>
                                                        <button
                                                            type="button"
                                                            on:click=move |_| set_thread.set(None)
                                                        >
                                                            "Close"
                                                        </button>
                                                    </div>
                                                    <div class="msg-thread-root">
                                                        <span class="msg-author">
                                                            {author_short(&t.root.author_id)}
                                                        </span> " " <span>{t.root.text.clone()}</span>
                                                    </div>
                                                    <div class="msg-thread-replies">
                                                        {t
                                                            .replies
                                                            .iter()
                                                            .map(|r| {
                                                                view! {
                                                                    <div class="msg-reply">
                                                                        <span class="msg-author">
                                                                            {author_short(&r.author_id)}
                                                                        </span> " " <span>{r.text.clone()}</span>
                                                                    </div>
                                                                }
                                                            })
                                                            .collect::<Vec<_>>()}
                                                    </div>
                                                    <Composer
                                                        variant="comment"
                                                        on_send=Callback::new(move |text: String| {
                                                            reply(text)
                                                        })
                                                    />
                                                </div>
                                            }
                                        })
                                    }}
                                    <Composer
                                        variant="channel"
                                        on_send=Callback::new(move |text: String| send(text))
                                    />
                                </>
                            }
                                .into_any(),
                        )
                    }}
                </section>
            </div>
        </div>
    }
}

/// One composed message row (card 39): avatar initial,
/// author line with time, text, reaction chips, and the
/// thread affordance.
fn message_row(
    message: MessageView,
    session: Session,
    load_messages: Arc<dyn Fn() + Send + Sync>,
    open_thread: Arc<dyn Fn(MessageView) + Send + Sync>,
) -> AnyView {
    let author = author_short(&message.author_id);
    let initial = author_initial(&message.author_id);
    let hue = author_hue(&message.author_id);
    let message_for_thread = message.clone();
    let thread_label = if message.reply_count > 0 {
        if message.collapsed_count > 0 {
            format!(
                "Thread · {} replies ({} more)",
                message.reply_count, message.collapsed_count
            )
        } else {
            format!("Thread · {} replies", message.reply_count)
        }
    } else {
        "Reply in thread".to_string()
    };
    view! {
        <div class="msg-row">
            <span
                class="msg-avatar"
                style=format!("background: hsl({hue} 45% 45%)")
            >
                {initial}
            </span>
            <div class="msg-body">
                <div class="msg-meta">
                    <span class="msg-author">{author}</span>
                    {if message.author_kind != "member" {
                        Some(view! { <span class="badge">{message.author_kind.clone()}</span> })
                    } else {
                        None
                    }}
                    <span class="muted">{msg_time(message.created_at)}</span>
                    {message
                        .edited_at
                        .map(|_| view! { <span class="muted">"(edited)"</span> })}
                </div>
                {if message.deleted {
                    view! { <p class="msg-text"><em>"Message deleted"</em></p> }.into_any()
                } else {
                    view! { <p class="msg-text">{message.text.clone()}</p> }.into_any()
                }}
                <div class="msg-actions">
                    {message
                        .reactions
                        .iter()
                        .map(|r| {
                            let session = session.clone();
                            let load_messages = load_messages.clone();
                            let mid = message.id.clone();
                            let symbol = r.symbol.clone();
                            let label = format!("{} {}", r.symbol, r.count);
                            view! {
                                <button
                                    type="button"
                                    class="chip"
                                    on:click=move |_| {
                                        let session = session.clone();
                                        let load_messages = load_messages.clone();
                                        let mid = mid.clone();
                                        let symbol = symbol.clone();
                                        spawn_local(async move {
                                            if api::react_to_message(&session, &mid, &symbol)
                                                .await
                                                .is_ok()
                                            {
                                                load_messages();
                                            }
                                        });
                                    }
                                >
                                    {label}
                                </button>
                            }
                        })
                        .collect::<Vec<_>>()}
                    <button
                        type="button"
                        class="chip"
                        on:click={
                            let session = session.clone();
                            let load_messages = load_messages.clone();
                            let mid = message.id.clone();
                            move |_| {
                                let session = session.clone();
                                let load_messages = load_messages.clone();
                                let mid = mid.clone();
                                spawn_local(async move {
                                    if api::react_to_message(&session, &mid, "👍")
                                        .await
                                        .is_ok()
                                    {
                                        load_messages();
                                    }
                                });
                            }
                        }
                    >
                        {"👍"}
                    </button>
                    <button
                        type="button"
                        class="chip"
                        on:click=move |_| open_thread(message_for_thread.clone())
                    >
                        {thread_label}
                    </button>
                </div>
            </div>
        </div>
    }
    .into_any()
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

/// Mail (cards 42–43): a folder sidebar with accounts and
/// classification, a thread list, and a reading pane with
/// the drafts and a composed draft editor. The provider
/// behind it is still the simulated one — stated, per the
/// standing record.
#[component]
pub fn MailPane(initial_arg: Option<String>) -> impl IntoView {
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
    let (folder, set_folder) = signal(Option::<String>::None);
    let (error, set_error) = signal(Option::<String>::None);

    // Futures this pane spawns may complete after the pane
    // has been swapped away; their completions must not
    // touch this pane's state once it is gone (a read of
    // disposed state traps the wasm runtime).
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

    // The shell sidebar steers this pane: "drafts" scrolls
    // to the drafts column; an account id scopes the thread
    // list to that connection.
    let (account_filter, set_account_filter) = signal(Option::<String>::None);
    {
        let initial = initial_arg.clone();
        Effect::new(move |_| {
            let _ = connections.get();
            match initial.as_deref() {
                Some("drafts") => scroll_to_id("mail-drafts"),
                Some(id) if !id.is_empty() => {
                    set_account_filter.set(Some(id.to_string()));
                }
                _ => {}
            }
        });
    }

    // Every mail action runs, then the pane reloads; a
    // failure surfaces as the pane's error line.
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
        <div class="surface mail">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <div class="mail-layout">
                <aside class="mail-side">
                    <div class="msg-side-head">"Folders"</div>
                    <div class="msg-channel-list">
                        {move || {
                            let all = threads.get();
                            let total = all.len();
                            let mut folders: Vec<(String, usize)> = Vec::new();
                            for t in &all {
                                if let Some(entry) =
                                    folders.iter_mut().find(|(f, _)| f == &t.thread.folder)
                                {
                                    entry.1 += 1;
                                } else {
                                    folders.push((t.thread.folder.clone(), 1));
                                }
                            }
                            let current = folder.get_untracked();
                            let mut rows = vec![
                                view! {
                                    <button
                                        type="button"
                                        class=if current.is_none() {
                                            "msg-channel-row msg-channel-selected"
                                        } else {
                                            "msg-channel-row"
                                        }
                                        on:click=move |_| set_folder.set(None)
                                    >
                                        <span>"All mail"</span>
                                        <span class="badge">{total}</span>
                                    </button>
                                }
                                    .into_any(),
                            ];
                            for (name, count) in folders {
                                let is_sel = current.as_deref() == Some(name.as_str());
                                let name_click = name.clone();
                                rows.push(
                                    view! {
                                        <button
                                            type="button"
                                            class=if is_sel {
                                                "msg-channel-row msg-channel-selected"
                                            } else {
                                                "msg-channel-row"
                                            }
                                            on:click=move |_| {
                                                set_folder.set(Some(name_click.clone()))
                                            }
                                        >
                                            <span>{name}</span>
                                            <span class="badge">{count}</span>
                                        </button>
                                    }
                                        .into_any(),
                                );
                            }
                            rows.into_any()
                        }}
                    </div>
                    <div class="msg-side-head">"Accounts"</div>
                    {move || {
                        connections
                            .get()
                            .is_empty()
                            .then(|| {
                                view! {
                                    <p class="muted">
                                        "No provider accounts connected. The provider is simulated until a real one is wired (Phase E)."
                                    </p>
                                }
                            })
                    }}
                    <div class="mail-accounts">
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
                                        <div class="mail-account">
                                            <div class="mail-account-main">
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
                                                        smeta
                                                            .push_str(&format!(" · last error: {err}"));
                                                    }
                                                    view! {
                                                        <div class="mail-stream">
                                                            <span class="muted">{smeta}</span>
                                                            <button
                                                                type="button"
                                                                on:click=move |_| {
                                                                    let session = session.clone();
                                                                    let stream_id = stream_id.clone();
                                                                    act(Box::pin(async move {
                                                                        api::run_backfill(
                                                                                &session, &stream_id,
                                                                            )
                                                                            .await?;
                                                                        Ok(())
                                                                    }));
                                                                }
                                                            >
                                                                "Sync"
                                                            </button>
                                                        </div>
                                                    }
                                                })
                                                .collect::<Vec<_>>()}
                                            {(conn.state
                                                == intendant_core_domain::syncprov::ConnectionState::Connected)
                                                .then(|| {
                                                    view! {
                                                        <button
                                                            type="button"
                                                            on:click=move |_| {
                                                                let session = session_d.clone();
                                                                let conn_id_d = conn_id_d.clone();
                                                                act_d(Box::pin(async move {
                                                                    api::disconnect_provider(
                                                                            &session, &conn_id_d,
                                                                        )
                                                                        .await?;
                                                                    Ok(())
                                                                }));
                                                            }
                                                        >
                                                            "Disconnect"
                                                        </button>
                                                    }
                                                })}
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()
                        }}
                    </div>
                    <div class="msg-create">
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
                            class="primary"
                            on:click={
                                let connect = connect.clone();
                                move |_| connect()
                            }
                        >
                            "Connect"
                        </button>
                    </div>
                    <div class="msg-side-head">"Classification"</div>
                    <label class="theme-picker">
                        "Sensitivity"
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
                            <option value="off">"Off"</option>
                            <option value="conservative">"Conservative"</option>
                            <option value="aggressive">"Aggressive"</option>
                        </select>
                    </label>
                </aside>
                <section class="mail-threads">
                    <div class="msg-side-head">"Threads"</div>
                    {move || {
                        let current = folder.get();
                        let account_now = account_filter.get();
                        let items: Vec<_> = threads
                            .get()
                            .into_iter()
                            .filter(|t| {
                                let folder_ok = current
                                    .as_ref()
                                    .map(|f| &t.thread.folder == f)
                                    .unwrap_or(true);
                                let account_ok = account_now
                                    .as_ref()
                                    .map(|a| &t.thread.connection_id.to_hex() == a)
                                    .unwrap_or(true);
                                folder_ok && account_ok
                            })
                            .collect();
                        if items.is_empty() {
                            return view! {
                                <p class="muted">
                                    "No mail threads here yet. Connect an account and sync, or switch folders."
                                </p>
                            }
                                .into_any();
                        }
                        items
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
                                let mut meta = format!(
                                    "{} · {}",
                                    view.thread.folder,
                                    msg_time(view.thread.last_activity_at),
                                );
                                if view.sync_partial {
                                    meta.push_str(" · sync partial");
                                }
                                if view.source_disconnected {
                                    meta.push_str(" · source disconnected");
                                }
                                let is_open = open_thread
                                    .get_untracked()
                                    .map(|o| o.thread.item_id.to_hex() == item_id)
                                    .unwrap_or(false);
                                view! {
                                    <button
                                        type="button"
                                        class=if is_open {
                                            "mail-thread-row msg-channel-selected"
                                        } else {
                                            "mail-thread-row"
                                        }
                                        on:click=move |_| {
                                            let session = session.clone();
                                            let item_id = item_id.clone();
                                            act(Box::pin(async move {
                                                let result = api::mail_thread(&session, &item_id)
                                                    .await?;
                                                set_open_thread.set(Some(result));
                                                Ok(())
                                            }));
                                        }
                                    >
                                        <span class="mail-thread-subject">{subject}</span>
                                        <span class="muted">{meta}</span>
                                    </button>
                                }
                                    .into_any()
                            })
                            .collect::<Vec<_>>()
                            .into_any()
                    }}
                </section>
                <section class="mail-read">
                    {move || {
                        match open_thread.get() {
                            None => {
                                view! {
                                    <p class="muted">"Select a thread to read it here."</p>
                                }
                                    .into_any()
                            }
                            Some(open) => {
                                view! {
                                    <div class="thread-read">
                                        <h4>{open.thread.subject.clone()}</h4>
                                        {open
                                            .messages
                                            .iter()
                                            .map(|message| {
                                                view! {
                                                    <div class="mail-message">
                                                        <div class="msg-meta">
                                                            <span class="msg-author">
                                                                {message.from.clone()}
                                                            </span>
                                                            <span class="badge">
                                                                {wire_str(&message.direction)}
                                                            </span>
                                                            <span class="muted">
                                                                {msg_time(message.sent_at)}
                                                            </span>
                                                        </div>
                                                        <p class="msg-text">{message.body.clone()}</p>
                                                    </div>
                                                }
                                            })
                                            .collect::<Vec<_>>()}
                                    </div>
                                }
                                    .into_any()
                            }
                        }
                    }}
                    <div class="msg-side-head" id="mail-drafts">"Drafts"</div>
                    {move || {
                        let items = drafts.get();
                        if items.is_empty() {
                            return view! { <p class="muted">"No drafts."</p> }.into_any();
                        }
                        items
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
                                    <div class="mail-draft">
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
                                        <div class="row">
                                            {draft
                                                .author_is_agent
                                                .then(|| {
                                                    view! {
                                                        <button
                                                            type="button"
                                                            on:click=move |_| {
                                                                let session = session_a.clone();
                                                                let id_a = id_a.clone();
                                                                act_a(Box::pin(async move {
                                                                    api::approve_draft(&session, &id_a)
                                                                        .await?;
                                                                    Ok(())
                                                                }));
                                                            }
                                                        >
                                                            "Approve"
                                                        </button>
                                                    }
                                                })}
                                            <button
                                                type="button"
                                                on:click=move |_| {
                                                    let session = session_s.clone();
                                                    let id_s = id_s.clone();
                                                    act_s(Box::pin(async move {
                                                        api::send_draft(&session, &id_s).await?;
                                                        Ok(())
                                                    }));
                                                }
                                            >
                                                "Send"
                                            </button>
                                        </div>
                                    </div>
                                }
                                    .into_any()
                            })
                            .collect::<Vec<_>>()
                            .into_any()
                    }}
                    <div class="mail-composer-card">
                        <div class="msg-side-head">"New draft"</div>
                        <input
                            placeholder="to (comma separated)"
                            prop:value=move || to.get()
                            on:input=move |ev| set_to.set(event_target_value(&ev))
                        />
                        <input
                            placeholder="subject"
                            prop:value=move || subject.get()
                            on:input=move |ev| set_subject.set(event_target_value(&ev))
                        />
                        <textarea
                            rows="6"
                            placeholder="body"
                            prop:value=move || body_text.get()
                            on:input=move |ev| set_body_text.set(event_target_value(&ev))
                        ></textarea>
                        <button
                            class="primary"
                            disabled=move || connections.get().is_empty()
                            on:click={
                                let act = act_save.clone();
                                let session = session.clone();
                                move |_| {
                                    let Some(first) = connections
                                        .get_untracked()
                                        .first()
                                        .cloned()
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
                            "Save draft"
                        </button>
                    </div>
                </section>
            </div>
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

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

fn cal_date(ms: i64) -> js_sys::Date {
    js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64))
}

fn cal_day_start(ms: i64) -> i64 {
    let d = cal_date(ms);
    d.set_hours(0);
    d.set_minutes(0);
    d.set_seconds(0);
    d.set_milliseconds(0);
    d.get_time() as i64
}

fn cal_add_days(ms: i64, n: i32) -> i64 {
    let d = cal_date(ms);
    js_sys::Date::new_with_year_month_day(
        d.get_full_year(),
        d.get_month() as i32,
        d.get_date() as i32 + n,
    )
    .get_time() as i64
}

fn cal_add_months(ms: i64, n: i32) -> i64 {
    let d = cal_date(ms);
    js_sys::Date::new_with_year_month_day(d.get_full_year(), d.get_month() as i32 + n, 1)
        .get_time() as i64
}

fn cal_week_start(ms: i64) -> i64 {
    let start = cal_day_start(ms);
    let dow = cal_date(start).get_day() as i32;
    cal_add_days(start, -dow)
}

fn cal_month_grid_start(ms: i64) -> i64 {
    let d = cal_date(ms);
    let first = js_sys::Date::new_with_year_month_day(
        d.get_full_year(),
        d.get_month() as i32,
        1,
    )
    .get_time() as i64;
    cal_week_start(first)
}

fn cal_same_day(a: i64, b: i64) -> bool {
    let (x, y) = (cal_date(a), cal_date(b));
    x.get_full_year() == y.get_full_year()
        && x.get_month() == y.get_month()
        && x.get_date() == y.get_date()
}

fn cal_day_label(ms: i64) -> String {
    let d = cal_date(ms);
    format!("{} {}", WEEKDAYS[d.get_day() as usize], d.get_date())
}

fn cal_time_label(ms: i64) -> String {
    let d = cal_date(ms);
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}

fn cal_month_title(ms: i64) -> String {
    let d = cal_date(ms);
    format!("{} {}", MONTHS[d.get_month() as usize], d.get_full_year())
}

fn cal_input_value(ms: i64) -> String {
    let d = cal_date(ms);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes()
    )
}

fn cal_parse_input(value: &str) -> Option<i64> {
    if value.trim().is_empty() {
        return None;
    }
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_str(value));
    let t = d.get_time();
    if t.is_nan() {
        None
    } else {
        Some(t as i64)
    }
}

type CalEvent = intendant_core_domain::calendar::CalendarEventRec;

/// Calendar (card 44): a real week grid and month view
/// over the events range API, an event editor on the
/// domain's edit_event (exposed over HTTP for this pass —
/// it had no route), and the connections + booking links
/// below. The domain has no reminder store, so the editor
/// covers title and start/end; reminders are a domain gap,
/// ledgered, not faked.
#[component]
pub fn CalendarPane(initial_arg: Option<String>) -> impl IntoView {
    let session = session();
    let (connections, set_connections) =
        signal(Vec::<intendant_core_domain::syncprov::ProviderConnection>::new());
    let (events, set_events) = signal(Vec::<CalEvent>::new());
    let (links, set_links) =
        signal(Vec::<intendant_core_domain::calendar::BookingLinkRec>::new());
    let (slots, set_slots) =
        signal(std::collections::HashMap::<String, Vec<(i64, i64)>>::new());
    let (mode, set_mode) = signal("week".to_string());
    let today_start = cal_day_start(js_sys::Date::now() as i64);
    let (anchor, set_anchor) = signal(today_start);
    let (selected, set_selected) = signal(Option::<String>::None);
    let (ed_title, set_ed_title) = signal(String::new());
    let (ed_start, set_ed_start) = signal(String::new());
    let (ed_end, set_ed_end) = signal(String::new());
    let (creating, set_creating) = signal(false);
    let (new_title, set_new_title) = signal(String::new());
    let (new_start, set_new_start) = signal(cal_input_value(today_start + 10 * 3_600_000));
    let (new_end, set_new_end) = signal(cal_input_value(today_start + 11 * 3_600_000));
    let (account, set_account) = signal(String::new());
    let (guest_name, set_guest_name) = signal(String::new());
    let (guest_email, set_guest_email) = signal(String::new());
    let (error, set_error) = signal(Option::<String>::None);

    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }

    // The shell sidebar steers this pane: the Booking links
    // page scrolls its section into view.
    {
        let initial = initial_arg.clone();
        Effect::new(move |_| {
            let _ = connections.get();
            if initial.as_deref() == Some("booking") {
                scroll_to_id("cal-booking");
            }
        });
    }

    let range_for = |mode: &str, anchor: i64| -> (i64, i64) {
        if mode == "month" {
            let start = cal_month_grid_start(anchor);
            (start, cal_add_days(start, 42))
        } else {
            let start = cal_week_start(anchor);
            (start, cal_add_days(start, 7))
        }
    };

    let load_events: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            let (from, to) = range_for(&mode.get_untracked(), anchor.get_untracked());
            spawn_local(async move {
                match api::calendar_events(&session, from, to).await {
                    Ok(result) => set_events.set(result.events),
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };
    {
        let load_events = load_events.clone();
        Effect::new(move |_| {
            // Reload whenever the visible range changes.
            let _ = mode.get();
            let _ = anchor.get();
            load_events();
        });
    }

    let load_all: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            spawn_local(async move {
                if let Ok(conns) = api::provider_connections(&session).await {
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
                }
                // There is no list route for booking links;
                // they surface here as they are created.
            });
        })
    };
    {
        let load_all = load_all.clone();
        Effect::new(move |_| {
            load_all();
        });
    }

    let act: Arc<dyn Fn(ActFuture) + Send + Sync> = {
        let load_events = load_events.clone();
        let load_all = load_all.clone();
        Arc::new(move |fut: ActFuture| {
            let load_events = load_events.clone();
            let load_all = load_all.clone();
            spawn_local(async move {
                match fut.await {
                    Ok(()) => {
                        load_events();
                        load_all();
                    }
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };

    let open_editor: Arc<dyn Fn(CalEvent) + Send + Sync> = Arc::new(move |event: CalEvent| {
        set_selected.set(Some(event.item_id.to_hex()));
        set_ed_title.set(event.title.clone());
        set_ed_start.set(cal_input_value(event.start_ms));
        set_ed_end.set(cal_input_value(event.end_ms));
        set_creating.set(false);
    });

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

    let save_edit: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let act = act.clone();
        Arc::new(move || {
            let Some(id) = selected.get_untracked() else { return };
            let Some(event) = events
                .get_untracked()
                .into_iter()
                .find(|e| e.item_id.to_hex() == id)
            else {
                return;
            };
            let session = session.clone();
            let act = act.clone();
            let title = ed_title.get_untracked();
            let start = cal_parse_input(&ed_start.get_untracked());
            let end = cal_parse_input(&ed_end.get_untracked());
            act(Box::pin(async move {
                api::edit_event(
                    &session,
                    &id,
                    serde_json::json!({
                        "base_version": event.version,
                        "title": title,
                        "start_ms": start,
                        "end_ms": end,
                    }),
                )
                .await?;
                Ok(())
            }));
        })
    };

    let create_event: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let act = act.clone();
        Arc::new(move || {
            let session = session.clone();
            let act = act.clone();
            let title = new_title.get_untracked();
            let start = cal_parse_input(&new_start.get_untracked());
            let end = cal_parse_input(&new_end.get_untracked());
            act(Box::pin(async move {
                api::create_event(
                    &session,
                    serde_json::json!({
                        "title": if title.is_empty() { "Event".to_string() } else { title },
                        "start_ms": start.unwrap_or(0),
                        "end_ms": end.unwrap_or(0),
                        "all_day": false,
                        "busy": true,
                        "attendees": [],
                    }),
                )
                .await?;
                set_creating.set(false);
                Ok(())
            }));
        })
    };

    let act_grid = act.clone();
    let act_links = act.clone();
    let act_create_link = act.clone();
    let open_editor_grid = open_editor.clone();
    let session_links = session.clone();
    let session_create_link = session.clone();
    let connect_v = connect.clone();
    let save_edit_v = save_edit.clone();
    let create_event_v = create_event.clone();

    view! {
        <div class="surface cal">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <div class="cal-toolbar">
                <div class="row">
                    <button
                        type="button"
                        on:click=move |_| {
                            let a = anchor.get_untracked();
                            set_anchor.set(if mode.get_untracked() == "month" {
                                cal_add_months(a, -1)
                            } else {
                                cal_add_days(a, -7)
                            });
                        }
                    >
                        "‹ Prev"
                    </button>
                    <button
                        type="button"
                        on:click=move |_| set_anchor.set(today_start)
                    >
                        "Today"
                    </button>
                    <button
                        type="button"
                        on:click=move |_| {
                            let a = anchor.get_untracked();
                            set_anchor.set(if mode.get_untracked() == "month" {
                                cal_add_months(a, 1)
                            } else {
                                cal_add_days(a, 7)
                            });
                        }
                    >
                        "Next ›"
                    </button>
                </div>
                <h3 class="cal-title">
                    {move || {
                        if mode.get() == "month" {
                            cal_month_title(anchor.get())
                        } else {
                            let start = cal_week_start(anchor.get());
                            format!(
                                "{} — {}",
                                cal_day_label(start),
                                cal_day_label(cal_add_days(start, 6)),
                            )
                        }
                    }}
                </h3>
                <div class="row">
                    <button
                        type="button"
                        class=move || if mode.get() == "week" { "primary" } else { "" }
                        on:click=move |_| set_mode.set("week".to_string())
                    >
                        "Week"
                    </button>
                    <button
                        type="button"
                        class=move || if mode.get() == "month" { "primary" } else { "" }
                        on:click=move |_| set_mode.set("month".to_string())
                    >
                        "Month"
                    </button>
                    <button
                        type="button"
                        class="primary"
                        on:click=move |_| {
                            set_creating.set(true);
                            set_selected.set(None);
                        }
                    >
                        "New event"
                    </button>
                </div>
            </div>
            {move || {
                let open_editor = open_editor_grid.clone();
                let all = events.get();
                if mode.get() == "month" {
                    let start = cal_month_grid_start(anchor.get());
                    let anchor_now = anchor.get();
                    view! {
                        <div class="cal-weekdays">
                            {["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
                                .iter()
                                .map(|d| view! { <span>{*d}</span> })
                                .collect::<Vec<_>>()}
                        </div>
                        <div class="cal-month">
                            {(0..42)
                                .map(|i| {
                                    let day = cal_add_days(start, i);
                                    let open_editor = open_editor.clone();
                                    let mut day_events: Vec<CalEvent> = all
                                        .iter()
                                        .filter(|e| cal_same_day(e.start_ms, day))
                                        .cloned()
                                        .collect();
                                    day_events.sort_by_key(|e| e.start_ms);
                                    let total = day_events.len();
                                    let shown = day_events.into_iter().take(3).collect::<Vec<_>>();
                                    let in_month = cal_date(day).get_month()
                                        == cal_date(anchor_now).get_month();
                                    let is_today = cal_same_day(day, today_start);
                                    view! {
                                        <div class=match (in_month, is_today) {
                                            (true, true) => "cal-cell cal-cell-today",
                                            (true, false) => "cal-cell",
                                            (false, true) => {
                                                "cal-cell cal-cell-out cal-cell-today"
                                            }
                                            (false, false) => "cal-cell cal-cell-out",
                                        }>
                                            <div class="cal-cell-head">
                                                {cal_date(day).get_date().to_string()}
                                            </div>
                                            {shown
                                                .into_iter()
                                                .map(|e| {
                                                    let open_editor = open_editor.clone();
                                                    view! {
                                                        <button
                                                            type="button"
                                                            class="cal-chip"
                                                            on:click=move |_| open_editor(e.clone())
                                                        >
                                                            {e.title.clone()}
                                                        </button>
                                                    }
                                                })
                                                .collect::<Vec<_>>()}
                                            {(total > 3)
                                                .then(|| {
                                                    view! {
                                                        <span class="muted">
                                                            {format!("+{} more", total - 3)}
                                                        </span>
                                                    }
                                                })}
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                        .into_any()
                } else {
                    let start = cal_week_start(anchor.get());
                    view! {
                        <div class="cal-week">
                            {(0..7)
                                .map(|i| {
                                    let day = cal_add_days(start, i);
                                    let open_editor = open_editor.clone();
                                    let mut day_events: Vec<CalEvent> = all
                                        .iter()
                                        .filter(|e| cal_same_day(e.start_ms, day))
                                        .cloned()
                                        .collect();
                                    day_events.sort_by_key(|e| e.start_ms);
                                    view! {
                                        <div class=if cal_same_day(day, today_start) {
                                            "cal-day cal-day-today"
                                        } else {
                                            "cal-day"
                                        }>
                                            <div class="cal-day-head">{cal_day_label(day)}</div>
                                            {if day_events.is_empty() {
                                                view! {
                                                    <p class="muted cal-empty">"—"</p>
                                                }
                                                    .into_any()
                                            } else {
                                                day_events
                                                    .into_iter()
                                                    .map(|e| {
                                                        let open_editor = open_editor.clone();
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class="cal-event"
                                                                on:click=move |_| {
                                                                    open_editor(e.clone())
                                                                }
                                                            >
                                                                <span class="cal-event-time">
                                                                    {if e.all_day {
                                                                        "all day".to_string()
                                                                    } else {
                                                                        format!(
                                                                            "{}–{}",
                                                                            cal_time_label(e.start_ms),
                                                                            cal_time_label(e.end_ms),
                                                                        )
                                                                    }}
                                                                </span>
                                                                <span>{e.title.clone()}</span>
                                                            </button>
                                                        }
                                                            .into_any()
                                                    })
                                                    .collect::<Vec<_>>()
                                                    .into_any()
                                            }}
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                        .into_any()
                }
            }}
            {move || {
                if creating.get() {
                    let create_event = create_event_v.clone();
                    return Some(view! {
                        <div class="cal-editor">
                            <div class="msg-side-head">"New event"</div>
                            <label class="cal-field">
                                "Title"
                                <input
                                    prop:value=move || new_title.get()
                                    on:input=move |ev| {
                                        set_new_title.set(event_target_value(&ev))
                                    }
                                />
                            </label>
                            <label class="cal-field">
                                "Start"
                                <input
                                    type="datetime-local"
                                    prop:value=move || new_start.get()
                                    on:input=move |ev| {
                                        set_new_start.set(event_target_value(&ev))
                                    }
                                />
                            </label>
                            <label class="cal-field">
                                "End"
                                <input
                                    type="datetime-local"
                                    prop:value=move || new_end.get()
                                    on:input=move |ev| {
                                        set_new_end.set(event_target_value(&ev))
                                    }
                                />
                            </label>
                            <div class="row">
                                <button
                                    class="primary"
                                    on:click=move |_| create_event()
                                >
                                    "Create event"
                                </button>
                                <button
                                    type="button"
                                    on:click=move |_| set_creating.set(false)
                                >
                                    "Close"
                                </button>
                            </div>
                        </div>
                    }
                        .into_any());
                }
                let id = selected.get()?;
                let event = events.get().into_iter().find(|e| e.item_id.to_hex() == id)?;
                let save_edit = save_edit_v.clone();
                let act = act_grid.clone();
                let session = session.clone();
                let item_id = event.item_id.to_hex();
                Some(
                    view! {
                        <div class="cal-editor">
                            <div class="msg-side-head">"Event"</div>
                            <p class="muted">
                                {format!(
                                    "{} · organiser {}",
                                    wire_str(&event.state),
                                    event.organizer_email.clone(),
                                )}
                                {event
                                    .association_flag
                                    .clone()
                                    .map(|flag| format!(" · association flagged: {flag}"))}
                            </p>
                            <label class="cal-field">
                                "Title"
                                <input
                                    prop:value=move || ed_title.get()
                                    on:input=move |ev| {
                                        set_ed_title.set(event_target_value(&ev))
                                    }
                                />
                            </label>
                            <label class="cal-field">
                                "Start"
                                <input
                                    type="datetime-local"
                                    prop:value=move || ed_start.get()
                                    on:input=move |ev| {
                                        set_ed_start.set(event_target_value(&ev))
                                    }
                                />
                            </label>
                            <label class="cal-field">
                                "End"
                                <input
                                    type="datetime-local"
                                    prop:value=move || ed_end.get()
                                    on:input=move |ev| set_ed_end.set(event_target_value(&ev))
                                />
                            </label>
                            <div class="row">
                                <button class="primary" on:click=move |_| save_edit()>
                                    "Save changes"
                                </button>
                                <button
                                    type="button"
                                    on:click=move |_| {
                                        let session = session.clone();
                                        let item_id = item_id.clone();
                                        act(Box::pin(async move {
                                            api::cancel_event(&session, &item_id).await?;
                                            Ok(())
                                        }));
                                    }
                                >
                                    "Cancel event"
                                </button>
                                <button
                                    type="button"
                                    on:click=move |_| set_selected.set(None)
                                >
                                    "Close"
                                </button>
                            </div>
                            <p class="muted">
                                "Reminders are not stored by this domain yet — the editor covers title and time."
                            </p>
                        </div>
                    }
                        .into_any(),
                )
            }}
            <div class="cal-lower">
                <section id="cal-calendars">
                    <h3>Calendars</h3>
                    {move || {
                        connections
                            .get()
                            .is_empty()
                            .then(|| {
                                view! {
                                    <p class="pane-empty">
                                        "No calendars connected. Events you create here are stored locally."
                                    </p>
                                }
                            })
                    }}
                    <ul class="entries">
                        {move || {
                            connections
                                .get()
                                .into_iter()
                                .map(|conn| {
                                    let mut meta = wire_str(&conn.state);
                                    if conn.source_disconnected {
                                        meta.push_str(
                                            " · source disconnected (booking paused)",
                                        );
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
                                let connect = connect_v.clone();
                                move |ev: leptos::ev::KeyboardEvent| {
                                    if ev.key() == "Enter" {
                                        connect();
                                    }
                                }
                            }
                        />
                        <button
                            class="primary"
                            on:click={
                                let connect = connect_v.clone();
                                move |_| connect()
                            }
                        >
                            "Connect calendar"
                        </button>
                    </div>
                </section>
                <section id="cal-booking">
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
                                let link_slots = slots_now
                                    .get(&link_id)
                                    .cloned()
                                    .unwrap_or_default();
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
                                                            today_start,
                                                        )
                                                        .await?;
                                                    set_slots.update(|prev| {
                                                        prev.insert(link_id.clone(), result.slots);
                                                    });
                                                    Ok(())
                                                }));
                                            }
                                        }>
                                            "Show today's slots"
                                        </button>
                                        <button on:click={
                                            let link_id = link_id.clone();
                                            move |_| {
                                                let session = session_pause.clone();
                                                let link_id = link_id.clone();
                                                act_pause(Box::pin(async move {
                                                    api::pause_booking_link(
                                                            &session, &link_id, !paused,
                                                        )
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
                                                                cal_time_label(start),
                                                                cal_time_label(end),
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
                                                            "Book as guest"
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
                                let session = session_create_link.clone();
                                let act = act_create_link.clone();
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
                            "Create booking link"
                        </button>
                    </div>
                </section>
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
    let (record_tab, set_record_tab) = signal("timeline".to_string());
    // The open record's parity-tab data (Phase D): fetched
    // by the open-record effect below.
    let (record_comments, set_record_comments) = signal(Vec::<DiscussionCommentView>::new());
    let (record_calls, set_record_calls) = signal(Vec::<api::CallListEntry>::new());
    let (record_tasks, set_record_tasks) = signal(Vec::<TaskView>::new());
    let (record_files, set_record_files) = signal(Vec::<String>::new());
    let (workspace_files, set_workspace_files) =
        signal(Vec::<intendant_core_domain::FileRecord>::new());
    let (record_refresh, set_record_refresh) = signal(0u32);
    let (comment_draft, set_comment_draft) = signal(String::new());
    let (task_draft, set_task_draft) = signal(String::new());
    let (attach_pick, set_attach_pick) = signal(Option::<String>::None);
    let (full_page, set_full_page) = signal(false);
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
    let (pipeline_tracks, set_pipeline_tracks) =
        signal(Some("opportunities".to_string()));
    let (opp_board_mode, set_opp_board_mode) = signal(false);
    let (board_pipeline, set_board_pipeline) = signal(Option::<String>::None);
    let (people_board_mode, set_people_board_mode) = signal(false);
    let (contact_pipeline, set_contact_pipeline) = signal(Option::<String>::None);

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
                                    stage_ids:
                                        p.stages.iter().map(|s| s.id.clone()).collect(),
                                    tracks: p.tracks.clone(),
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
                "export" => open.run(PaneState::with_arg("settings", "data")),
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

    // The open record's timeline and parity-tab data.
    {
        let session_t = session.clone();
        Effect::new(move |_| {
            let _ = record_refresh.get();
            match open_id.get() {
                None => {
                    set_timeline.set(Vec::new());
                    set_record_comments.set(Vec::new());
                    set_record_calls.set(Vec::new());
                    set_record_tasks.set(Vec::new());
                    set_record_files.set(Vec::new());
                }
                Some(id) => {
                    let session = session_t.clone();
                    spawn_local(async move {
                        match api::crm_timeline(&session, &id).await {
                            Ok(result) => set_timeline.set(result.timeline),
                            Err(_) => set_timeline.set(Vec::new()),
                        }
                        match api::crm_record_comments(&session, &id).await {
                            Ok(result) => set_record_comments.set(result.comments),
                            Err(_) => set_record_comments.set(Vec::new()),
                        }
                        match api::list_calls(&session).await {
                            Ok(result) => set_record_calls.set(result),
                            Err(_) => set_record_calls.set(Vec::new()),
                        }
                        match api::tasks(&session, "all", "none").await {
                            Ok(page) => set_record_tasks.set(
                                page.groups
                                    .into_iter()
                                    .flat_map(|g| g.tasks)
                                    .collect(),
                            ),
                            Err(_) => set_record_tasks.set(Vec::new()),
                        }
                        match api::crm_record_files(&session, &id).await {
                            Ok(result) => set_record_files.set(result.files),
                            Err(_) => set_record_files.set(Vec::new()),
                        }
                        match api::files(&session).await {
                            Ok(result) => set_workspace_files.set(result.files),
                            Err(_) => set_workspace_files.set(Vec::new()),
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
        let open_setup = open.clone();
        Arc::new(move || {
            let session = session.clone();
            let load = load.clone();
            let open_setup = open_setup.clone();
            spawn_local(async move {
                match api::crm_setup(&session).await {
                    Ok(_) => {
                        load();
                        // Land on Companies: the navigation
                        // makes the shell rebuild the sidebar,
                        // which otherwise kept reporting the
                        // CRM as not set up.
                        open_setup.run(PaneState::with_arg("crm", "companies"));
                    }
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
            let tracks = pipeline_tracks
                .get_untracked()
                .unwrap_or_else(|| "opportunities".to_string());
            let session = session.clone();
            spawn_local(async move {
                if tracks == "contacts" {
                    // The ensure pass gives Contacts its stage
                    // field on workspaces set up before it
                    // existed; the board groups people by it.
                    let _ = api::crm_setup(&session).await;
                }
                match api::crm_create_pipeline(&session, &name, stages.clone(), &tracks).await {
                    Ok(result) => {
                        let next: Vec<PipelineRef> = pipelines
                            .get_untracked()
                            .into_iter()
                            .chain([PipelineRef {
                                id: result.pipeline.id.to_hex(),
                                name: name.clone(),
                                stages,
                                stage_ids: result
                                    .pipeline
                                    .stages
                                    .iter()
                                    .map(|s| s.id.clone())
                                    .collect(),
                                tracks: tracks.clone(),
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
    let pipeline_tracks_sig: Signal<Option<String>> = pipeline_tracks.into();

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
                let act_opp_board = act_main.clone();
                let session_opp_board = session_main.clone();
                let act_people_board = act_main.clone();
                let session_people_board = session_main.clone();
                let people_stage_id = field_id_by_name(&objs.contacts, "stage");
                let people_stage_base = people_stage_id.as_ref().and_then(|sid| {
                    people_fields_all.iter().find(|f| &f.id == sid).cloned()
                });
                let people_card_fields: Vec<crate::crm::FieldDef> = people_fields
                    .iter()
                    .filter(|f| Some(&f.id) != people_stage_id.as_ref())
                    .cloned()
                    .collect();
                let opp_stage_base = opp_stage_id
                    .as_ref()
                    .and_then(|sid| opp_fields.iter().find(|f| &f.id == sid).cloned());
                let opp_board_card_fields: Vec<crate::crm::FieldDef> = opp_fields
                    .iter()
                    .filter(|f| {
                        Some(&f.id) != opp_stage_id.as_ref()
                            && Some(&f.id) != opp_pipeline_id.as_ref()
                    })
                    .cloned()
                    .collect();
                let opp_raw_for_board = opp_records_raw.clone();
                let opp_pipeline_id_for_board = opp_pipeline_id.clone();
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
                            {people_stage_base.is_some().then(|| {
                                view! {
                                    <crate::components::SecondaryButton on_click=Callback::new(
                                        move |_| set_people_board_mode.update(|v| *v = !*v),
                                    )>
                                        {move || {
                                            if people_board_mode.get() {
                                                "Show table"
                                            } else {
                                                "Show board"
                                            }
                                        }}
                                    </crate::components::SecondaryButton>
                                }
                            })}
                            <crate::components::PrimaryButton
                                icon="plus"
                                on_click=Callback::new(move |_| {
                                    set_create_error.set(None);
                                    set_create_kind.set(Some("contact"));
                                })
                            >
                                New person
                            </crate::components::PrimaryButton>
                            {move || {
                                if !people_board_mode.get() {
                                    return None;
                                }
                                let contact_pipes: Vec<PipelineRef> = pipelines
                                    .get()
                                    .into_iter()
                                    .filter(|p| p.tracks == "contacts")
                                    .collect();
                                (!contact_pipes.is_empty()).then(|| {
                                    let options: Vec<crate::crm::FieldOption> =
                                        contact_pipes
                                            .iter()
                                            .map(|p| {
                                                crate::crm::FieldOption::new(&p.id, &p.name)
                                            })
                                            .collect();
                                    view! {
                                        <crate::crm::SelectField
                                            value=Signal::derive(move || {
                                                contact_pipeline.get().or_else(|| {
                                                    pipelines
                                                        .get()
                                                        .into_iter()
                                                        .find(|p| p.tracks == "contacts")
                                                        .map(|p| p.id)
                                                })
                                            })
                                            options=options
                                            on_change=Callback::new(move |v: Option<String>| {
                                                set_contact_pipeline.set(v)
                                            })
                                            variant="pill"
                                            placeholder="Contacts pipeline"
                                        />
                                    }
                                })
                            }}
                        </div>
                        {move || {
                            if people_board_mode.get() {
                                if let Some(base) = people_stage_base.clone() {
                                    let chosen = contact_pipeline
                                        .get()
                                        .and_then(|id| {
                                            pipelines
                                                .get()
                                                .into_iter()
                                                .find(|p| p.id == id && p.tracks == "contacts")
                                        })
                                        .or_else(|| {
                                            pipelines
                                                .get()
                                                .into_iter()
                                                .find(|p| p.tracks == "contacts")
                                        });
                                    let mut group_field = base;
                                    if let Some(pipe) = &chosen {
                                        group_field.options = pipe
                                            .stages
                                            .iter()
                                            .enumerate()
                                            .map(|(i, label)| crate::crm::FieldOption {
                                                value: label.clone(),
                                                label: label.clone(),
                                                stage: Some(((i % 5) + 1) as u8),
                                            })
                                            .collect();
                                    }
                                    let stage_id = group_field.id.clone();
                                    let act = act_people_board.clone();
                                    let session = session_people_board.clone();
                                    return view! {
                                        <div class="stage2-frame">
                                            <crate::crm2::KanbanBoard
                                                group_field=group_field
                                                records=people_records_sig
                                                card_fields=people_card_fields.clone()
                                                title_field_id=people_title_id.clone()
                                                on_move=Callback::new(move |(rec, to): (
                                                    crate::crm::RecordData,
                                                    String,
                                                )| {
                                                    let session = session.clone();
                                                    let stage_id = stage_id.clone();
                                                    act(Box::pin(async move {
                                                        api::set_cell(
                                                                &session,
                                                                &rec.id,
                                                                &stage_id,
                                                                &serde_json::json!({
                                                                    "type": "Choice",
                                                                    "value": to,
                                                                }),
                                                            )
                                                            .await?;
                                                        Ok(())
                                                    }));
                                                })
                                                on_open_record=Callback::new(
                                                    move |rec: crate::crm::RecordData| {
                                                        set_open_id.set(Some(rec.id.clone()))
                                                    },
                                                )
                                            />
                                        </div>
                                    }
                                        .into_any();
                                }
                            }
                            view! {
                                <div class="stage2-frame">
                                    <crate::crm2::DataTable
                                        fields=people_fields.clone()
                                        records=people_records_sig
                                        title_field_id=people_title_id.clone()
                                        on_open_record=Callback::new(
                                            move |rec: crate::crm::RecordData| {
                                                set_open_id.set(Some(rec.id.clone()))
                                            },
                                        )
                                    />
                                    <crate::crm::AggregateFooter
                                        fields=people_fields.clone()
                                        records=people_records_sig
                                    />
                                </div>
                            }
                                .into_any()
                        }}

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
                            <crate::components::SecondaryButton on_click=Callback::new(
                                move |_| set_opp_board_mode.update(|v| *v = !*v),
                            )>
                                {move || if opp_board_mode.get() { "Show table" } else { "Show board" }}
                            </crate::components::SecondaryButton>
                        </div>
{move || {
                            let opp_fields_frame = opp_fields_frame.clone();
                            let opp_fields = opp_fields.clone();
                            let opp_title_id = opp_title_id.clone();
                            if opp_board_mode.get() {
                                let deals: Vec<PipelineRef> = pipelines
                                    .get()
                                    .into_iter()
                                    .filter(|p| p.tracks != "contacts")
                                    .collect();
                                let chosen = board_pipeline
                                    .get()
                                    .and_then(|id| deals.iter().find(|p| p.id == id).cloned())
                                    .or_else(|| deals.first().cloned());
                                if let (Some(pipe), Some(base)) =
                                    (chosen, opp_stage_base.clone())
                                {
                                    let mut group_field = base;
                                    group_field.options = pipe
                                        .stage_ids
                                        .iter()
                                        .zip(pipe.stages.iter())
                                        .enumerate()
                                        .map(|(i, (id, label))| crate::crm::FieldOption {
                                            value: id.clone(),
                                            label: label.clone(),
                                            stage: Some(((i % 5) + 1) as u8),
                                        })
                                        .collect();
                                    let pipe_id = pipe.id.clone();
                                    let pipe_id_sig = pipe.id.clone();
                                    let raw = opp_raw_for_board.clone();
                                    let pid_field = opp_pipeline_id_for_board.clone();
                                    let records_sig = Signal::derive(move || {
                                        let raw = raw.clone();
                                        match &pid_field {
                                            Some(pid) => raw
                                                .iter()
                                                .filter(|r| {
                                                    js_string(&r.get(pid)) == pipe_id_sig
                                                })
                                                .cloned()
                                                .collect(),
                                            None => Vec::new(),
                                        }
                                    });
                                    let act = act_opp_board.clone();
                                    let session = session_opp_board.clone();
                                    let selector_options: Vec<crate::crm::FieldOption> =
                                        deals
                                            .iter()
                                            .map(|p| {
                                                crate::crm::FieldOption::new(&p.id, &p.name)
                                            })
                                            .collect();
                                    return view! {
                                        <div class="stage2-frame">
                                            <div class="row">
                                                <crate::crm::SelectField
                                                    value=Signal::derive(move || {
                                                        board_pipeline
                                                            .get()
                                                            .or_else(|| Some(pipe_id.clone()))
                                                    })
                                                    options=selector_options
                                                    on_change=Callback::new(
                                                        move |v: Option<String>| {
                                                            set_board_pipeline.set(v)
                                                        },
                                                    )
                                                    variant="pill"
                                                    placeholder="Pipeline"
                                                />
                                            </div>
                                            <crate::crm2::KanbanBoard
                                                group_field=group_field
                                                records=records_sig
                                                card_fields=opp_board_card_fields.clone()
                                                title_field_id=opp_title_id.clone()
                                                on_move=Callback::new(move |(rec, to): (
                                                    crate::crm::RecordData,
                                                    String,
                                                )| {
                                                    let session = session.clone();
                                                    act(Box::pin(async move {
                                                        api::crm_move_opportunity(
                                                                &session,
                                                                &rec.id,
                                                                &to,
                                                            )
                                                            .await?;
                                                        Ok(())
                                                    }));
                                                })
                                                on_open_record=Callback::new(
                                                    move |rec: crate::crm::RecordData| {
                                                        set_open_id.set(Some(rec.id.clone()))
                                                    },
                                                )
                                            />
                                        </div>
                                    }
                                        .into_any();
                                }
                                return view! {
                                    <div class="stage2-frame">
                                        <crate::components::InlineEmptyText>
                                            Create a pipeline to see its board
                                        </crate::components::InlineEmptyText>
                                    </div>
                                }
                                    .into_any();
                            }
                            view! {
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
                                            on_open_record=Callback::new(
                                                move |rec: crate::crm::RecordData| {
                                                    set_open_id.set(Some(rec.id.clone()))
                                                },
                                            )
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
                            }
                                .into_any()
                        }}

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
                            <crate::crm::SelectField
                                value=pipeline_tracks_sig
                                options=vec![
                                    crate::crm::FieldOption::new("opportunities", "Opportunities"),
                                    crate::crm::FieldOption::new("contacts", "Contacts"),
                                ]
                                on_change=Callback::new(move |v: Option<String>| {
                                    set_pipeline_tracks.set(v)
                                })
                                variant="pill"
                                placeholder="Track"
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
                                                                {if p.tracks == "contacts" {
                                                                    "People · "
                                                                } else {
                                                                    "Deals · "
                                                                }}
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
                // The record page serves all three CRM kinds
                // (Phase D): find the open record in whichever
                // object holds it.
                let company_records = db_records(&objs.companies, &names);
                let contact_records_all = db_records(&objs.contacts, &names);
                let opp_records_all = db_records(&objs.opportunities, &names);
                let (kind, company_fields_all, record, visible_companies) =
                    if let Some(rec) = company_records.iter().find(|r| r.id == open_rec_id) {
                        let fields = db_field_defs(&objs.companies);
                        let visible = crate::crm::apply_view(
                            &company_records,
                            &fields,
                            &company_view.get_untracked(),
                        );
                        ("company", fields, rec.clone(), visible)
                    } else if let Some(rec) =
                        contact_records_all.iter().find(|r| r.id == open_rec_id)
                    {
                        (
                            "contact",
                            db_field_defs(&objs.contacts),
                            rec.clone(),
                            contact_records_all.clone(),
                        )
                    } else if let Some(rec) =
                        opp_records_all.iter().find(|r| r.id == open_rec_id)
                    {
                        (
                            "opportunity",
                            db_field_defs(&objs.opportunities),
                            rec.clone(),
                            opp_records_all.clone(),
                        )
                    } else {
                        return None;
                    };
                let open_index = visible_companies
                    .iter()
                    .position(|r| r.id == record.id)
                    .map(|i| i as i64)
                    .unwrap_or(-1);
                let company_title_id = match kind {
                    "contact" => objs.contacts.database.label_field_id.clone(),
                    "opportunity" => objs.opportunities.database.label_field_id.clone(),
                    _ => objs.companies.database.label_field_id.clone(),
                };
                let title = {
                    let t = js_string(&record.get(&company_title_id));
                    if t.is_empty() { "Record".to_string() } else { t }
                };
                let stage_field = if kind == "opportunity" {
                    None
                } else {
                    let stage_obj = if kind == "contact" {
                        &objs.contacts
                    } else {
                        &objs.companies
                    };
                    field_id_by_name(stage_obj, "stage")
                        .and_then(|id| company_fields_all.iter().find(|f| f.id == id).cloned())
                };
                let last_interaction_id = if kind == "company" {
                    field_id_by_name(&objs.companies, "lastInteraction")
                } else {
                    None
                };
                let opp_pipeline_fid = field_id_by_name(&objs.opportunities, "pipeline");
                let opp_stage_fid = field_id_by_name(&objs.opportunities, "stage");
                let pipelines_now = pipelines.get_untracked();
                let (opp_pipeline_name, opp_stage_label) = if kind == "opportunity" {
                    let pid = opp_pipeline_fid
                        .as_ref()
                        .map(|fid| js_string(&record.get(fid)))
                        .unwrap_or_default();
                    let sid = opp_stage_fid
                        .as_ref()
                        .map(|fid| js_string(&record.get(fid)))
                        .unwrap_or_default();
                    match pipelines_now.iter().find(|p| p.id == pid) {
                        Some(p) => {
                            let label = p
                                .stage_ids
                                .iter()
                                .position(|s| *s == sid)
                                .and_then(|i| p.stages.get(i).cloned())
                                .unwrap_or(sid);
                            (p.name.clone(), label)
                        }
                        None => (String::new(), sid),
                    }
                } else {
                    (String::new(), String::new())
                };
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
                let meta = meta.or_else(|| {
                    latest.as_ref().map(|l| {
                        format!(
                            "Last activity {} · via {}",
                            crate::crm::format_date_value(&serde_json::json!(l.at), true),
                            l.source
                        )
                    })
                });
                let domain_label = if kind == "company" {
                    let domain_id = field_id_by_name(&objs.companies, "domain");
                    domain_id
                        .as_ref()
                        .and_then(|id| {
                            record
                                .get(id)
                                .get("domain")
                                .and_then(|d| d.as_str())
                                .map(|s| s.to_string())
                        })
                        .unwrap_or_else(|| "No domain".to_string())
                } else if kind == "contact" {
                    stage_field
                        .as_ref()
                        .map(|sf| js_string(&record.get(&sf.id)))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Contact".to_string())
                } else if opp_pipeline_name.is_empty() {
                    "Opportunity".to_string()
                } else {
                    format!("{} · {}", opp_pipeline_name, opp_stage_label)
                };
                let people_records = db_records(&objs.contacts, &names);
                let people_title_id = objs.contacts.database.label_field_id.clone();
                // A record's linked records, resolved to names.
                let resolve_links = |links: Vec<crate::crm::LinkedRecord>| -> Vec<crate::crm::LinkedRecord> {
                    links
                        .into_iter()
                        .map(|mut l| {
                            if let Some(n) = names.get(&l.id) {
                                if !n.is_empty() {
                                    l.name = n.clone();
                                }
                            }
                            l
                        })
                        .collect()
                };
                // Two titled relation sections, per kind.
                let (section1_title, section1_records, section2_title, section2_records) =
                    if kind == "contact" {
                        let company_links = field_id_by_name(&objs.contacts, "company")
                            .map(|fid| {
                                resolve_links(crate::crm::as_linked_records(&record.get(&fid)))
                            })
                            .unwrap_or_default();
                        let opp_contact_fid = field_id_by_name(&objs.opportunities, "contact");
                        let my_opps = opp_records_all
                            .iter()
                            .filter(|o| {
                                opp_contact_fid.as_ref().is_some_and(|fid| {
                                    crate::crm::as_linked_records(&o.get(fid))
                                        .iter()
                                        .any(|x| x.id == record.id)
                                })
                            })
                            .map(|o| {
                                let name = js_string(
                                    &o.get(&objs.opportunities.database.label_field_id),
                                );
                                crate::crm::LinkedRecord {
                                    id: o.id.clone(),
                                    name: if name.is_empty() { o.id.clone() } else { name },
                                }
                            })
                            .collect::<Vec<_>>();
                        (
                            "Company".to_string(),
                            company_links,
                            "Opportunities".to_string(),
                            my_opps,
                        )
                    } else if kind == "opportunity" {
                        let company_links = field_id_by_name(&objs.opportunities, "company")
                            .map(|fid| {
                                resolve_links(crate::crm::as_linked_records(&record.get(&fid)))
                            })
                            .unwrap_or_default();
                        let contact_links = field_id_by_name(&objs.opportunities, "contact")
                            .map(|fid| {
                                resolve_links(crate::crm::as_linked_records(&record.get(&fid)))
                            })
                            .unwrap_or_default();
                        (
                            "Company".to_string(),
                            company_links,
                            "Contact".to_string(),
                            contact_links,
                        )
                    } else {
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
                                            name: if name.is_empty() {
                                                p.id.clone()
                                            } else {
                                                name
                                            },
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
                                        let base = if name.is_empty() {
                                            o.id.clone()
                                        } else {
                                            name
                                        };
                                        // The board's language on the
                                        // record page: name — stage.
                                        let pid = opp_pipeline_fid
                                            .as_ref()
                                            .map(|fid| js_string(&o.get(fid)))
                                            .unwrap_or_default();
                                        let sid = opp_stage_fid
                                            .as_ref()
                                            .map(|fid| js_string(&o.get(fid)))
                                            .unwrap_or_default();
                                        let label = pipelines_now
                                            .iter()
                                            .find(|p| p.id == pid)
                                            .and_then(|p| {
                                                p.stage_ids
                                                    .iter()
                                                    .position(|s| *s == sid)
                                                    .and_then(|i| p.stages.get(i).cloned())
                                            })
                                            .unwrap_or(sid);
                                        crate::crm::LinkedRecord {
                                            id: o.id.clone(),
                                            name: if label.is_empty() {
                                                base
                                            } else {
                                                format!("{} \u{2014} {}", base, label)
                                            },
                                        }
                                    })
                                    .collect(),
                                None => Vec::new(),
                            }
                        };
                        (
                            "People".to_string(),
                            linked_people,
                            "Opportunities".to_string(),
                            linked_opps,
                        )
                    };
                let general_fields: Vec<crate::crm::FieldDef> = company_fields_all
                    .iter()
                    .filter(|f| {
                        if f.ty == "Relation" || f.ty == "Select" {
                            return false;
                        }
                        // An opportunity's pipeline and stage
                        // get their own section below.
                        if kind == "opportunity"
                            && (opp_pipeline_fid.as_ref() == Some(&f.id)
                                || opp_stage_fid.as_ref() == Some(&f.id))
                        {
                            return false;
                        }
                        true
                    })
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
                let summary_text = {
                    let mut parts: Vec<String> = Vec::new();
                    let stage_text = stage_field
                        .as_ref()
                        .map(|sf| js_string(&record.get(&sf.id)))
                        .unwrap_or_default();
                    if kind == "company" {
                        let mut lead = title.clone();
                        if !stage_text.is_empty() {
                            lead = format!("{} \u{00b7} {}", lead, stage_text);
                        }
                        parts.push(lead);
                        if !section1_records.is_empty() {
                            parts.push(format!("{} people", section1_records.len()));
                        }
                        if !section2_records.is_empty() {
                            parts.push(format!("{} opportunities", section2_records.len()));
                        }
                        if domain_label != "No domain" {
                            parts.push(domain_label.clone());
                        }
                    } else if kind == "contact" {
                        let mut lead = title.clone();
                        if !stage_text.is_empty() {
                            lead = format!("{} \u{00b7} {}", lead, stage_text);
                        }
                        parts.push(lead);
                        if let Some(company) = section1_records.first() {
                            parts.push(format!("at {}", company.name));
                        }
                        if let Some(eid) = field_id_by_name(&objs.contacts, "emails") {
                            let emails = record
                                .get(&eid)
                                .as_array()
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|e| e.as_str())
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                })
                                .unwrap_or_default();
                            if !emails.is_empty() {
                                parts.push(emails);
                            }
                        }
                        if !section2_records.is_empty() {
                            parts.push(format!("{} opportunities", section2_records.len()));
                        }
                    } else {
                        let mut lead = title.clone();
                        if !opp_pipeline_name.is_empty() {
                            lead = format!(
                                "{} \u{00b7} {} \u{00b7} {}",
                                lead, opp_pipeline_name, opp_stage_label
                            );
                        }
                        parts.push(lead);
                        if let Some(company) = section1_records.first() {
                            parts.push(format!("for {}", company.name));
                        }
                        if let Some(vid) = field_id_by_name(&objs.opportunities, "value") {
                            let v = record.get(&vid);
                            if v.is_object() {
                                parts.push(crate::crm::format_currency(&v));
                            }
                        }
                    }
                    if let Some(l) = &latest {
                        parts.push(format!(
                            "last activity {} via {}",
                            crate::crm::format_date_value(&serde_json::json!(l.at), true),
                            l.source
                        ));
                    }
                    parts.join(" \u{00b7} ")
                };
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
                let tab_people = section1_records.clone();
                let tab_opps = section2_records.clone();
                let tab_people_title = section1_title.clone();
                let tab_opps_title = section2_title.clone();
                // Wrong Guess (a record action, not a
                // routine): the recipient is the contact's
                // own first email, or for a company its
                // first person's.
                let (wg_email, wg_name): (Option<String>, Option<String>) = {
                    let email_of = |rec: &crate::crm::RecordData| -> Option<String> {
                        let fid = field_id_by_name(&objs.contacts, "emails")?;
                        let v = rec.get(&fid);
                        v.as_array()?.first()?.as_str().map(str::to_string)
                    };
                    if kind == "contact" {
                        (email_of(&record), Some(title.clone()))
                    } else if kind == "company" {
                        match section1_records.first() {
                            Some(person) => {
                                match objs.contacts.rows.iter().find(|r| r.id == person.id) {
                                    Some(row) => {
                                        let rd = crate::crm::RecordData {
                                            id: row.id.clone(),
                                            values: row.values.clone(),
                                        };
                                        (email_of(&rd), Some(person.name.clone()))
                                    }
                                    None => (None, None),
                                }
                            }
                            None => (None, None),
                        }
                    } else {
                        (None, None)
                    }
                };
                let wg_title = title.clone();
                let call_names: Vec<String> = {
                    let mut v = vec![title.clone()];
                    v.extend(section1_records.iter().map(|r| r.name.clone()));
                    v.extend(section2_records.iter().map(|r| r.name.clone()));
                    v
                };
                let left = view! {
                    <>
                        <crate::crm2::FieldGroupSection title="Summary".to_string()>
                            <p class="muted">{summary_text.clone()}</p>
                        </crate::crm2::FieldGroupSection>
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
                            let kind_is_company = kind == "company";
                            let sf_id = sf.id.clone();
                            let stage_commit = Callback::new(
                                move |v: serde_json::Value| {
                                    let session = session.clone();
                                    let rec_id = rec_id.clone();
                                    let sf_id = sf_id.clone();
                                    act(Box::pin(async move {
                                        let stage = match &v {
                                            serde_json::Value::String(s) => {
                                                Some(s.clone())
                                            }
                                            _ => None,
                                        };
                                        if kind_is_company {
                                            api::crm_set_stage(
                                                &session,
                                                &rec_id,
                                                stage.as_deref(),
                                            )
                                            .await?;
                                        } else if let Some(stage) = stage {
                                            api::set_cell(
                                                &session,
                                                &rec_id,
                                                &sf_id,
                                                &serde_json::json!({"type": "Choice", "value": stage}),
                                            )
                                            .await?;
                                        }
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
                        {if kind == "opportunity" {
                            let pipe_f = company_fields_all
                                .iter()
                                .find(|f| opp_pipeline_fid.as_ref() == Some(&f.id))
                                .cloned();
                            let stage_f = company_fields_all
                                .iter()
                                .find(|f| opp_stage_fid.as_ref() == Some(&f.id))
                                .cloned();
                            view! {
                                <crate::crm2::FieldGroupSection title="Pipeline".to_string()>
                                    {pipe_f.clone().map(|f| {
                                        view! {
                                            <crate::crm2::FieldRow
                                                field=f
                                                value=serde_json::json!({"type": "Text", "value": opp_pipeline_name.clone()})
                                            />
                                        }
                                    })}
                                    {stage_f.clone().map(|f| {
                                        view! {
                                            <crate::crm2::FieldRow
                                                field=f
                                                value=serde_json::json!({"type": "Text", "value": opp_stage_label.clone()})
                                            />
                                        }
                                    })}
                                </crate::crm2::FieldGroupSection>
                            }
                                .into_any()
                        } else {
                            view! { <></> }.into_any()
                        }}
                        <crate::crm2::RelationSection
                            title=section1_title.clone()
                            records=section1_records
                        />
                        <crate::crm2::RelationSection
                            title=section2_title.clone()
                            records=section2_records
                        />
                    </>
                };
                let active_tab_now = record_tab.get();
                let tab_content: crate::crm2::ViewFn = {
                    let entries = entries.clone();
                    let tab_people = tab_people.clone();
                    let tab_opps = tab_opps.clone();
                    let tab_people_title = tab_people_title.clone();
                    let tab_opps_title = tab_opps_title.clone();
                    let active_tab_now = active_tab_now.clone();
                    let comments_now = record_comments.get();
                    let email_entries: Vec<_> = entries
                        .iter()
                        .filter(|e| e.target_kind == "MailThread")
                        .cloned()
                        .collect();
                    let calls_now: Vec<api::CallListEntry> = record_calls
                        .get()
                        .into_iter()
                        .filter(|c| {
                            c.participants
                                .iter()
                                .any(|p| call_names.iter().any(|n| n == p))
                        })
                        .collect();
                    let tasks_now: Vec<TaskView> = record_tasks
                        .get()
                        .into_iter()
                        .filter(|t| t.origin_item_id.as_deref() == Some(record.id.as_str()))
                        .collect();
                    let files_now = record_files.get();
                    let ws_files = workspace_files.get();
                    let record_id_now = record.id.clone();
                    let act_tab = act_panel.clone();
                    let session_tab = session_panel.clone();
                    std::sync::Arc::new(move || {
                        let session_tab = session_tab.clone();
                        let record_id_now = record_id_now.clone();
                        let act_tab = act_tab.clone();
                        if active_tab_now == "related" {
                            return view! {
                                <>
                                    <crate::crm2::RelationSection
                                        title=tab_people_title.clone()
                                        records=tab_people.clone()
                                    />
                                    <crate::crm2::RelationSection
                                        title=tab_opps_title.clone()
                                        records=tab_opps.clone()
                                    />
                                </>
                            }
                                .into_any();
                        }
                        if active_tab_now == "discussion" {
                            let list = if comments_now.is_empty() {
                                view! {
                                    <crate::components::InlineEmptyText>
                                        No comments yet
                                    </crate::components::InlineEmptyText>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <div>
                                        {comments_now
                                            .iter()
                                            .map(|c| {
                                                view! {
                                                    <p class="muted">
                                                        {format!(
                                                            "{} \u{00b7} {}",
                                                            c.text,
                                                            crate::crm::format_date_value(
                                                                &serde_json::json!(c.created_at),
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
                            };
                            let wg_block = if kind == "company" || kind == "contact" {
                                let guesses: Vec<&DiscussionCommentView> = comments_now
                                    .iter()
                                    .filter(|c| c.text.starts_with("Wrong guess sent"))
                                    .collect();
                                let count = guesses.len();
                                let latest = guesses
                                    .iter()
                                    .map(|c| c.created_at)
                                    .max()
                                    .unwrap_or(0);
                                let now_ms = js_sys::Date::now() as i64;
                                let capped =
                                    count > 0 && now_ms - latest < 7 * 24 * 3600 * 1000;
                                let causes = [
                                    "the pricing page was confusing",
                                    "onboarding took too long",
                                    "you were waiting on a feature we have not shipped yet",
                                    "the timing was wrong for the team",
                                ];
                                let cause = causes[count % causes.len()].to_string();
                                let session_wg = session_tab.clone();
                                let rid_wg = record_id_now.clone();
                                let act_wg = act_tab.clone();
                                let session_fix = session_tab.clone();
                                let rid_fix = record_id_now.clone();
                                let act_fix = act_tab.clone();
                                let email_wg = wg_email.clone();
                                let name_wg = wg_name.clone();
                                let title_fix = wg_title.clone();
                                view! {
                                    <div>
                                        <p class="muted">
                                            {format!(
                                                "Wrong Guess \u{00b7} {count} sent \u{00b7} a deliberately wrong guess about why they went quiet, drafted in Mail for your approval; corrections land here as comments."
                                            )}
                                        </p>
                                        {if capped {
                                            view! {
                                                <p class="muted">
                                                    "One per week \u{2014} the last guess is still fresh."
                                                </p>
                                            }
                                                .into_any()
                                        } else if email_wg.is_none() {
                                            view! {
                                                <p class="muted">
                                                    "No email on this record to guess at."
                                                </p>
                                            }
                                                .into_any()
                                        } else {
                                            view! {
                                                <crate::components::SecondaryButton
                                                    on_click=Callback::new(move |_| {
                                                        let session = session_wg.clone();
                                                        let rid = rid_wg.clone();
                                                        let act = act_wg.clone();
                                                        let email = email_wg.clone().unwrap_or_default();
                                                        let first = name_wg
                                                            .clone()
                                                            .unwrap_or_default()
                                                            .split_whitespace()
                                                            .next()
                                                            .unwrap_or("there")
                                                            .to_string();
                                                        let cause = cause.clone();
                                                        act(Box::pin(async move {
                                                            let conns = api::provider_connections(
                                                                    &session,
                                                                )
                                                                .await?;
                                                            let first_conn = conns
                                                                .connections
                                                                .first()
                                                                .ok_or_else(|| api::ApiError {
                                                                    status: 0,
                                                                    class: "local".to_string(),
                                                                    message: "Connect mail before sending a wrong guess."
                                                                        .to_string(),
                                                                })?;
                                                            let body = serde_json::json!({
                                                                "connection_id": first_conn.id.to_hex(),
                                                                "to": [email],
                                                                "subject": format!("Quick question, {first}"),
                                                                "body": format!("Hi {first} \u{2014} quick guess from my side: most teams go quiet on us because {cause}. If that is off, it probably is \u{2014} what actually got in the way?"),
                                                            });
                                                            api::create_draft(&session, body).await?;
                                                            api::crm_add_record_comment(
                                                                    &session,
                                                                    &rid,
                                                                    &format!("Wrong guess sent \u{2014} guessed: {cause}. The draft is waiting in Mail for approval."),
                                                                )
                                                                .await?;
                                                            set_record_refresh.update(|n| *n += 1);
                                                            Ok(())
                                                        }));
                                                    })
                                                >
                                                    "Draft a wrong guess"
                                                </crate::components::SecondaryButton>
                                            }
                                                .into_any()
                                        }}
                                        {if count >= 3 {
                                            view! {
                                                <crate::components::SecondaryButton
                                                    on_click=Callback::new(move |_| {
                                                        let session = session_fix.clone();
                                                        let rid = rid_fix.clone();
                                                        let act = act_fix.clone();
                                                        let task_title = format!("Fix what the corrections point at \u{2014} {title_fix}");
                                                        act(Box::pin(async move {
                                                            api::create_task_for_record(
                                                                    &session,
                                                                    &rid,
                                                                    &task_title,
                                                                )
                                                                .await?;
                                                            set_record_refresh.update(|n| *n += 1);
                                                            Ok(())
                                                        }));
                                                    })
                                                >
                                                    "Propose fix task"
                                                </crate::components::SecondaryButton>
                                            }
                                                .into_any()
                                        } else {
                                            view! { <span></span> }.into_any()
                                        }}
                                    </div>
                                }
                                    .into_any()
                            } else {
                                view! { <span></span> }.into_any()
                            };
                            return view! {
                                <div>
                                    {wg_block}
                                    {list}
                                    <div class="row">
                                        <input
                                            placeholder="Add a comment"
                                            prop:value=move || comment_draft.get()
                                            on:input=move |ev| {
                                                set_comment_draft
                                                    .set(event_target_value(&ev))
                                            }
                                        />
                                        <crate::components::PrimaryButton
                                            on_click=                                            
Callback::new(move |_| {
                                                let text = comment_draft.get_untracked();
                                                if text.trim().is_empty() {
                                                    return;
                                                }
                                                set_comment_draft.set(String::new());
                                                let session = session_tab.clone();
                                                let rid = record_id_now.clone();
                                                act_tab(Box::pin(async move {
                                                    api::crm_add_record_comment(
                                                        &session, &rid, &text,
                                                    )
                                                    .await?;
                                                    set_record_refresh
                                                        .update(|n| *n += 1);
                                                    Ok(())
                                                }));
                                            })>
                                                "Post"
                                            </crate::components::PrimaryButton>
                                    </div>
                                </div>
                            }
                                .into_any();
                        }
                        if active_tab_now == "emails" {
                            return if email_entries.is_empty() {
                                view! {
                                    <crate::components::InlineEmptyText>
                                        "No email threads linked yet \u{2014} threads link automatically when mail matches this record"
                                    </crate::components::InlineEmptyText>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <div>
                                        {email_entries
                                            .iter()
                                            .map(|entry| {
                                                view! {
                                                    <p class="muted">
                                                        {format!(
                                                            "{} \u{00b7} {} \u{00b7} {}",
                                                            entry.target_title,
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
                            };
                        }
                        if active_tab_now == "calls" {
                            return if calls_now.is_empty() {
                                view! {
                                    <crate::components::InlineEmptyText>
                                        No calls with this record yet
                                    </crate::components::InlineEmptyText>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <div>
                                        {calls_now
                                            .iter()
                                            .map(|c| {
                                                view! {
                                                    <p class="muted">
                                                        {format!(
                                                            "{} \u{00b7} {} \u{00b7} {}",
                                                            c.title,
                                                            c.participants.join(", "),
                                                            crate::crm::format_date_value(
                                                                &serde_json::json!(
                                                                    c.started_at.unwrap_or(0)
                                                                ),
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
                            };
                        }
                        if active_tab_now == "tasks" {
                            let list = if tasks_now.is_empty() {
                                view! {
                                    <crate::components::InlineEmptyText>
                                        No tasks filed from this record yet
                                    </crate::components::InlineEmptyText>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <div>
                                        {tasks_now
                                            .iter()
                                            .map(|t| {
                                                view! {
                                                    <p class="muted">
                                                        {format!("{} \u{00b7} {}", t.title, t.status)}
                                                    </p>
                                                }
                                            })
                                            .collect::<Vec<_>>()}
                                    </div>
                                }
                                    .into_any()
                            };
                            return view! {
                                <div>
                                    {list}
                                    <div class="row">
                                        <input
                                            placeholder="New task title"
                                            prop:value=move || task_draft.get()
                                            on:input=move |ev| {
                                                set_task_draft
                                                    .set(event_target_value(&ev))
                                            }
                                        />
                                        <crate::components::PrimaryButton
                                            on_click=                                            
Callback::new(move |_| {
                                                let title = task_draft.get_untracked();
                                                if title.trim().is_empty() {
                                                    return;
                                                }
                                                set_task_draft.set(String::new());
                                                let session = session_tab.clone();
                                                let rid = record_id_now.clone();
                                                act_tab(Box::pin(async move {
                                                    api::create_task_for_record(
                                                        &session, &title, &rid,
                                                    )
                                                    .await?;
                                                    set_record_refresh
                                                        .update(|n| *n += 1);
                                                    Ok(())
                                                }));
                                            })>
                                                "Add task"
                                            </crate::components::PrimaryButton>
                                    </div>
                                </div>
                            }
                                .into_any();
                        }
                        if active_tab_now == "files" {
                            let linked: Vec<(String, String)> = files_now
                                .iter()
                                .map(|fid| {
                                    let name = ws_files
                                        .iter()
                                        .find(|f| f.item_id.to_hex() == *fid)
                                        .map(|f| f.name.clone())
                                        .unwrap_or_else(|| fid.clone());
                                    (fid.clone(), name)
                                })
                                .collect();
                            let unlinked: Vec<crate::crm::FieldOption> = ws_files
                                .iter()
                                .filter(|f| !files_now.contains(&f.item_id.to_hex()))
                                .map(|f| crate::crm::FieldOption {
                                    value: f.item_id.to_hex(),
                                    label: f.name.clone(),
                                    stage: None,
                                })
                                .collect();
                            let list = if linked.is_empty() {
                                view! {
                                    <crate::components::InlineEmptyText>
                                        No files linked yet
                                    </crate::components::InlineEmptyText>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <div>
                                        {linked
                                            .iter()
                                            .map(|(_, name)| {
                                                view! { <p class="muted">{name.clone()}</p> }
                                            })
                                            .collect::<Vec<_>>()}
                                    </div>
                                }
                                    .into_any()
                            };
                            return view! {
                                <div>
                                    {list}
                                    <div class="row">
                                        <crate::crm::SelectField
                                            value=Signal::derive(move || attach_pick.get())
                                            options=unlinked
                                            on_change=Callback::new(move |v: Option<String>| {
                                                set_attach_pick.set(v)
                                            })
                                            variant="pill"
                                            placeholder="Choose a file"
                                        />
                                        <crate::components::PrimaryButton
                                            on_click=                                            
Callback::new(move |_| {
                                                let Some(fid) = attach_pick.get_untracked()
                                                else {
                                                    return;
                                                };
                                                set_attach_pick.set(None);
                                                let session = session_tab.clone();
                                                let rid = record_id_now.clone();
                                                act_tab(Box::pin(async move {
                                                    api::crm_link_record_file(
                                                        &session, &rid, &fid,
                                                    )
                                                    .await?;
                                                    set_record_refresh
                                                        .update(|n| *n += 1);
                                                    Ok(())
                                                }));
                                            })>
                                                "Attach"
                                            </crate::components::PrimaryButton>
                                    </div>
                                </div>
                            }
                                .into_any();
                        }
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
                                                        "{} \u{00b7} {} \u{00b7} {}",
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
                                    id: "discussion".to_string(),
                                    label: "Discussion".to_string(),
                                },
                                crate::shell::RecordTab {
                                    id: "emails".to_string(),
                                    label: "Emails".to_string(),
                                },
                                crate::shell::RecordTab {
                                    id: "calls".to_string(),
                                    label: "Calls".to_string(),
                                },
                                crate::shell::RecordTab {
                                    id: "tasks".to_string(),
                                    label: "Tasks".to_string(),
                                },
                                crate::shell::RecordTab {
                                    id: "files".to_string(),
                                    label: "Files".to_string(),
                                },
                                crate::shell::RecordTab {
                                    id: "related".to_string(),
                                    label: "Related".to_string(),
                                },
                            ]
                            active_tab=Signal::derive(move || record_tab.get())
                            on_tab_select=Callback::new(move |tab: String| {
                                set_record_tab.set(tab)
                            })
                            tab_content=tab_content
                            actions=actions.into_any()
                        />
                };
                let toggle = view! {
                    <div class="row">
                        {move || {
                            if full_page.get() {
                                view! {
                                    <button
                                        type="button"
                                        on:click=move |_| set_full_page.set(false)
                                    >
                                        "‹ Back to panel"
                                    </button>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <button
                                        type="button"
                                        on:click=move |_| set_full_page.set(true)
                                    >
                                        "Open full page"
                                    </button>
                                }
                                    .into_any()
                            }
                        }}
                    </div>
                };
                let composed = view! {
                    <>
                        {toggle}
                        {layout}
                    </>
                };
                if full_page.get() {
                    Some(
                        view! {
                            <div class="record-fullpage">{composed}</div>
                        }
                            .into_any(),
                    )
                } else {
                    Some(
                        view! {
                            <crate::crm2::RecordSidePanel
                                open=Signal::derive(move || true)
                                title=title
                                on_close=Callback::new(move |_| set_open_id.set(None))
                                children=once_children(composed.into_any())
                            />
                        }
                            .into_any(),
                    )
                }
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

/// A minimal CSV reader: quoted fields, escaped quotes,
/// CRLF. Returns the rows that carry any content.
fn parse_csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == ',' {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else if c != '\r' {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.into_iter()
        .filter(|r| !(r.len() == 1 && r[0].trim().is_empty()))
        .collect()
}

/// Parse CSV text into (headers, import objects). A
/// header named "id" supplies each row's source id;
/// otherwise rows are numbered.
fn parse_csv_source(
    text: &str,
) -> (Vec<String>, Vec<serde_json::Value>) {
    let rows = parse_csv_rows(text);
    if rows.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let headers: Vec<String> = rows[0]
        .iter()
        .map(|h| h.trim().to_string())
        .collect();
    let id_col = headers
        .iter()
        .position(|h| h.eq_ignore_ascii_case("id"));
    let mut objects = Vec::new();
    for (i, row) in rows.iter().skip(1).enumerate() {
        let source_id = id_col
            .and_then(|c| row.get(c))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| format!("row-{}", i + 1));
        let mut fields = serde_json::Map::new();
        for (c, header) in headers.iter().enumerate() {
            if Some(c) == id_col || header.is_empty() {
                continue;
            }
            let value = row.get(c).cloned().unwrap_or_default();
            fields.insert(header.clone(), serde_json::json!(value));
        }
        objects.push(serde_json::json!({
            "source_id": source_id,
            "fields": fields,
        }));
    }
    let visible_headers: Vec<String> = headers
        .iter()
        .filter(|h| !h.is_empty())
        .filter(|h| !h.eq_ignore_ascii_case("id"))
        .cloned()
        .collect();
    (visible_headers, objects)
}

#[component]
pub fn ImportsPane() -> impl IntoView {
    let session = session();
    let (source_text, set_source_text) = signal(String::new());
    let (objects_list, set_objects_list) =
        signal(Vec::<(String, String)>::new());
    let (target_sel, set_target_sel) = signal(String::new());
    // (value, label, match-name) per target field.
    let (target_fields, set_target_fields) =
        signal(Vec::<(String, String, String)>::new());
    // (source field, chosen target value; "" = ignore)
    let (mapping, set_mapping) =
        signal(Vec::<(String, String)>::new());
    let (policy, set_policy) = signal("skip".to_string());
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

    // Load the workspace objects for the target picker.
    {
        let session_load = session.clone();
        let act_load = act.clone();
        act_load(Box::pin(async move {
            let result = api::databases(&session_load).await?;
            set_objects_list.set(
                result
                    .databases
                    .iter()
                    .map(|d| (d.id.clone(), d.name.clone()))
                    .collect(),
            );
            Ok(())
        }));
    }

    let rebuild_mapping = move |headers: &[String],
                                fields: &[(String, String, String)]|
          -> Vec<(String, String)> {
        headers
            .iter()
            .map(|h| {
                let lower = h.to_lowercase();
                let found = fields.iter().find(|(_, _, name)| {
                    name.to_lowercase() == lower
                        || (lower == "email" && name == "emails")
                        || (lower == "title" && name == "name")
                });
                (
                    h.clone(),
                    found.map(|(v, _, _)| v.clone()).unwrap_or_default(),
                )
            })
            .collect()
    };

    let on_source = {
        let rebuild = rebuild_mapping.clone();
        move |text: String| {
            set_source_text.set(text.clone());
            let (headers, _) = parse_csv_source(&text);
            let fields = target_fields.get_untracked();
            set_mapping.set(rebuild(&headers, &fields));
            set_plan_id.set(String::new());
            set_preview.set(Vec::new());
        }
    };

    let on_target = {
        let rebuild = rebuild_mapping.clone();
        let session_t = session.clone();
        let act_t = act.clone();
        move |value: String| {
            set_target_sel.set(value.clone());
            set_plan_id.set(String::new());
            set_preview.set(Vec::new());
            let (headers, _) =
                parse_csv_source(&source_text.get_untracked());
            if value == "tasks" {
                let fields: Vec<(String, String, String)> = [
                    ("title", "Title"),
                    ("description", "Description"),
                    ("status", "Status"),
                    ("assignee_email", "Assignee email"),
                    ("due_date", "Due date"),
                ]
                .iter()
                .map(|(v, l)| (v.to_string(), l.to_string(), v.to_string()))
                .collect();
                set_mapping.set(rebuild(&headers, &fields));
                set_target_fields.set(fields);
            } else if value == "documents" {
                let fields: Vec<(String, String, String)> = [
                    ("title", "Title"),
                    ("body", "Body"),
                ]
                .iter()
                .map(|(v, l)| (v.to_string(), l.to_string(), v.to_string()))
                .collect();
                set_mapping.set(rebuild(&headers, &fields));
                set_target_fields.set(fields);
            } else if !value.is_empty() {
                let session = session_t.clone();
                let act = act_t.clone();
                let rebuild = rebuild.clone();
                act(Box::pin(async move {
                    let view = api::get_database(&session, &value).await?;
                    let fields: Vec<(String, String, String)> = view
                        .fields
                        .iter()
                        .filter(|f| !f.system && f.state != "Deleted")
                        .map(|f| (f.id.clone(), f.label.clone(), f.name.clone()))
                        .collect();
                    set_mapping.set(rebuild(&headers, &fields));
                    set_target_fields.set(fields);
                    Ok(())
                }));
            } else {
                set_target_fields.set(Vec::new());
                set_mapping.set(rebuild(&headers, &[]));
            }
        }
    };

    let act_stage = act.clone();
    let act_exec = act.clone();
    let act_undo = act.clone();
    let act_report = act.clone();
    let session_stage = session.clone();
    let session_exec = session.clone();
    let session_undo = session.clone();
    let session_report = session.clone();
    let on_source_input = on_source.clone();
    let on_source_file = on_source.clone();
    let on_target_change = on_target.clone();

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <h3>Imports</h3>
            <p class="muted">
                {"Nothing imports without a Plan and a preview: stage the Plan, read the preview, then execute. The Batch outcome must match the preview."}
            </p>
            <h4>{"1. Source \u{2014} CSV"}</h4>
            <label class="dropzone" for="import-source-file">
                <span class="dropzone-title">"Choose a CSV file"</span>
                <span class="dropzone-hint">
                    "It stages a plan first — nothing imports until you preview and execute."
                </span>
            </label>
            <div class="composer">
                <input
                    id="import-source-file"
                    class="file-hidden"
                    type="file"
                    accept=".csv,text/csv,text/plain"
                    on:change=move |ev| {
                        use wasm_bindgen::JsCast;
                        let Some(input) = ev
                            .target()
                            .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
                        else {
                            return;
                        };
                        let Some(file) = input.files().and_then(|f| f.get(0)) else {
                            return;
                        };
                        let on_source = on_source_file.clone();
                        spawn_local(async move {
                            if let Ok(value) = wasm_bindgen_futures::JsFuture::from(
                                file.text(),
                            )
                            .await
                            {
                                if let Some(text) = value.as_string() {
                                    on_source(text);
                                }
                            }
                        });
                    }
                />
            </div>
            <textarea
                rows="6"
                prop:value=move || source_text.get()
                on:input=move |ev| on_source_input(event_target_value(&ev))
                placeholder="…or paste CSV here — first row is the header; an id column names each row"
            ></textarea>
            {move || {
                let (headers, objects) = parse_csv_source(&source_text.get());
                (!objects.is_empty()).then(|| {
                    view! {
                        <p class="muted">
                            {format!(
                                "{} rows · fields: {}",
                                objects.len(),
                                headers.join(", "),
                            )}
                        </p>
                    }
                })
            }}
            <h4>2. Target</h4>
            <div class="composer">
                <select
                    prop:value=move || target_sel.get()
                    on:change=move |ev| on_target_change(event_target_value(&ev))
                >
                    <option value="">{"Choose a target\u{2026}"}</option>
                    {move || {
                        objects_list
                            .get()
                            .iter()
                            .map(|(id, name)| {
                                view! { <option value=id.clone()>{name.clone()}</option> }
                            })
                            .collect::<Vec<_>>()
                    }}
                    <option value="tasks">Tasks</option>
                    <option value="documents">Documents</option>
                </select>
                <label class="muted">Duplicates</label>
                <select
                    prop:value=move || policy.get()
                    on:change=move |ev| set_policy.set(event_target_value(&ev))
                >
                    <option value="skip">Skip duplicates</option>
                    <option value="update">Update existing</option>
                </select>
            </div>
            <h4>3. Map fields</h4>
            {move || {
                let rows = mapping.get();
                if rows.is_empty() {
                    view! {
                        <p class="muted">
                            "Paste a source and choose a target — each source field is mapped or ignored here."
                        </p>
                    }
                        .into_any()
                } else {
                    view! {
                        <div>
                            {rows
                                .iter()
                                .map(|(source, chosen)| {
                                    let source_name = source.clone();
                                    let chosen_now = chosen.clone();
                                    let fields = target_fields.get();
                                    view! {
                                        <div class="row">
                                            <span>{source.clone()}</span>
                                            <span class="muted">" → "</span>
                                            <select
                                                prop:value=chosen_now
                                                on:change=move |ev| {
                                                    let value = event_target_value(&ev);
                                                    let source_name = source_name.clone();
                                                    set_mapping.update(|rows| {
                                                        if let Some(row) = rows
                                                            .iter_mut()
                                                            .find(|(s, _)| *s == source_name)
                                                        {
                                                            row.1 = value;
                                                        }
                                                    });
                                                }
                                            >
                                                <option value="">Ignore this field</option>
                                                {fields
                                                    .iter()
                                                    .map(|(v, label, _)| {
                                                        view! {
                                                            <option value=v.clone()>{label.clone()}</option>
                                                        }
                                                    })
                                                    .collect::<Vec<_>>()}
                                            </select>
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                        .into_any()
                }
            }}
            <div class="composer">
                <button class="primary" on:click=move |_| {
                    let session = session_stage.clone();
                    let target = target_sel.get_untracked();
                    let text = source_text.get_untracked();
                    let rows = mapping.get_untracked();
                    let policy_now = policy.get_untracked();
                    act_stage(Box::pin(async move {
                        if target.is_empty() {
                            return Err(api::ApiError {
                                status: 0,
                                class: "local".to_string(),
                                message: "choose a target first".to_string(),
                            });
                        }
                        let (_, objects) = parse_csv_source(&text);
                        if objects.is_empty() {
                            return Err(api::ApiError {
                                status: 0,
                                class: "local".to_string(),
                                message: "the source has no rows".to_string(),
                            });
                        }
                        let mapping_json: Vec<serde_json::Value> = rows
                            .iter()
                            .filter(|(_, target)| !target.is_empty())
                            .map(|(source, target)| {
                                serde_json::json!({
                                    "source_field": source,
                                    "target": target,
                                })
                            })
                            .collect();
                        let ignored: Vec<String> = rows
                            .iter()
                            .filter(|(_, target)| target.is_empty())
                            .map(|(source, _)| source.clone())
                            .collect();
                        let target_json = if target == "tasks" {
                            serde_json::json!({ "kind": "tasks" })
                        } else if target == "documents" {
                            serde_json::json!({ "kind": "documents" })
                        } else {
                            serde_json::json!({ "kind": "object", "id": target })
                        };
                        let result = api::stage_import(
                                &session,
                                serde_json::json!({
                                    "source_kind": "csv",
                                    "target": target_json,
                                    "mapping": mapping_json,
                                    "ignored_fields": ignored,
                                    "objects": objects,
                                    "duplicate_policy": policy_now,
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
                    let count = |class: &str| {
                        entries
                            .iter()
                            .filter(|e| wire_str(&e.class) == class)
                            .count()
                    };
                    view! {
                        <>
                            <h4>
                                {format!(
                                    "Preview — {} create · {} update · {} skip · {} fail",
                                    count("create"),
                                    count("update"),
                                    count("skip"),
                                    count("fail"),
                                )}
                            </h4>
                            {entries
                                .iter()
                                .take(50)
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
                            {(entries.len() > 50).then(|| {
                                view! {
                                    <p class="muted">
                                        {format!("…and {} more", entries.len() - 50)}
                                    </p>
                                }
                            })}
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

/* ------------------------------------------------ dashboards */

/// A dashboard widget definition. Widgets live in the
/// browser's local storage (there is no dashboard store
/// in the domain yet); the numbers are computed live
/// from the object's rows on every render.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct DashboardWidget {
    id: String,
    title: String,
    object_id: String,
    object_name: String,
    chart: String,
    field_id: Option<String>,
    field_label: Option<String>,
}

fn load_dashboard_widgets() -> Vec<DashboardWidget> {
    let Some(storage) = web_sys::window()
        .and_then(|w| w.local_storage().ok())
        .flatten()
    else {
        return Vec::new();
    };
    let Some(raw) = storage
        .get_item("intendant.dashboards")
        .ok()
        .flatten()
    else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_dashboard_widgets(widgets: &[DashboardWidget]) {
    let Some(storage) = web_sys::window()
        .and_then(|w| w.local_storage().ok())
        .flatten()
    else {
        return;
    };
    if let Ok(raw) = serde_json::to_string(widgets) {
        let _ = storage.set_item("intendant.dashboards", &raw);
    }
}

#[component]
pub fn DashboardsPane() -> impl IntoView {
    let session = session();
    let (widgets, set_widgets) = signal(load_dashboard_widgets());
    let (data, set_data) = signal(
        std::collections::HashMap::<String, DatabaseDetailView>::new(),
    );
    let (objects_list, set_objects_list) =
        signal(Vec::<(String, String)>::new());
    let (f_title, set_f_title) = signal(String::new());
    let (f_object, set_f_object) = signal(String::new());
    let (f_chart, set_f_chart) = signal("count".to_string());
    let (f_field, set_f_field) = signal(String::new());
    let (form_fields, set_form_fields) =
        signal(Vec::<FieldView>::new());
    let (error, set_error) = signal(Option::<String>::None);

    let act: Arc<dyn Fn(ActFuture) + Send + Sync> = Arc::new(move |fut: ActFuture| {
        spawn_local(async move {
            if let Err(e) = fut.await {
                set_error.set(Some(e.message));
            }
        });
    });

    // Load the object list and every object a stored
    // widget reads.
    {
        let session_load = session.clone();
        let act_load = act.clone();
        let initial_widgets = widgets.get_untracked();
        act_load(Box::pin(async move {
            let result = api::databases(&session_load).await?;
            set_objects_list.set(
                result
                    .databases
                    .iter()
                    .map(|d| (d.id.clone(), d.name.clone()))
                    .collect(),
            );
            let mut ids: Vec<String> = initial_widgets
                .iter()
                .map(|w| w.object_id.clone())
                .collect();
            ids.sort();
            ids.dedup();
            for id in ids {
                if let Ok(view) = api::get_database(&session_load, &id).await {
                    set_data.update(|map| {
                        map.insert(id.clone(), view);
                    });
                }
            }
            Ok(())
        }));
    }

    let act_form = act.clone();
    let session_form = session.clone();
    let act_add = act.clone();
    let session_add = session.clone();

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <h3>Dashboards</h3>
            <p class="muted">
                {"Widgets over your objects, computed live from their rows. Definitions live in this browser for now."}
            </p>
            {move || {
                let current = widgets.get();
                if current.is_empty() {
                    view! {
                        <p class="muted">
                            "No widgets yet — add the first one below."
                        </p>
                    }
                        .into_any()
                } else {
                    let map = data.get();
                    view! {
                        <div class="dash-grid">
                            {current
                                .iter()
                                .map(|w| {
                                    let body = match map.get(&w.object_id) {
                                        None => view! { <p class="muted">"Loading…"</p> }.into_any(),
                                        Some(view) => {
                                            let names = std::collections::HashMap::new();
                                            let records = db_records(view, &names);
                                            if w.chart == "count" {
                                                view! {
                                                    <p class="kpi-num">{records.len().to_string()}</p>
                                                    <p class="muted">"records"</p>
                                                }
                                                    .into_any()
                                            } else if w.chart == "sum" {
                                                let fid = w.field_id.clone().unwrap_or_default();
                                                let mut total = 0.0f64;
                                                for record in &records {
                                                    let v = record.get(&fid);
                                                    if let Some(n) = v.as_f64() {
                                                        total += n;
                                                    } else if let Some(micros) = v
                                                        .get("micros")
                                                        .and_then(|m| m.as_f64())
                                                    {
                                                        total += micros / 1_000_000.0;
                                                    }
                                                }
                                                let text = if total.fract() == 0.0 {
                                                    format!("{}", total as i64)
                                                } else {
                                                    format!("{total:.2}")
                                                };
                                                view! {
                                                    <p class="kpi-num">{text}</p>
                                                    <p class="muted">
                                                        {format!("sum of {}", w.field_label.clone().unwrap_or_default())}
                                                    </p>
                                                }
                                                    .into_any()
                                            } else {
                                                let fid = w.field_id.clone().unwrap_or_default();
                                                let mut counts: Vec<(String, usize)> = Vec::new();
                                                for record in &records {
                                                    let key = js_string(&record.get(&fid));
                                                    let key = if key.is_empty() {
                                                        "(empty)".to_string()
                                                    } else {
                                                        key
                                                    };
                                                    if let Some(row) = counts
                                                        .iter_mut()
                                                        .find(|(k, _)| *k == key)
                                                    {
                                                        row.1 += 1;
                                                    } else {
                                                        counts.push((key, 1));
                                                    }
                                                }
                                                counts.sort_by(|a, b| b.1.cmp(&a.1));
                                                let max = counts
                                                    .iter()
                                                    .map(|(_, c)| *c)
                                                    .max()
                                                    .unwrap_or(1);
                                                let total_count: usize =
                                                    counts.iter().map(|(_, c)| *c).sum();
                                                let avg = if counts.is_empty() {
                                                    0.0
                                                } else {
                                                    total_count as f64 / counts.len() as f64
                                                };
                                                let bench_pct =
                                                    (avg * 100.0 / max as f64).min(100.0);
                                                view! {
                                                    <div>
                                                        <div class="dash-bench-row">
                                                            <span class="dash-bench-pill">
                                                                {format!("avg {avg:.1}")}
                                                            </span>
                                                        </div>
                                                        {counts
                                                            .iter()
                                                            .take(8)
                                                            .map(|(label, count)| {
                                                                let pct = count * 100 / max;
                                                                let under = (*count as f64) < avg;
                                                                view! {
                                                                    <div class="dash-bar">
                                                                        <div class="row" style="justify-content:space-between">
                                                                            <span>{label.clone()}</span>
                                                                            <span class="muted">{count.to_string()}</span>
                                                                        </div>
                                                                        <div class="dash-track">
                                                                            <div
                                                                                class=if under { "dash-fill under" } else { "dash-fill" }
                                                                                style:width=format!("{pct}%")
                                                                            ></div>
                                                                            <div
                                                                                class="dash-bench"
                                                                                style:left=format!("{bench_pct:.1}%")
                                                                            ></div>
                                                                        </div>
                                                                    </div>
                                                                }
                                                            })
                                                            .collect::<Vec<_>>()}
                                                    </div>
                                                }
                                                    .into_any()
                                            }
                                        }
                                    };
                                    let widget_id = w.id.clone();
                                    view! {
                                        <div class="dash-card">
                                            <div class="row" style="justify-content:space-between">
                                                <strong>{w.title.clone()}</strong>
                                                <button
                                                    on:click=move |_| {
                                                        let widget_id = widget_id.clone();
                                                        set_widgets.update(|list| {
                                                            list.retain(|x| x.id != widget_id);
                                                            save_dashboard_widgets(list);
                                                        });
                                                    }
                                                >
                                                    "×"
                                                </button>
                                            </div>
                                            <p class="muted">{w.object_name.clone()}</p>
                                            {body}
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                        .into_any()
                }
            }}
            <h4>Add a widget</h4>
            <div class="composer">
                <input
                    placeholder="Widget title"
                    prop:value=move || f_title.get()
                    on:input=move |ev| set_f_title.set(event_target_value(&ev))
                />
                <select
                    prop:value=move || f_object.get()
                    on:change=move |ev| {
                        let value = event_target_value(&ev);
                        set_f_object.set(value.clone());
                        set_f_field.set(String::new());
                        if value.is_empty() {
                            set_form_fields.set(Vec::new());
                            return;
                        }
                        let session = session_form.clone();
                        act_form(Box::pin(async move {
                            let view = api::get_database(&session, &value).await?;
                            set_form_fields.set(
                                view.fields
                                    .into_iter()
                                    .filter(|f| !f.system && f.state != "Deleted")
                                    .collect(),
                            );
                            Ok(())
                        }));
                    }
                >
                    <option value="">{"Choose an object\u{2026}"}</option>
                    {move || {
                        objects_list
                            .get()
                            .iter()
                            .map(|(id, name)| {
                                view! { <option value=id.clone()>{name.clone()}</option> }
                            })
                            .collect::<Vec<_>>()
                    }}
                </select>
                <select
                    prop:value=move || f_chart.get()
                    on:change=move |ev| {
                        set_f_chart.set(event_target_value(&ev));
                        set_f_field.set(String::new());
                    }
                >
                    <option value="count">Count of records</option>
                    <option value="group">Count by field</option>
                    <option value="sum">Sum of a field</option>
                </select>
                {move || {
                    let chart = f_chart.get();
                    (chart != "count").then(|| {
                        let fields = form_fields.get();
                        let wanted: &[&str] = if chart == "sum" {
                            &["Number", "Currency", "Rating"]
                        } else {
                            &["Select", "MultiSelect", "Text", "Date", "Checkbox", "Email"]
                        };
                        view! {
                            <select
                                prop:value=move || f_field.get()
                                on:change=move |ev| set_f_field.set(event_target_value(&ev))
                            >
                                <option value="">{"Choose a field\u{2026}"}</option>
                                {fields
                                    .iter()
                                    .filter(|f| wanted.contains(&f.field_type.as_str()))
                                    .map(|f| {
                                        view! {
                                            <option value=f.id.clone()>{f.label.clone()}</option>
                                        }
                                    })
                                    .collect::<Vec<_>>()}
                            </select>
                        }
                    })
                }}
                <button class="primary" on:click=move |_| {
                    let object_id = f_object.get_untracked();
                    if object_id.is_empty() {
                        return;
                    }
                    let chart = f_chart.get_untracked();
                    let field_id = f_field.get_untracked();
                    if chart != "count" && field_id.is_empty() {
                        return;
                    }
                    let object_name = objects_list
                        .get_untracked()
                        .iter()
                        .find(|(id, _)| *id == object_id)
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default();
                    let field_label = form_fields
                        .get_untracked()
                        .iter()
                        .find(|f| f.id == field_id)
                        .map(|f| f.label.clone());
                    let title = {
                        let t = f_title.get_untracked();
                        if t.trim().is_empty() {
                            object_name.clone()
                        } else {
                            t
                        }
                    };
                    let widget = DashboardWidget {
                        id: format!("w-{}", js_sys::Date::now() as i64),
                        title,
                        object_id: object_id.clone(),
                        object_name,
                        chart,
                        field_id: if field_id.is_empty() {
                            None
                        } else {
                            Some(field_id)
                        },
                        field_label,
                    };
                    set_widgets.update(|list| {
                        list.push(widget);
                        save_dashboard_widgets(list);
                    });
                    set_f_title.set(String::new());
                    let session = session_add.clone();
                    act_add(Box::pin(async move {
                        if let Ok(view) = api::get_database(&session, &object_id).await {
                            set_data.update(|map| {
                                map.insert(object_id.clone(), view);
                            });
                        }
                        Ok(())
                    }));
                }>
                    Add widget
                </button>
            </div>
        </div>
    }
}

/* ------------------------------------------------ settings */

#[component]
pub fn SettingsPane(initial_page: Option<String>, nav: crate::app::Nav) -> impl IntoView {
    let session = session();
    let (session_view, set_session_view) =
        signal(Option::<SessionView>::None);
    let (workspace_name, set_workspace_name) = signal(String::new());
    let (members, set_members) = signal(Option::<MembersResponse>::None);
    let (connections, set_connections) =
        signal(Vec::<intendant_core_domain::syncprov::ProviderConnection>::new());
    let (credentials, set_credentials) =
        signal(Vec::<AgentCredentialView>::new());
    let (invite_email, set_invite_email) = signal(String::new());
    let (invite_role, set_invite_role) = signal("Member".to_string());
    let (conn_kind, set_conn_kind) = signal("mail".to_string());
    let (conn_account, set_conn_account) = signal(String::new());
    let (theme_pref, set_theme_pref) = signal(
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item("intendant.theme").ok().flatten())
            .unwrap_or_else(|| "device".to_string()),
    );
    let (error, set_error) = signal(Option::<String>::None);
    let (page, _set_page) = signal(
        initial_page
            .filter(|pg| {
                ["profile", "workspace", "members", "integrations", "api", "plans", "data"]
                    .contains(&pg.as_str())
            })
            .unwrap_or_else(|| "profile".to_string()),
    );
    let nav_open = nav.open.clone();

    let act: Arc<dyn Fn(ActFuture) + Send + Sync> = Arc::new(move |fut: ActFuture| {
        spawn_local(async move {
            if let Err(e) = fut.await {
                set_error.set(Some(e.message));
            }
        });
    });

    let load_members = {
        let session_m = session.clone();
        let act_m = act.clone();
        move || {
            let session = session_m.clone();
            act_m(Box::pin(async move {
                let result = api::list_members(&session).await?;
                set_members.set(Some(result));
                Ok(())
            }));
        }
    };

    {
        let session_load = session.clone();
        let act_load = act.clone();
        let load_members = load_members.clone();
        act_load(Box::pin(async move {
            if let Ok(view) = api::session_info(&session_load).await {
                if let Ok(list) = api::list_workspaces(&session_load).await {
                    if let Some(ws) = list
                        .workspaces
                        .iter()
                        .find(|w| w.id == view.workspace_id)
                    {
                        set_workspace_name.set(ws.name.clone());
                    }
                }
                set_session_view.set(Some(view));
            }
            load_members();
            if let Ok(result) = api::provider_connections(&session_load).await {
                set_connections.set(result.connections);
            }
            if let Ok(result) = api::list_agent_credentials(&session_load).await {
                set_credentials.set(result.credentials);
            }
            Ok(())
        }));
    }

    let act_invite = act.clone();
    let session_invite = session.clone();
    let act_members = act.clone();
    let session_members = session.clone();
    let act_conns = act.clone();
    let session_conns = session.clone();
    let act_creds = act.clone();
    let session_creds = session.clone();
    let act_connect = act.clone();
    let session_connect = session.clone();
    let load_members_invite = load_members.clone();
    let load_members_remove = load_members.clone();

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <h3>Settings</h3>

            <div class=move || if page.get() == "profile" { "settings-page" } else { "settings-page is-hidden" }>
            <h4>Profile & experience</h4>
            {move || {
                let view = session_view.get();
                let member_list = members.get();
                view.map(|sv| {
                    let me = member_list
                        .as_ref()
                        .and_then(|m| {
                            m.members.iter().find(|x| x.user_id == sv.user_id)
                        });
                    let email = me.map(|m| m.email.clone()).unwrap_or_default();
                    let display = me
                        .map(|m| m.display_name.clone())
                        .unwrap_or_default();
                    view! {
                        <div>
                            {(!display.is_empty()).then(|| {
                                view! { <p>{format!("{} · {}", display, email)}</p> }
                            })}
                            {(display.is_empty() && !email.is_empty()).then(|| {
                                view! { <p>{email.clone()}</p> }
                            })}
                            <p class="muted">
                                {format!("Role {} · user {}", sv.role, &sv.user_id[..8.min(sv.user_id.len())])}
                            </p>
                        </div>
                    }
                })
            }}
            <div class="row">
                <span class="muted">Appearance</span>
                {["device", "light", "dark"].iter().map(|choice| {
                    let choice = choice.to_string();
                    let choice_click = choice.clone();
                    let choice_class = choice.clone();
                    view! {
                        <button
                            class:primary=move || theme_pref.get() == choice_class
                            on:click=move |_| {
                                if let Some(store) = web_sys::window()
                                    .and_then(|w| w.local_storage().ok().flatten())
                                {
                                    let _ = store.set_item("intendant.theme", &choice_click);
                                }
                                set_theme_pref.set(choice_click.clone());
                            }
                        >
                            {choice.clone()}
                        </button>
                    }
                }).collect::<Vec<_>>()}
                <span class="muted">"applies when the app reloads"</span>
            </div>

            </div>
            <div class=move || if page.get() == "workspace" { "settings-page" } else { "settings-page is-hidden" }>
            <h4>Workspace</h4>
            {move || {
                let name = workspace_name.get();
                session_view.get().map(|sv| {
                    view! {
                        <p class="muted">
                            {format!("{} · workspace {}", name, &sv.workspace_id[..8.min(sv.workspace_id.len())])}
                        </p>
                    }
                })
            }}

            </div>
            <div class=move || if page.get() == "members" { "settings-page" } else { "settings-page is-hidden" }>
            <h4>Members & roles</h4>
            {move || {
                let act = act_members.clone();
                let session = session_members.clone();
                members.get().map(|m| {
                    view! {
                        <div>
                            {m
                                .members
                                .iter()
                                .map(|member| {
                                    let act = act.clone();
                                    let session = session.clone();
                                    let load_click = load_members_remove.clone();
                                    let member_id = member.id.clone();
                                    let is_self = session_view
                                        .get_untracked()
                                        .map(|sv| sv.user_id == member.user_id)
                                        .unwrap_or(false);
                                    view! {
                                        <div class="row">
                                            <span>
                                                {if member.display_name.is_empty() {
                                                    member.email.clone()
                                                } else {
                                                    format!("{} · {}", member.display_name, member.email)
                                                }}
                                            </span>
                                            <span class="muted">{member.role.clone()}</span>
                                            {(!is_self).then(|| {
                                                view! {
                                                    <button on:click=move |_| {
                                                        let session = session.clone();
                                                        let member_id = member_id.clone();
                                                        let load = load_click.clone();
                                                        act(Box::pin(async move {
                                                            api::remove_member(&session, &member_id)
                                                                .await?;
                                                            load();
                                                            Ok(())
                                                        }));
                                                    }>
                                                        "Remove"
                                                    </button>
                                                }
                                            })}
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                            {m
                                .invitations
                                .iter()
                                .map(|inv| {
                                    view! {
                                        <p class="muted">
                                            {format!("Invited: {} · {} · {}", inv.email, inv.role, inv.state)}
                                        </p>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                })
            }}
            <div class="composer">
                <input
                    placeholder="Invite by email"
                    prop:value=move || invite_email.get()
                    on:input=move |ev| set_invite_email.set(event_target_value(&ev))
                />
                <select
                    prop:value=move || invite_role.get()
                    on:change=move |ev| set_invite_role.set(event_target_value(&ev))
                >
                    <option value="Member">Member</option>
                    <option value="Admin">Admin</option>
                    <option value="Owner">Owner</option>
                </select>
                <button class="primary" on:click=move |_| {
                    let session = session_invite.clone();
                    let email = invite_email.get_untracked();
                    let role = invite_role.get_untracked();
                    let load = load_members_invite.clone();
                    act_invite(Box::pin(async move {
                        api::invite_member(
                                &session,
                                serde_json::json!({ "email": email, "role": role }),
                            )
                            .await?;
                        set_invite_email.set(String::new());
                        load();
                        Ok(())
                    }));
                }>
                    Invite
                </button>
            </div>

            </div>
            <div class=move || if page.get() == "integrations" { "settings-page" } else { "settings-page is-hidden" }>
            <h4>Integrations</h4>
            {move || {
                let act = act_conns.clone();
                let session = session_conns.clone();
                let list = connections.get();
                if list.is_empty() {
                    view! { <p class="muted">"No provider connections yet."</p> }.into_any()
                } else {
                    view! {
                        <div>
                            {list
                                .iter()
                                .map(|conn| {
                                    let act = act.clone();
                                    let session = session.clone();
                                    let conn_id = conn.id.to_hex();
                                    view! {
                                        <div class="row">
                                            <span>
                                                {format!("{:?} · {} · {}", conn.kind, conn.provider, conn.external_account)}
                                            </span>
                                            <button on:click=move |_| {
                                                let session = session.clone();
                                                let conn_id = conn_id.clone();
                                                act(Box::pin(async move {
                                                    api::disconnect_provider(&session, &conn_id)
                                                        .await?;
                                                    if let Ok(result) = api::provider_connections(
                                                        &session,
                                                    )
                                                    .await
                                                    {
                                                        set_connections.set(result.connections);
                                                    }
                                                    Ok(())
                                                }));
                                            }>
                                                "Disconnect"
                                            </button>
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                        .into_any()
                }
            }}
            <div class="composer">
                <select
                    prop:value=move || conn_kind.get()
                    on:change=move |ev| set_conn_kind.set(event_target_value(&ev))
                >
                    <option value="mail">Mail</option>
                    <option value="calendar">Calendar</option>
                </select>
                <input
                    placeholder="Account (e.g. founder@example.com)"
                    prop:value=move || conn_account.get()
                    on:input=move |ev| set_conn_account.set(event_target_value(&ev))
                />
                <button class="primary" on:click=move |_| {
                    let session = session_connect.clone();
                    let kind = conn_kind.get_untracked();
                    let account = conn_account.get_untracked();
                    act_connect(Box::pin(async move {
                        api::connect_provider(
                                &session,
                                serde_json::json!({
                                    "kind": kind,
                                    "provider": "simulated",
                                    "account": account,
                                }),
                            )
                            .await?;
                        set_conn_account.set(String::new());
                        if let Ok(result) = api::provider_connections(&session).await {
                            set_connections.set(result.connections);
                        }
                        Ok(())
                    }));
                }>
                    Connect simulated provider
                </button>
            </div>

            </div>
            <div class=move || if page.get() == "api" { "settings-page" } else { "settings-page is-hidden" }>
            <h4>API keys & developers</h4>
            <p class="muted">
                "Agent credentials are this build's API keys — each carries its own scope, and revoking one ends its access."
            </p>
            {move || {
                let act = act_creds.clone();
                let session = session_creds.clone();
                let list = credentials.get();
                if list.is_empty() {
                    view! { <p class="muted">"No agent credentials yet — create an agent to issue one."</p> }
                        .into_any()
                } else {
                    view! {
                        <div>
                            {list
                                .iter()
                                .map(|cred| {
                                    let act = act.clone();
                                    let session = session.clone();
                                    let cred_id = cred.id.clone();
                                    view! {
                                        <div class="row">
                                            <span>
                                                {format!("{} · {} · {}", cred.label, cred.state, &cred.id[..8.min(cred.id.len())])}
                                            </span>
                                            {(cred.state == "Active").then(|| {
                                                view! {
                                                    <button on:click=move |_| {
                                                        let session = session.clone();
                                                        let cred_id = cred_id.clone();
                                                        act(Box::pin(async move {
                                                            api::revoke_agent_credential(&session, &cred_id)
                                                                .await?;
                                                            if let Ok(result) = api::list_agent_credentials(
                                                                &session,
                                                            )
                                                            .await
                                                            {
                                                                set_credentials.set(result.credentials);
                                                            }
                                                            Ok(())
                                                        }));
                                                    }>
                                                        "Revoke"
                                                    </button>
                                                }
                                            })}
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                        .into_any()
                }
            }}

            </div>
            <div class=move || if page.get() == "plans" { "settings-page" } else { "settings-page is-hidden" }>
            <h4>Plans</h4>
            <EntitlementsPane />
            </div>
            <div class=move || if page.get() == "data" { "settings-page" } else { "settings-page is-hidden" }>
                <h4>Data</h4>
                <p class="muted">
                    "Exports of the workspace's data, and the way in. Import batches — with undo and failure reports — live in the import flow."
                </p>
                <div class="row">
                    <button class="nav" on:click=move |_| nav_open(PaneState::surface("imports"))>
                        "Import data"
                    </button>
                </div>
                <ExportPane />
            </div>
        </div>
    }
}

/* ------------------------------------------------ workflows */

/// Workflows are the routines seen as processes: every
/// workflow, every run, every step, in one place. The
/// backend has no second workflow engine — a run's steps
/// are its session transcript — and this surface says so
/// rather than dressing routines up as something else.
/// No canvas: there is no workflow yet whose shape a
/// drawing would explain better than its run history.
#[component]
pub fn WorkflowsPane() -> impl IntoView {
    let session = session();
    let (routines, set_routines) = signal(Vec::<RoutineView>::new());
    let (runs, set_runs) =
        signal(Vec::<(String, RoutineRunView)>::new());
    let (open_session, set_open_session) = signal(Option::<String>::None);
    let (steps, set_steps) =
        signal(Vec::<TranscriptEntryView>::new());
    let (error, set_error) = signal(Option::<String>::None);

    let act: Arc<dyn Fn(ActFuture) + Send + Sync> = Arc::new(move |fut: ActFuture| {
        spawn_local(async move {
            if let Err(e) = fut.await {
                set_error.set(Some(e.message));
            }
        });
    });

    let load = {
        let session_l = session.clone();
        let act_l = act.clone();
        move || {
            let session = session_l.clone();
            act_l(Box::pin(async move {
                let result = api::list_routines(&session).await?;
                let mut all_runs: Vec<(String, RoutineRunView)> = Vec::new();
                for routine in &result.routines {
                    if let Ok(rr) =
                        api::list_routine_runs(&session, &routine.id).await
                    {
                        for run in rr.runs {
                            all_runs.push((routine.name.clone(), run));
                        }
                    }
                }
                all_runs.sort_by(|a, b| b.1.started_at.cmp(&a.1.started_at));
                set_routines.set(result.routines);
                set_runs.set(all_runs);
                Ok(())
            }));
        }
    };
    load();

    let act_run = act.clone();
    let session_run = session.clone();
    let act_toggle = act.clone();
    let session_toggle = session.clone();
    let act_steps = act.clone();
    let session_steps = session.clone();
    let load_after_run = load.clone();
    let load_after_toggle = load.clone();

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <h3>Workflows</h3>
            <p class="muted">
                {"Every routine is a workflow: a trigger, a gate, a plan. This is all of them with all of their runs — a run's steps are its session transcript, witnessed as they happened."}
            </p>
            {move || {
                let act_run = act_run.clone();
                let session_run = session_run.clone();
                let act_toggle = act_toggle.clone();
                let session_toggle = session_toggle.clone();
                let load_after_run = load_after_run.clone();
                let load_after_toggle = load_after_toggle.clone();
                let list = routines.get();
                if list.is_empty() {
                    view! {
                        <p class="pane-empty">
                            "No workflows yet — create one on the Routines surface."
                        </p>
                    }
                        .into_any()
                } else {
                    let runs_now = runs.get();
                    view! {
                        <div>
                            {list
                                .iter()
                                .map(|routine| {
                                    let act_run = act_run.clone();
                                    let session_run = session_run.clone();
                                    let act_toggle = act_toggle.clone();
                                    let session_toggle = session_toggle.clone();
                                    let load_after_run = load_after_run.clone();
                                    let load_after_toggle = load_after_toggle.clone();
                                    let trigger_text = if routine.trigger.kind == "schedule" {
                                        match routine.trigger.interval_millis {
                                            Some(ms) if ms >= 60_000 => {
                                                format!("Every {} min", ms / 60_000)
                                            }
                                            Some(ms) => format!("Every {}s", ms / 1000),
                                            None => "Schedule".to_string(),
                                        }
                                    } else {
                                        format!("On {}", routine.trigger.event_kind.clone().unwrap_or_default())
                                    };
                                    let condition_text = routine
                                        .condition
                                        .clone()
                                        .map(|c| format!("Only run if: {c}"));
                                    let my_runs = runs_now
                                        .iter()
                                        .filter(|(_, r)| r.routine_id == routine.id)
                                        .count();
                                    let last = runs_now
                                        .iter()
                                        .find(|(_, r)| r.routine_id == routine.id);
                                    let routine_id = routine.id.clone();
                                    let routine_id_toggle = routine.id.clone();
                                    let enabled = routine.enabled;
                                    view! {
                                        <div style="padding:12px;border:1px solid var(--color-border-default);border-radius:12px;margin-bottom:10px">
                                            <div class="row" style="justify-content:space-between">
                                                <strong>{routine.name.clone()}</strong>
                                                <span class="muted">
                                                    {if enabled { "enabled" } else { "disabled" }}
                                                </span>
                                            </div>
                                            <p class="muted">
                                                {trigger_text}
                                                {condition_text
                                                    .map(|c| format!(" · {c}"))
                                                    .unwrap_or_default()}
                                            </p>
                                            <p class="muted">
                                                {format!("{} runs", my_runs)}
                                                {last
                                                    .map(|(_, r)| {
                                                        format!(" · last: {} — {}", r.state, r.summary)
                                                    })
                                                    .unwrap_or_default()}
                                                {(routine.consecutive_failures > 0)
                                                    .then(|| {
                                                        format!(" · {} consecutive failures", routine.consecutive_failures)
                                                    })
                                                    .unwrap_or_default()}
                                            </p>
                                            <div class="row">
                                                <button on:click=move |_| {
                                                    let session = session_run.clone();
                                                    let id = routine_id.clone();
                                                    let load = load_after_run.clone();
                                                    act_run(Box::pin(async move {
                                                        api::run_routine(&session, &id).await?;
                                                        load();
                                                        Ok(())
                                                    }));
                                                }>
                                                    "Run now"
                                                </button>
                                                <button on:click=move |_| {
                                                    let session = session_toggle.clone();
                                                    let id = routine_id_toggle.clone();
                                                    let load = load_after_toggle.clone();
                                                    act_toggle(Box::pin(async move {
                                                        api::set_routine_enabled(&session, &id, !enabled)
                                                            .await?;
                                                        load();
                                                        Ok(())
                                                    }));
                                                }>
                                                    {if enabled { "Disable" } else { "Enable" }}
                                                </button>
                                            </div>
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                        .into_any()
                }
            }}
            <h4>All runs</h4>
            {move || {
                let act = act_steps.clone();
                let session = session_steps.clone();
                let list = runs.get();
                if list.is_empty() {
                    view! { <p class="pane-empty">"No runs yet."</p> }.into_any()
                } else {
                    view! {
                        <div>
                            {list
                                .iter()
                                .map(|(name, run)| {
                                    let session_id = run.session_id.clone();
                                    let is_open = open_session
                                        .get()
                                        .as_deref()
                                        == session_id.as_deref()
                                        && session_id.is_some();
                                    let act_row = act.clone();
                                    let session_row = session.clone();
                                    view! {
                                        <div style="margin-bottom:8px">
                                            <div class="row">
                                                <span>
                                                    {format!("{} · {} · {}", name, run.state, run.trigger_kind)}
                                                </span>
                                                <span class="muted">
                                                    {crate::crm::format_date_value(
                                                        &serde_json::json!(run.started_at),
                                                        true,
                                                    )}
                                                </span>
                                                {session_id.clone().map(|sid| {
                                                    view! {
                                                        <button on:click=move |_| {
                                                            let session = session_row.clone();
                                                            let sid = sid.clone();
                                                            if open_session.get_untracked().as_deref()
                                                                == Some(sid.as_str())
                                                            {
                                                                set_open_session.set(None);
                                                                set_steps.set(Vec::new());
                                                                return;
                                                            }
                                                            act_row(Box::pin(async move {
                                                                let view = api::get_agent_session(
                                                                        &session, &sid,
                                                                    )
                                                                    .await?;
                                                                set_steps.set(view.transcript);
                                                                set_open_session.set(Some(sid));
                                                                Ok(())
                                                            }));
                                                        }>
                                                            "Steps"
                                                        </button>
                                                    }
                                                })}
                                            </div>
                                            <p class="muted">{run.summary.clone()}</p>
                                            {is_open.then(|| {
                                                view! {
                                                    <div style="margin-left:12px">
                                                        {steps
                                                            .get()
                                                            .iter()
                                                            .map(|entry| {
                                                                view! {
                                                                    <p class="muted">
                                                                        {format!("{}: {}", entry.kind, entry.text)}
                                                                    </p>
                                                                }
                                                            })
                                                            .collect::<Vec<_>>()}
                                                    </div>
                                                }
                                            })}
                                        </div>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                        .into_any()
                }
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

/// Plan tiers and the workspace's current entitlement:
/// the Plans page of Settings. This block used to live
/// inside the export pane, which put plan administration
/// on the Data page; the Data page now holds the export
/// itself, and plans live here.
#[component]
pub fn EntitlementsPane() -> impl IntoView {
    let session = session();
    let (plans, set_plans) =
        signal(Vec::<intendant_core_domain::distribution::PlanDefinition>::new());
    let (status, set_status) =
        signal(Option::<intendant_core_domain::distribution::EntitlementStatus>::None);
    let (error, set_error) = signal(Option::<String>::None);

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
                    set_plans.set(p.plans);
                    set_status.set(Some(s.status));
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
    let session_assign = session.clone();

    view! {
        <div>
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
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
                            " \u{b7} {} storage/seat \u{b7} ",
                            format_bytes(plan.storage_bytes_per_seat),
                        ));
                        line.push_str(&match plan.connected_mail_accounts {
                            None => "unlimited mail accounts".to_string(),
                            Some(n) => format!("{n} mail accounts"),
                        });
                        line.push_str(&format!(
                            " \u{b7} {} AI credits/seat/mo",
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
                        "Current: {} \u{b7} storage {} of {} \u{b7} mail accounts {}",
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
        </div>
    }
}

#[component]
pub fn ExportPane() -> impl IntoView {
    let session = session();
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
                    let e = api::exports(&session).await?;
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

    let act_run = act.clone();
    let act_entry = act.clone();
    let session_run = session.clone();
    let session_entry = session.clone();

    view! {
        <div class="surface">
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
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
