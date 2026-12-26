//! The witness layer's surfaces (Phase B): the Agents pane
//! (agent actors and their credentials, personas, standing
//! approvals, invoking sessions), the Session view (the step
//! trail as the primary column, with steer and stop and the
//! approval decided in place), and the Approvals queue.
//!
//! The runner behind these surfaces is the simulated one and
//! the session record says so; nothing here claims a live
//! model wire. Panes follow the house discipline: an alive
//! flag guards every spawned future's completion (entry 230's
//! rule), and a failed load surfaces as a banner, never a
//! blank.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use intendant_core_protocol::views::*;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;

use crate::api::{self, PaneState, Session};
use crate::app::Nav;

fn session() -> Session {
    use_context::<Session>().expect("session context")
}

pub const GATE_CLASSES: &[(&str, &str)] = &[
    ("send_mail", "Send mail"),
    ("merge_code_change", "Merge a code change"),
    ("sharing_change", "Change sharing"),
    ("delete_item", "Delete an item"),
    ("external_action", "Act outside the workspace"),
    ("act_on_behalf", "Act on another member's behalf"),
];

pub const SCOPE_PRESETS: &[&str] = &["Read Only", "Read and Write", "Maximally Permissive"];

fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

fn fmt_time(millis: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(millis as f64));
    let s: String = d.to_locale_string("en-US", &js_sys::Object::new()).into();
    s
}

fn scope_summary(scope: &BTreeMap<String, String>) -> String {
    let total = scope.len();
    let writes = scope.values().filter(|v| *v == "Write").count();
    let reads = scope.values().filter(|v| *v == "Read").count();
    if total > 0 && writes == total {
        "Maximally Permissive".to_string()
    } else if total > 0 && reads == total {
        "Read Only".to_string()
    } else if writes == 0 && reads == 0 {
        "No access".to_string()
    } else {
        format!("Custom scope ({writes} write, {reads} read)")
    }
}

fn state_label(state: &str) -> &'static str {
    match state {
        "Queued" => "Queued",
        "Running" => "Running",
        "AwaitingApproval" => "Awaiting approval",
        "Completed" => "Completed",
        "Failed" => "Failed",
        "Stopped" => "Stopped",
        _ => "Unknown",
    }
}

/// Scroll an element into view by id (the panes module
/// keeps its own copy; this one serves the witness panes).
fn scroll_to_element(id: &str) {
    if let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
    {
        el.scroll_into_view();
    }
}

fn state_class(state: &str) -> &'static str {
    match state {
        "Running" => "wit-chip wit-chip-running",
        "AwaitingApproval" => "wit-chip wit-chip-waiting",
        "Queued" => "wit-chip wit-chip-queued",
        "Completed" => "wit-chip wit-chip-done",
        "Failed" => "wit-chip wit-chip-failed",
        _ => "wit-chip wit-chip-stopped",
    }
}

fn is_live(state: &str) -> bool {
    matches!(state, "Queued" | "Running" | "AwaitingApproval")
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let cut: String = text.chars().take(max).collect();
        format!("{cut}…")
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").trim().to_string()
}

/* -------------------------------------------------- shared bits */

#[component]
fn StateChip(state: String) -> impl IntoView {
    let class = state_class(&state);
    let label = state_label(&state);
    view! { <span class=class>{label}</span> }
}

#[component]
pub fn ApprovalCard(
    approval: ApprovalRequestView,
    on_decide: Callback<(String, bool)>,
    on_open: Callback<String>,
) -> impl IntoView {
    let id = approval.id.clone();
    let session_id = approval.session_id.clone();
    let id_approve = id.clone();
    let id_decline = id.clone();
    let expires = approval.expires_at;
    let now = js_sys::Date::now() as i64;
    let hours_left = ((expires - now) as f64 / 3_600_000.0).max(0.0);
    let expiry_note = if hours_left >= 1.0 {
        format!("Expires in {:.0}h", hours_left.ceil())
    } else {
        format!("Expires in {:.0}m", (hours_left * 60.0).ceil())
    };
    view! {
        <div class="wit-card wit-card-gate">
            <div class="wit-card-head">
                <span class="wit-gate-label">{approval.gate_label.clone()}</span>
                <span class="muted">{expiry_note}</span>
            </div>
            <div class="wit-card-action mono">{approval.method.clone()}</div>
            <div class="wit-card-target">
                {"Target: "}
                <span class="mono">
                    {if approval.target.is_empty() {
                        "(none named)".to_string()
                    } else {
                        approval.target.clone()
                    }}
                </span>
            </div>
            <p class="wit-card-reason">{truncate(&approval.reason, 280)}</p>
            <div class="wit-card-actions">
                <button
                    class="cmp-btn-primary"
                    on:click=move |_| on_decide.run((id_approve.clone(), true))
                >
                    "Approve"
                </button>
                <button
                    class="cmp-btn-secondary"
                    on:click=move |_| on_decide.run((id_decline.clone(), false))
                >
                    "Decline"
                </button>
                <button
                    class="cmp-btn-secondary"
                    on:click=move |_| on_open.run(session_id.clone())
                >
                    "Open session"
                </button>
            </div>
        </div>
    }
}

/* -------------------------------------------------- agents pane */

/// A database cell's wire value rendered as text, for
/// the mention picker's record labels.
fn mention_cell_text(v: &serde_json::Value) -> String {
    match v.get("value") {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|i| i.as_str().map(str::to_string))
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

#[component]
pub fn AgentsPane(initial_arg: Option<String>, nav: Nav) -> impl IntoView {
    let session = session();
    let (credentials, set_credentials) = signal(Vec::<AgentCredentialView>::new());
    let (personas, set_personas) = signal(Vec::<PersonaView>::new());
    let (sessions, set_sessions) = signal(Vec::<AgentSessionView>::new());
    let (standing, set_standing) = signal(Vec::<AgentStandingApprovalView>::new());
    let (error, set_error) = signal(Option::<String>::None);
    let (selected, set_selected) = signal(Option::<String>::None);
    // The shell sidebar steers this pane: the Sessions
    // page scrolls the sessions section into view; an
    // agent page scrolls to the personas section, which
    // holds that agent's sessions.
    {
        let initial = initial_arg.clone();
        Effect::new(move |_| {
            let _ = personas.get();
            match initial.as_deref() {
                Some("sessions") => scroll_to_element("agents-sessions"),
                Some(_) => scroll_to_element("agents-personas"),
                None => {}
            }
        });
    }
    // Create-agent form.
    let (show_create, set_show_create) = signal(false);
    let (new_label, set_new_label) = signal(String::new());
    let (new_preset, set_new_preset) = signal("Read Only".to_string());
    let (issued, set_issued) = signal(Option::<IssuedAgentView>::None);
    // Persona form.
    let (persona_name, set_persona_name) = signal(String::new());
    let (persona_preset, set_persona_preset) = signal("Read Only".to_string());
    // Invoke form.
    let (instruction, set_instruction) = signal(String::new());
    let (invoke_persona, set_invoke_persona) = signal(String::new());
    let (mention_records, set_mention_records) =
        signal(Vec::<(String, String, String)>::new());
    let (mention_pick, set_mention_pick) = signal(Option::<String>::None);
    // Standing-approval grant form.
    let (grant_gate, set_grant_gate) = signal("send_mail".to_string());
    let (grant_days, set_grant_days) = signal("30".to_string());

    let alive = Arc::new(AtomicBool::new(true));
    {
        let alive = alive.clone();
        on_cleanup(move || alive.store(false, Ordering::Relaxed));
    }

    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        let initial = initial_arg.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            let initial = initial.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    let creds = api::list_agent_credentials(&session).await?;
                    let pers = api::list_personas(&session).await?;
                    let sess = api::list_agent_sessions(&session).await?;
                    if selected.get_untracked().is_none() {
                        let pick = initial
                            .as_ref()
                            .filter(|a| creds.credentials.iter().any(|c| &c.id == *a))
                            .cloned()
                            .or_else(|| creds.credentials.first().map(|c| c.id.clone()));
                        if let Some(pick) = pick {
                            set_selected.set(Some(pick));
                        }
                    }
                    set_credentials.set(creds.credentials);
                    set_personas.set(pers.personas);
                    set_sessions.set(sess.sessions);
                    // Mention candidates: the workspace's CRM
                    // companies and contacts, for @-mention
                    // questions. Best-effort — a workspace
                    // without CRM simply has none.
                    let mut mentions: Vec<(String, String, String)> = Vec::new();
                    if let Ok(dbs) = api::databases(&session).await {
                        for db in &dbs.databases {
                            let kind = match db.name.as_str() {
                                "Companies" => "company",
                                "Contacts" => "contact",
                                _ => continue,
                            };
                            if let Ok(view) = api::get_database(&session, &db.id).await {
                                let label_id = view.database.label_field_id.clone();
                                for row in &view.rows {
                                    let label = row
                                        .values
                                        .get(&label_id)
                                        .map(mention_cell_text)
                                        .unwrap_or_default();
                                    if !label.is_empty() {
                                        mentions.push((
                                            row.id.clone(),
                                            label,
                                            kind.to_string(),
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    set_mention_records.set(mentions);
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
        Effect::new(move |_| load());
    }
    // Load the selected agent's standing approvals on selection.
    {
        let session = session.clone();
        let alive = alive.clone();
        Effect::new(move |_| {
            let Some(cred_id) = selected.get() else {
                return;
            };
            let Some(cred) = credentials
                .get_untracked()
                .into_iter()
                .find(|c| c.id == cred_id)
            else {
                return;
            };
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            let agent_id = cred.holder_id.clone();
            spawn_local(async move {
                if let Ok(list) = api::list_agent_standing(&session, &agent_id).await {
                    set_standing.set(list.standing_approvals);
                }
            });
        });
    }

    let act: Arc<dyn Fn(std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), api::ApiError>>>>) + Send + Sync> = {
        let load = load.clone();
        Arc::new(move |fut| {
            let load = load.clone();
            spawn_local(async move {
                match fut.await {
                    Ok(()) => load(),
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };

    let nav_open = nav.clone();
    // Per-block clones: every {move ||} region of the view and
    // every handler below captures its own set (the codebase's
    // clone discipline — a value moved into one closure is
    // gone for the others).
    let act_create = act.clone();
    let session_create = session.clone();
    let act_list = act.clone();
    let session_list = session.clone();
    let act_detail = act.clone();
    let session_detail = session.clone();
    let nav_detail = nav_open.clone();
    let act_persona = act.clone();
    let session_persona = session.clone();
    let nav_list = nav_open.clone();
    view! {
        <div class="surface wit">
            <h2>"Agents"</h2>
            <p class="muted">
                "Agent actors hold credentials; a persona caps what a session may do. Sessions run a fixed plan, and gated actions wait for a member's decision."
            </p>
            {move || {
                error
                    .get()
                    .map(|e| {
                        view! { <p class="wit-error">{e}</p> }
                    })
            }}
            <div class="wit-toolbar">
                <button
                    class="cmp-btn-primary"
                    on:click=move |_| set_show_create.set(!show_create.get_untracked())
                >
                    "New agent"
                </button>
            </div>
            {move || {
                show_create
                    .get()
                    .then(|| {
                        let act = act_create.clone();
                        let session = session_create.clone();
                        view! {
                            <div class="wit-form">
                                <label>
                                    "Label"
                                    <input
                                        prop:value=move || new_label.get()
                                        on:input=move |ev| set_new_label.set(event_target_value(&ev))
                                        placeholder="e.g. Research assistant"
                                    />
                                </label>
                                <label>
                                    "Scope"
                                    <select
                                        on:change=move |ev| set_new_preset.set(event_target_value(&ev))
                                    >
                                        {SCOPE_PRESETS
                                            .iter()
                                            .map(|p| {
                                                view! { <option value=*p>{*p}</option> }
                                            })
                                            .collect_view()}
                                    </select>
                                </label>
                                <button
                                    class="cmp-btn-primary"
                                    on:click=move |_| {
                                        let session = session.clone();
                                        let act = act.clone();
                                        let label = new_label.get_untracked();
                                        let preset = new_preset.get_untracked();
                                        act(Box::pin(async move {
                                            let issued_view = api::create_agent(
                                                    &session,
                                                    &label,
                                                    &preset,
                                                )
                                                .await?;
                                            set_issued.set(Some(issued_view));
                                            set_show_create.set(false);
                                            Ok(())
                                        }));
                                    }
                                >
                                    "Create agent"
                                </button>
                            </div>
                        }
                    })
            }}
            {move || {
                issued
                    .get()
                    .map(|issued_view| {
                        view! {
                            <div class="wit-secret">
                                <strong>"Agent created — save its secret now."</strong>
                                <p>
                                    "This secret is shown once; the server keeps only its hash. The consent summary for the granted scope follows it."
                                </p>
                                <p class="mono wit-secret-value">{issued_view.secret.clone()}</p>
                                <p class="muted">{issued_view.consent_summary.clone()}</p>
                                <button
                                    class="cmp-btn-secondary"
                                    on:click=move |_| set_issued.set(None)
                                >
                                    "I have saved it"
                                </button>
                            </div>
                        }
                    })
            }}
            <div class="wit-list">
                {move || {
                    let act = act_list.clone();
                    let session = session_list.clone();
                    let creds = credentials.get();
                    if creds.is_empty() {
                        return view! {
                            <p class="pane-empty">"No agents yet — create one to put an agent to work."</p>
                        }
                            .into_any();
                    }
                    creds
                        .into_iter()
                        .map(|cred| {
                            let cred_id = cred.id.clone();
                            let cred_id_click = cred_id.clone();
                            let is_sel = selected.get().as_deref() == Some(cred_id.as_str());
                            let act = act.clone();
                            let session = session.clone();
                            let cred_for_revoke = cred.clone();
                            view! {
                                <div
                                    class=if is_sel { "wit-row wit-row-selected" } else { "wit-row" }
                                    on:click=move |_| set_selected.set(Some(cred_id_click.clone()))
                                >
                                    <div class="wit-row-main">
                                        <span class="wit-row-title">{cred.label.clone()}</span>
                                        <span class="muted">
                                            {format!(
                                                "{} · {} · {}",
                                                scope_summary(&cred.scope),
                                                cred.state.clone(),
                                                short_id(&cred.holder_id),
                                            )}
                                        </span>
                                    </div>
                                    {(cred.state != "Revoked")
                                        .then(|| {
                                            view! {
                                                <button
                                                    class="cmp-btn-secondary"
                                                    on:click=move |ev| {
                                                        ev.stop_propagation();
                                                        let session = session.clone();
                                                        let act = act.clone();
                                                        let id = cred_for_revoke.id.clone();
                                                        act(Box::pin(async move {
                                                            api::revoke_agent_credential(&session, &id)
                                                                .await?;
                                                            Ok(())
                                                        }));
                                                    }
                                                >
                                                    "Revoke"
                                                </button>
                                            }
                                        })}
                                </div>
                            }
                        })
                        .collect_view()
                        .into_any()
                }}
            </div>
            {move || {
                let act = act_detail.clone();
                let session = session_detail.clone();
                let nav_open = nav_detail.clone();
                selected
                    .get()
                    .and_then(|cred_id| {
                        credentials
                            .get()
                            .into_iter()
                            .find(|c| c.id == cred_id)
                    })
                    .map(|cred| {
                        let agent_id = cred.holder_id.clone();
                        let cred_id = cred.id.clone();
                        let act_standing = act.clone();
                        let session_standing = session.clone();
                        let act_grant = act.clone();
                        let session_grant = session.clone();
                        let session_invoke = session.clone();
                        let nav_invoke = nav_open.clone();
                        view! {
                            <div class="wit-detail">
                                <h3>{format!("{} — standing approvals", cred.label.clone())}</h3>
                                <p class="muted">
                                    "A standing approval covers one gate class for this agent, for sessions you invoke, until it expires or is revoked."
                                </p>
                                <div class="wit-list">
                                    {move || {
                                        let act = act_standing.clone();
                                        let session = session_standing.clone();
                                        let rows = standing.get();
                                        if rows.is_empty() {
                                            return view! { <p class="muted">"No standing approvals."</p> }
                                                .into_any();
                                        }
                                        rows.into_iter()
                                            .filter(|a| a.revoked_at.is_none())
                                            .map(|a| {
                                                let act = act.clone();
                                                let session = session.clone();
                                                let id = a.id.clone();
                                                view! {
                                                    <div class="wit-row">
                                                        <div class="wit-row-main">
                                                            <span class="wit-row-title">{a.gate_label.clone()}</span>
                                                            <span class="muted">
                                                                {format!("until {}", fmt_time(a.expires_at))}
                                                            </span>
                                                        </div>
                                                        <button
                                                            class="cmp-btn-secondary"
                                                            on:click=move |_| {
                                                                let session = session.clone();
                                                                let act = act.clone();
                                                                let id = id.clone();
                                                                act(Box::pin(async move {
                                                                    api::revoke_agent_standing(&session, &id)
                                                                        .await?;
                                                                    Ok(())
                                                                }));
                                                            }
                                                        >
                                                            "Revoke"
                                                        </button>
                                                    </div>
                                                }
                                            })
                                            .collect_view()
                                            .into_any()
                                    }}
                                </div>
                                <div class="wit-form wit-form-inline">
                                    <label>
                                        "Gate"
                                        <select
                                            on:change=move |ev| set_grant_gate.set(event_target_value(&ev))
                                        >
                                            {GATE_CLASSES
                                                .iter()
                                                .map(|(key, label)| {
                                                    view! { <option value=*key>{*label}</option> }
                                                })
                                                .collect_view()}
                                        </select>
                                    </label>
                                    <label>
                                        "Days"
                                        <input
                                            prop:value=move || grant_days.get()
                                            on:input=move |ev| set_grant_days.set(event_target_value(&ev))
                                        />
                                    </label>
                                    <button
                                        class="cmp-btn-secondary"
                                        on:click=move |_| {
                                            let session = session_grant.clone();
                                            let act = act_grant.clone();
                                            let agent_id = agent_id.clone();
                                            let gate = grant_gate.get_untracked();
                                            let days: i64 = grant_days
                                                .get_untracked()
                                                .parse()
                                                .unwrap_or(30);
                                            act(Box::pin(async move {
                                                api::grant_agent_standing(
                                                        &session,
                                                        &agent_id,
                                                        &gate,
                                                        days,
                                                    )
                                                    .await?;
                                                Ok(())
                                            }));
                                        }
                                    >
                                        "Grant"
                                    </button>
                                </div>
                                <h3>"Start a session"</h3>
                                <p class="muted">
                                    "One instruction per line is prose; a line of the form DO method {json} becomes a planned act, fixed at invocation."
                                </p>
                                <div class="wit-form">
                                    <label>
                                        "Persona (optional cap)"
                                        <select
                                            on:change=move |ev| {
                                                set_invoke_persona.set(event_target_value(&ev))
                                            }
                                        >
                                            <option value="">"No persona"</option>
                                            {move || {
                                                personas
                                                    .get()
                                                    .into_iter()
                                                    .map(|p| {
                                                        view! {
                                                            <option value=p.id.clone()>{p.name.clone()}</option>
                                                        }
                                                    })
                                                    .collect_view()
                                            }}
                                        </select>
                                    </label>
                                    <label>
                                        "Mention a record (optional)"
                                        <select
                                            on:change=move |ev| {
                                                let v = event_target_value(&ev);
                                                set_mention_pick.set(
                                                    if v.is_empty() { None } else { Some(v) },
                                                )
                                            }
                                        >
                                            <option value="">"No mention"</option>
                                            {move || {
                                                mention_records
                                                    .get()
                                                    .into_iter()
                                                    .map(|(id, label, kind)| {
                                                        view! {
                                                            <option value=id.clone()>
                                                                {format!("@{label} ({kind})")}
                                                            </option>
                                                        }
                                                    })
                                                    .collect_view()
                                            }}
                                        </select>
                                    </label>
                                    <label>
                                        "Instruction"
                                        <textarea
                                            rows="5"
                                            prop:value=move || instruction.get()
                                            on:input=move |ev| {
                                                set_instruction.set(event_target_value(&ev))
                                            }
                                            placeholder="Describe the work, with DO lines for the acts."
                                        />
                                    </label>
                                    <button
                                        class="cmp-btn-primary"
                                        on:click=move |_| {
                                            let session = session_invoke.clone();
                                            let nav_open = nav_invoke.clone();
                                            let cred_id = cred_id.clone();
                                            let text = instruction.get_untracked();
                                            let text = match mention_pick.get_untracked() {
                                                Some(mid) => {
                                                    let label = mention_records
                                                        .get_untracked()
                                                        .iter()
                                                        .find(|(id, _, _)| *id == mid)
                                                        .map(|(_, l, _)| l.clone())
                                                        .unwrap_or_default();
                                                    format!(
                                                        "Question about {label}: {text}\nDO crm.record {{\"record_id\": \"{mid}\"}}\nDO crm.timeline {{\"record_id\": \"{mid}\"}}\nDO crm.discussion {{\"record_id\": \"{mid}\"}}"
                                                    )
                                                }
                                                None => text,
                                            };
                                            let persona = invoke_persona.get_untracked();
                                            spawn_local(async move {
                                                let outcome: Result<String, api::ApiError> = async {
                                                    let created = api::invoke_agent(
                                                            &session,
                                                            &cred_id,
                                                            if persona.is_empty() {
                                                                None
                                                            } else {
                                                                Some(persona.as_str())
                                                            },
                                                            &text,
                                                        )
                                                        .await?;
                                                    let run = api::run_agent_session(
                                                            &session,
                                                            &created.id,
                                                        )
                                                        .await?;
                                                    Ok(run.id)
                                                }
                                                    .await;
                                                match outcome {
                                                    Ok(id) => {
                                                        (nav_open.open)(
                                                            PaneState::with_arg("session", &id),
                                                        );
                                                    }
                                                    Err(e) => set_error.set(Some(e.message)),
                                                }
                                            });
                                        }
                                    >
                                        "Invoke and run"
                                    </button>
                                </div>
                            </div>
                        }
                    })
            }}
            <h3 id="agents-personas">"Personas"</h3>
            <div class="wit-list">
                {move || {
                    let rows = personas.get();
                    if rows.is_empty() {
                        return view! { <p class="pane-empty">"No personas yet."</p> }.into_any();
                    }
                    rows.into_iter()
                        .map(|p| {
                            view! {
                                <div class="wit-row">
                                    <div class="wit-row-main">
                                        <span class="wit-row-title">{p.name.clone()}</span>
                                        <span class="muted">{scope_summary(&p.scope)}</span>
                                    </div>
                                </div>
                            }
                        })
                        .collect_view()
                        .into_any()
                }}
            </div>
            <div class="wit-form wit-form-inline">
                <label>
                    "Name"
                    <input
                        prop:value=move || persona_name.get()
                        on:input=move |ev| set_persona_name.set(event_target_value(&ev))
                        placeholder="e.g. Careful"
                    />
                </label>
                <label>
                    "Scope cap"
                    <select on:change=move |ev| set_persona_preset.set(event_target_value(&ev))>
                        {SCOPE_PRESETS
                            .iter()
                            .map(|p| view! { <option value=*p>{*p}</option> })
                            .collect_view()}
                    </select>
                </label>
                <button
                    class="cmp-btn-secondary"
                    on:click=move |_| {
                        let session = session_persona.clone();
                        let act = act_persona.clone();
                        let name = persona_name.get_untracked();
                        let preset = persona_preset.get_untracked();
                        act(Box::pin(async move {
                            api::create_persona(&session, &name, &preset).await?;
                            Ok(())
                        }));
                    }
                >
                    "Create persona"
                </button>
            </div>
            <h3 id="agents-sessions">"Recent sessions"</h3>
            <div class="wit-list">
                {move || {
                    let rows = sessions.get();
                    if rows.is_empty() {
                        return view! { <p class="pane-empty">"No sessions yet."</p> }.into_any();
                    }
                    let nav_open = nav_list.clone();
                    rows.into_iter()
                        .take(12)
                        .map(|s| {
                            let nav_open = nav_open.clone();
                            let id = s.id.clone();
                            view! {
                                <div
                                    class="wit-row wit-row-link"
                                    on:click=move |_| {
                                        (nav_open.open)(PaneState::with_arg("session", &id))
                                    }
                                >
                                    <div class="wit-row-main">
                                        <span class="wit-row-title">
                                            {truncate(&first_line(&s.instruction), 72)}
                                        </span>
                                        <span class="muted">{fmt_time(s.created_at)}</span>
                                    </div>
                                    <StateChip state=s.state.clone() />
                                </div>
                            }
                        })
                        .collect_view()
                        .into_any()
                }}
            </div>
        </div>
    }
}

/* ------------------------------------------------ session view */

thread_local! {
    /// Live poll timers (interval handle, callback) for mounted
    /// session panes. The callback type is not Send, so it can
    /// never ride inside a stored closure; it lives here, keyed
    /// by handle, and the pane's cleanup removes its own entry
    /// (the same arrangement as the shell's layout-save timer).
    static POLL_TIMERS: std::cell::RefCell<Vec<(i32, Closure<dyn FnMut()>)>> =
        std::cell::RefCell::new(Vec::new());
}

fn trail_entry(entry: &TranscriptEntryView) -> AnyView {
    let (label, class) = match entry.kind.as_str() {
        "instruction" => ("Instruction", "wit-step wit-step-instruction"),
        "tool_call" => ("Act", "wit-step wit-step-act"),
        "tool_result" => ("Result", "wit-step wit-step-result"),
        "tool_error" => ("Refused", "wit-step wit-step-error"),
        "gate" => ("Gate", "wit-step wit-step-gate"),
        "approval_request" => ("Approval requested", "wit-step wit-step-gate"),
        "approval_decision" => ("Decision", "wit-step wit-step-gate"),
        "steering" => ("Steering", "wit-step wit-step-steer"),
        "result" => ("Outcome", "wit-step wit-step-outcome"),
        "error" => ("Failed", "wit-step wit-step-error"),
        _ => ("Note", "wit-step"),
    };
    let text = if entry.kind == "tool_call" || entry.kind == "tool_result" {
        truncate(&entry.text, 600)
    } else {
        entry.text.clone()
    };
    view! {
        <div class=class>
            <div class="wit-step-head">
                <span class="wit-step-label">{label}</span>
                <span class="muted">{fmt_time(entry.at)}</span>
            </div>
            <div class="wit-step-text mono">{text}</div>
        </div>
    }
    .into_any()
}

/// The display name for an agent id: the label of the
/// credential it holds, or a shortened id when no credential
/// matches (revoked-and-removed, or another holder kind).
fn agent_label(creds: &[AgentCredentialView], agent_id: &str) -> String {
    creds
        .iter()
        .find(|c| c.holder_id == agent_id)
        .map(|c| c.label.clone())
        .unwrap_or_else(|| format!("agent {}", short_id(agent_id)))
}

/// A trail entry with the agent's cursor on it (brief
/// section 3): the visible marker of where the agent is
/// right now, riding the latest step of a live session.
fn trail_entry_cursor(entry: &TranscriptEntryView, agent_label: &str) -> AnyView {
    let entry_view = trail_entry(entry);
    let label = format!("{agent_label} is here");
    view! {
        <div>
            {entry_view}
            <div class="wit-cursor">
                <span class="wit-cursor-flag">{label}</span>
            </div>
        </div>
    }
    .into_any()
}

/// The per-member cursor preference (brief default: cursor
/// on, mutable per member). Stored per browser profile.
fn cursor_muted_stored() -> bool {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item("intendant.cursorMuted").ok().flatten())
        .map(|v| v == "1")
        .unwrap_or(false)
}

fn store_cursor_muted(muted: bool) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item("intendant.cursorMuted", if muted { "1" } else { "0" });
    }
}

#[component]
pub fn SessionPane(session_id: String, nav: Nav) -> impl IntoView {
    let session = session();
    let (detail, set_detail) = signal(Option::<AgentSessionView>::None);
    let (approvals, set_approvals) = signal(Vec::<ApprovalRequestView>::new());
    let (error, set_error) = signal(Option::<String>::None);
    let (steer_text, set_steer_text) = signal(String::new());
    let (creds, set_creds) = signal(Vec::<AgentCredentialView>::new());
    let (cursor_muted, set_cursor_muted) = signal(cursor_muted_stored());
    let (personas, set_personas) = signal(Vec::<PersonaView>::new());
    let (routines_list, set_routines_list) = signal(Vec::<RoutineView>::new());
    let (replay, set_replay) = signal(Option::<usize>::None);

    let alive = Arc::new(AtomicBool::new(true));
    let settled = Arc::new(AtomicBool::new(false));

    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        let settled = settled.clone();
        let session_id = session_id.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            let settled = settled.clone();
            let session_id = session_id.clone();
            spawn_local(async move {
                let outcome: Result<(), api::ApiError> = async {
                    let view = api::get_agent_session(&session, &session_id).await?;
                    let pending = api::list_approvals(&session).await?;
                    let creds_list = api::list_agent_credentials(&session).await?;
                    if let Ok(p) = api::list_personas(&session).await {
                        set_personas.set(p.personas);
                    }
                    if let Ok(r) = api::list_routines(&session).await {
                        set_routines_list.set(r.routines);
                    }
                    if !is_live(&view.state) {
                        settled.store(true, Ordering::Relaxed);
                    }
                    set_approvals.set(
                        pending
                            .approvals
                            .into_iter()
                            .filter(|a| a.session_id == view.id)
                            .collect(),
                    );
                    set_creds.set(creds_list.credentials);
                    set_detail.set(Some(view));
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
        Effect::new(move |_| load());
    }
    // Poll while the session is live: the trail is the product,
    // and a parked or running session changes under the watcher.
    {
        let alive = alive.clone();
        let alive_cleanup = alive.clone();
        let settled = settled.clone();
        let load = load.clone();
        let window = web_sys::window().expect("window");
        let cb = Closure::wrap(Box::new(move || {
            if alive.load(Ordering::Relaxed) && !settled.load(Ordering::Relaxed) {
                load();
            }
        }) as Box<dyn FnMut()>);
        let handle = window
            .set_interval_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                3000,
            )
            .expect("interval");
        POLL_TIMERS.with(|timers| timers.borrow_mut().push((handle, cb)));
        on_cleanup(move || {
            alive_cleanup.store(false, Ordering::Relaxed);
            if let Some(w) = web_sys::window() {
                w.clear_interval_with_handle(handle);
            }
            POLL_TIMERS.with(|timers| {
                timers.borrow_mut().retain(|(h, _)| *h != handle);
            });
        });
    }

    let act: Arc<dyn Fn(std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), api::ApiError>>>>) + Send + Sync> = {
        let load = load.clone();
        Arc::new(move |fut| {
            let load = load.clone();
            spawn_local(async move {
                match fut.await {
                    Ok(()) => load(),
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };

    let nav_open = nav.clone();
    let session_id_for_actions = session_id.clone();
    view! {
        <div class="surface wit">
            {move || {
                error
                    .get()
                    .map(|e| {
                        view! { <p class="wit-error">{e}</p> }
                    })
            }}
            {move || {
                let Some(view) = detail.get() else {
                    return view! { <p class="muted">"Loading the session…"</p> }.into_any();
                };
                let live = is_live(&view.state);
                let act = act.clone();
                let session = session.clone();
                let nav_open = nav_open.clone();
                let act_card = act.clone();
                let session_card = session.clone();
                let nav_card = nav_open.clone();
                let act_side = act.clone();
                let session_side = session.clone();
                let sid = session_id_for_actions.clone();
                let sid_steer = sid.clone();
                let sid_stop = sid.clone();
                let plan_total = view.plan.len();
                let replay_at = replay.get();
                let visible = replay_at.unwrap_or(view.transcript.len());
                let plan_done = match replay_at {
                    Some(k) => view
                        .transcript
                        .iter()
                        .take(k)
                        .filter(|e| e.kind == "tool_call")
                        .count(),
                    None => view.plan_cursor,
                };
                let agent_name = agent_label(&creds.get_untracked(), &view.agent_id);
                let origin_line = if let Some(rid) = &view.routine_id {
                    let name = routines_list
                        .get_untracked()
                        .iter()
                        .find(|r| &r.id == rid)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| "a routine".to_string());
                    format!("Started by the routine {name}.")
                } else if view.task_id.is_some() {
                    "Invoked for a task assignment.".to_string()
                } else {
                    "Invoked directly by a member.".to_string()
                };
                let persona_line = match &view.persona_id {
                    Some(pid) => {
                        let name = personas
                            .get_untracked()
                            .iter()
                            .find(|p| &p.id == pid)
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| "a persona".to_string());
                        format!("Persona cap: {name}.")
                    }
                    None => "No persona cap.".to_string(),
                };
                let (writes, reads) = view.effective_scope.values().fold(
                    (0usize, 0usize),
                    |(w, r), v| {
                        if v == "Write" {
                            (w + 1, r)
                        } else if v == "Read" {
                            (w, r + 1)
                        } else {
                            (w, r)
                        }
                    },
                );
                let boundary_line = format!(
                    "{persona_line} Effective scope at invocation: write on {writes} surfaces, read on {reads}."
                );
                let decisions: Vec<String> = view
                    .transcript
                    .iter()
                    .filter(|e| {
                        matches!(
                            e.kind.as_str(),
                            "gate" | "approval_request" | "approval_decision" | "steering"
                        )
                    })
                    .map(|e| format!("{} · {}", fmt_time(e.at), truncate(&e.text, 160)))
                    .collect();
                view! {
                    <div class="wit-session-head">
                        <h2>{truncate(&first_line(&view.instruction), 90)}</h2>
                        <StateChip state=view.state.clone() />
                        <button
                            type="button"
                            on:click=move |_| {
                                let next = !cursor_muted.get_untracked();
                                set_cursor_muted.set(next);
                                store_cursor_muted(next);
                            }
                        >
                            {move || {
                                if cursor_muted.get() { "Show cursor" } else { "Hide cursor" }
                            }}
                        </button>
                    </div>
                    <p class="muted">
                        {format!(
                            "Runner: {} · invoked {} · agent {}",
                            view.runner.clone(),
                            fmt_time(view.created_at),
                            agent_name.clone(),
                        )}
                    </p>
                    {(!live)
                        .then(|| {
                            let total = view.transcript.len();
                            view! {
                                <div class="wit-replay-bar">
                                    {move || match replay.get() {
                                        None => {
                                            view! {
                                                <button
                                                    type="button"
                                                    on:click=move |_| set_replay.set(Some(1))
                                                >
                                                    "Replay"
                                                </button>
                                                <span class="muted">
                                                    "Step through this session as it happened."
                                                </span>
                                            }
                                                .into_any()
                                        }
                                        Some(k) => {
                                            view! {
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        set_replay
                                                            .set(Some(k.saturating_sub(1).max(1)))
                                                    }
                                                >
                                                    "← Prev"
                                                </button>
                                                <span class="muted">
                                                    {format!("Step {k} of {total}")}
                                                </span>
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        set_replay.set(Some((k + 1).min(total)))
                                                    }
                                                >
                                                    "Next →"
                                                </button>
                                                <button
                                                    type="button"
                                                    on:click=move |_| set_replay.set(None)
                                                >
                                                    "Exit replay"
                                                </button>
                                            }
                                                .into_any()
                                        }
                                    }}
                                </div>
                            }
                        })}
                    <div class="wit-session-grid">
                        <div class="wit-trail">
                            {view
                                .transcript
                                .iter()
                                .enumerate()
                                .filter_map(|(i, e)| {
                                    if i >= visible {
                                        return None;
                                    }
                                    let is_last = i + 1 == view.transcript.len();
                                    let v = if is_last && live && !cursor_muted.get() {
                                        trail_entry_cursor(e, &agent_name)
                                    } else {
                                        trail_entry(e)
                                    };
                                    Some(v)
                                })
                                .collect_view()}
                            {move || {
                                approvals
                                    .get()
                                    .into_iter()
                                    .next()
                                    .map(|approval| {
                                        let act = act_card.clone();
                                        let session = session_card.clone();
                                        let nav_open = nav_card.clone();
                                        view! {
                                            <ApprovalCard
                                                approval=approval
                                                on_decide=Callback::new(move |(id, approve): (
                                                    String,
                                                    bool,
                                                )| {
                                                    let session = session.clone();
                                                    let act = act.clone();
                                                    act(Box::pin(async move {
                                                        api::decide_approval(&session, &id, approve)
                                                            .await?;
                                                        Ok(())
                                                    }));
                                                })
                                                on_open=Callback::new(move |sid: String| {
                                                    (nav_open.open)(
                                                        PaneState::with_arg("session", &sid),
                                                    );
                                                })
                                            />
                                        }
                                    })
                            }}
                        </div>
                        <div class="wit-side">
                            <h3>"Plan"</h3>
                            <p class="muted">
                                {format!("{plan_done} of {plan_total} acts applied")}
                            </p>
                            <div class="wit-plan">
                                {view
                                    .plan
                                    .iter()
                                    .enumerate()
                                    .map(|(i, call)| {
                                        let mark = if i < plan_done {
                                            "wit-plan-done"
                                        } else if i == plan_done && live {
                                            "wit-plan-current"
                                        } else {
                                            "wit-plan-pending"
                                        };
                                        view! {
                                            <div class=format!("wit-plan-row {mark}")>
                                                <span class="mono">{call.method.clone()}</span>
                                            </div>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                            <h3>"Why"</h3>
                            <p>{origin_line}</p>
                            <p class="muted">{boundary_line}</p>
                            {(!decisions.is_empty())
                                .then(|| {
                                    view! {
                                        <div class="wit-why">
                                            {decisions
                                                .iter()
                                                .map(|d| {
                                                    view! { <p class="wit-why-line">{d.clone()}</p> }
                                                })
                                                .collect_view()}
                                        </div>
                                    }
                                })}
                            {(!view.changed_items.is_empty())
                                .then(|| {
                                    view! {
                                        <>
                                            <h3>"Changed items"</h3>
                                            <div class="wit-list">
                                                {view
                                                    .changed_items
                                                    .iter()
                                                    .map(|id| {
                                                        view! {
                                                            <div class="wit-row">
                                                                <span class="mono">{short_id(id)}</span>
                                                            </div>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </div>
                                        </>
                                    }
                                })}
                            {view
                                .result_summary
                                .clone()
                                .map(|summary| {
                                    view! {
                                        <>
                                            <h3>"Result"</h3>
                                            <p>{summary}</p>
                                        </>
                                    }
                                })}
                            {view
                                .failure
                                .clone()
                                .map(|failure| {
                                    view! {
                                        <>
                                            <h3>"Failure"</h3>
                                            <p class="wit-error">{failure}</p>
                                        </>
                                    }
                                })}
                            {live
                                .then(|| {
                                    let act_steer = act_side.clone();
                                    let session_steer = session_side.clone();
                                    let act_stop = act_side.clone();
                                    let session_stop = session_side.clone();
                                    view! {
                                        <>
                                            <h3>"Steer"</h3>
                                            <p class="muted">
                                                "A steering message joins the trail; it does not change the fixed plan."
                                            </p>
                                            <div class="wit-form">
                                                <textarea
                                                    rows="3"
                                                    prop:value=move || steer_text.get()
                                                    on:input=move |ev| {
                                                        set_steer_text.set(event_target_value(&ev))
                                                    }
                                                    placeholder="Message the session…"
                                                />
                                                <button
                                                    class="cmp-btn-secondary"
                                                    on:click=move |_| {
                                                        let session = session_steer.clone();
                                                        let act = act_steer.clone();
                                                        let sid = sid_steer.clone();
                                                        let text = steer_text.get_untracked();
                                                        act(Box::pin(async move {
                                                            api::steer_agent_session(
                                                                    &session,
                                                                    &sid,
                                                                    &text,
                                                                )
                                                                .await?;
                                                            set_steer_text.set(String::new());
                                                            Ok(())
                                                        }));
                                                    }
                                                >
                                                    "Send steering"
                                                </button>
                                                <button
                                                    class="cmp-btn-secondary"
                                                    on:click=move |_| {
                                                        let session = session_stop.clone();
                                                        let act = act_stop.clone();
                                                        let sid = sid_stop.clone();
                                                        act(Box::pin(async move {
                                                            api::stop_agent_session(&session, &sid)
                                                                .await?;
                                                            Ok(())
                                                        }));
                                                    }
                                                >
                                                    "Stop session"
                                                </button>
                                            </div>
                                        </>
                                    }
                                })}
                        </div>
                    </div>
                }
                    .into_any()
            }}
        </div>
    }
}

/* ------------------------------------------------ approvals pane */

#[component]
pub fn ApprovalsPane(initial_arg: Option<String>, nav: Nav) -> impl IntoView {
    let session = session();
    let page: &'static str = match initial_arg.as_deref() {
        Some("standing") => "standing",
        Some("history") => "history",
        _ => "pending",
    };
    let scroll_target = initial_arg
        .filter(|a| a != "pending" && a != "standing" && a != "history");
    let (approvals, set_approvals) = signal(Vec::<ApprovalRequestView>::new());
    let (loaded, set_loaded) = signal(false);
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
                match api::list_approvals(&session).await {
                    Ok(list) => {
                        set_approvals.set(list.approvals);
                        set_loaded.set(true);
                    }
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };
    {
        let load = load.clone();
        Effect::new(move |_| load());
    }

    // The Standing and History pages. Standing grants
    // are gathered from their current homes — per agent
    // and per routine — and history is read back from
    // session transcripts, where every decision was
    // witnessed (there is no decided-approvals list).
    let (standing_rows, set_standing_rows) =
        signal(Vec::<(String, String, String, String, i64)>::new());
    let (history_rows, set_history_rows) =
        signal(Vec::<(String, String, String)>::new());
    let load_pages: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            if !alive.load(Ordering::Relaxed) {
                return;
            }
            let session = session.clone();
            let alive = alive.clone();
            spawn_local(async move {
                if page == "standing" {
                    let mut rows = Vec::new();
                    if let Ok(creds) = api::list_agent_credentials(&session).await {
                        for cred in &creds.credentials {
                            if let Ok(list) =
                                api::list_agent_standing(&session, &cred.id).await
                            {
                                for s in list
                                    .standing_approvals
                                    .iter()
                                    .filter(|s| s.revoked_at.is_none())
                                {
                                    rows.push((
                                        cred.label.clone(),
                                        "agent".to_string(),
                                        s.id.clone(),
                                        s.gate_label.clone(),
                                        s.expires_at,
                                    ));
                                }
                            }
                        }
                    }
                    if let Ok(routines) = api::list_routines(&session).await {
                        for routine in &routines.routines {
                            if let Ok(list) =
                                api::list_routine_standing(&session, &routine.id).await
                            {
                                for s in list
                                    .standing_approvals
                                    .iter()
                                    .filter(|s| s.revoked_at.is_none())
                                {
                                    rows.push((
                                        routine.name.clone(),
                                        "routine".to_string(),
                                        s.id.clone(),
                                        s.gate_label.clone(),
                                        s.expires_at,
                                    ));
                                }
                            }
                        }
                    }
                    if alive.load(Ordering::Relaxed) {
                        set_standing_rows.set(rows);
                    }
                } else if page == "history" {
                    let mut rows = Vec::new();
                    if let Ok(sessions) = api::list_agent_sessions(&session).await {
                        for s in &sessions.sessions {
                            let mut last_request = String::new();
                            for entry in &s.transcript {
                                if entry.kind == "approval_request" {
                                    last_request = entry.text.clone();
                                } else if entry.kind == "approval_decision" {
                                    rows.push((
                                        s.id.clone(),
                                        last_request.clone(),
                                        entry.text.clone(),
                                    ));
                                }
                            }
                        }
                    }
                    if alive.load(Ordering::Relaxed) {
                        set_history_rows.set(rows);
                    }
                }
            });
        })
    };
    {
        let load_pages = load_pages.clone();
        Effect::new(move |_| load_pages());
    }
    {
        let target = scroll_target.clone();
        Effect::new(move |_| {
            let _ = approvals.get();
            if let Some(id) = &target {
                scroll_to_element(&format!("approval-{id}"));
            }
        });
    }

    let nav_open = nav.clone();
    let session_pages = session.clone();
    let nav_history = nav_open.clone();
    let page_title = match page {
        "standing" => "Standing approvals",
        "history" => "Approval history",
        _ => "Approvals",
    };
    let page_note = match page {
        "standing" => {
            "Gate classes a member has pre-approved, gathered from the agents and routines that hold them. Revoking here takes the cover away everywhere."
        }
        "history" => {
            "Every decision, read back from the session transcripts that witnessed it."
        }
        _ => {
            "Gated actions wait here for a member's decision. A decline is final for that action in that session — the agent will not ask again."
        }
    };
    view! {
        <div class="surface wit">
            <h2>{page_title}</h2>
            <p class="muted">{page_note}</p>
            {move || {
                error
                    .get()
                    .map(|e| {
                        view! { <p class="wit-error">{e}</p> }
                    })
            }}
            <div class="wit-list" class:is-hidden=move || page != "pending">
                {move || {
                    let rows = approvals.get();
                    if rows.is_empty() {
                        return view! {
                            <p class="pane-empty">
                                {if loaded.get() {
                                    "Nothing needs you."
                                } else {
                                    "Loading…"
                                }}
                            </p>
                        }
                            .into_any();
                    }
                    let load = load.clone();
                    let session = session.clone();
                    let nav_open = nav_open.clone();
                    rows.into_iter()
                        .map(|approval| {
                            let load = load.clone();
                            let session = session.clone();
                            let nav_open = nav_open.clone();
                            let card_id = approval.id.clone();
                            view! {
                                <div id=format!("approval-{card_id}")>
                                <ApprovalCard
                                    approval=approval
                                    on_decide=Callback::new(move |(id, approve): (
                                        String,
                                        bool,
                                    )| {
                                        let session = session.clone();
                                        let load = load.clone();
                                        spawn_local(async move {
                                            match api::decide_approval(&session, &id, approve)
                                                .await
                                            {
                                                Ok(_) => load(),
                                                Err(e) => set_error.set(Some(e.message)),
                                            }
                                        });
                                    })
                                    on_open=Callback::new(move |sid: String| {
                                        (nav_open.open)(PaneState::with_arg("session", &sid));
                                    })
                                />
                                </div>
                            }
                        })
                        .collect_view()
                        .into_any()
                }}
            </div>
            {move || {
                (page == "standing").then(|| {
                    let rows = standing_rows.get();
                    view! {
                        <div class="wit-list">
                            {if rows.is_empty() {
                                view! {
                                    <p class="pane-empty">"No standing approvals in force."</p>
                                }
                                    .into_any()
                            } else {
                                rows.into_iter()
                                    .map(|(holder, kind, id, gate_label, expires_at)| {
                                        let load_pages = load_pages.clone();
                                        let session = session_pages.clone();
                                        let kind_revoke = kind.clone();
                                        let id_revoke = id.clone();
                                        view! {
                                            <div class="standing-row">
                                                <span class="standing-main">
                                                    <span class="standing-gate">{gate_label}</span>
                                                    <span class="muted">
                                                        {format!(
                                                            "{holder} · {kind} · until {}",
                                                            fmt_time(expires_at),
                                                        )}
                                                    </span>
                                                </span>
                                                <button
                                                    class="nav"
                                                    on:click=move |_| {
                                                        let session = session.clone();
                                                        let load_pages = load_pages.clone();
                                                        let id = id_revoke.clone();
                                                        let kind = kind_revoke.clone();
                                                        spawn_local(async move {
                                                            let _ = if kind == "agent" {
                                                                api::revoke_agent_standing(&session, &id)
                                                                    .await
                                                                    .map(|_| ())
                                                            } else {
                                                                api::revoke_routine_standing(&session, &id)
                                                                    .await
                                                                    .map(|_| ())
                                                            };
                                                            load_pages();
                                                        });
                                                    }
                                                >
                                                    "Revoke"
                                                </button>
                                            </div>
                                        }
                                    })
                                    .collect_view()
                                    .into_any()
                            }}
                        </div>
                    }
                })
            }}
            {move || {
                (page == "history").then(|| {
                    let rows = history_rows.get();
                    let nav_open = nav_history.clone();
                    view! {
                        <div class="wit-list">
                            {if rows.is_empty() {
                                view! {
                                    <p class="pane-empty">"No decisions recorded yet."</p>
                                }
                                    .into_any()
                            } else {
                                rows.into_iter()
                                    .map(|(sid, request, decision)| {
                                        let nav_open = nav_open.clone();
                                        let sid_open = sid.clone();
                                        view! {
                                            <div class="standing-row">
                                                <span class="standing-main">
                                                    <span class="standing-gate">{decision}</span>
                                                    <span class="muted">{request}</span>
                                                </span>
                                                <button
                                                    class="nav"
                                                    on:click=move |_| {
                                                        (nav_open.open)(
                                                            PaneState::with_arg("session", &sid_open),
                                                        )
                                                    }
                                                >
                                                    "Open session"
                                                </button>
                                            </div>
                                        }
                                    })
                                    .collect_view()
                                    .into_any()
                            }}
                        </div>
                    }
                })
            }}
        </div>
    }
}

/* ------------------------------------------------ live floor */

fn trigger_summary(trigger: &TriggerView) -> String {
    match trigger.kind.as_str() {
        "schedule" => {
            let every = trigger
                .interval_millis
                .map(|ms| {
                    if ms >= 3_600_000 && ms % 3_600_000 == 0 {
                        format!("every {}h", ms / 3_600_000)
                    } else if ms >= 60_000 && ms % 60_000 == 0 {
                        format!("every {}m", ms / 60_000)
                    } else {
                        format!("every {}s", ms / 1000)
                    }
                })
                .unwrap_or_else(|| "on an interval".to_string());
            match trigger.next_run_at {
                Some(at) => format!("{every} · next {}", fmt_time(at)),
                None => every,
            }
        }
        "event" => match &trigger.event_kind {
            Some(kind) => format!("when {kind} happens"),
            None => "when something happens".to_string(),
        },
        _ => "runs when started".to_string(),
    }
}

fn floor_session_row(
    view: AgentSessionView,
    nav_open: &Arc<dyn Fn(PaneState) + Send + Sync>,
    sub: String,
    who: String,
) -> AnyView {
    let nav_open = nav_open.clone();
    let sid = view.id.clone();
    let title = first_line(&view.instruction);
    let plan_line = if view.plan.is_empty() {
        format!("{who} · prose only")
    } else {
        format!("{who} · {} of {} acts applied", view.plan_cursor, view.plan.len())
    };
    view! {
        <button
            type="button"
            class="wit-row"
            on:click=move |_| nav_open(PaneState::with_arg("session", &sid))
        >
            <span class="wit-row-main">
                <span class="wit-row-title">{title}</span>
                <span class="wit-row-sub">{sub}</span>
                <span class="wit-row-sub">{plan_line}</span>
            </span>
            <StateChip state=view.state.clone() />
        </button>
    }
    .into_any()
}

/// The live floor (brief section 2): the workspace's agent
/// work at a glance, in four zones — what needs a person,
/// what is working now, what just finished, and the standing
/// work that will run on its own. Everything on it opens the
/// session view. It refreshes itself every five seconds
/// while mounted.
#[component]
pub fn FloorPane(initial_arg: Option<String>, nav: Nav) -> impl IntoView {
    let session = session();
    let (approvals, set_approvals) = signal(Vec::<ApprovalRequestView>::new());
    let (sessions, set_sessions) = signal(Vec::<AgentSessionView>::new());
    let (routines, set_routines) = signal(Vec::<RoutineView>::new());
    let (runs, set_runs) = signal(Vec::<RoutineRunView>::new());
    let (creds, set_creds) = signal(Vec::<AgentCredentialView>::new());
    let (error, set_error) = signal(Option::<String>::None);
    let focus = initial_arg.unwrap_or_else(|| "all".to_string());
    let alive = Arc::new(AtomicBool::new(true));

    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            let session = session.clone();
            let alive = alive.clone();
            spawn_local(async move {
                let got_c = api::list_agent_credentials(&session).await;
                let got_a = api::list_approvals(&session).await;
                let got_s = api::list_agent_sessions(&session).await;
                let got_r = api::list_routines(&session).await;
                if !alive.load(Ordering::Relaxed) {
                    return;
                }
                match (got_a, got_s, got_r) {
                    (Ok(a), Ok(s), Ok(r)) => {
                        set_error.set(None);
                        if let Ok(c) = got_c {
                            set_creds.set(c.credentials);
                        }
                        set_approvals.set(a.approvals);
                        set_sessions.set(s.sessions);
                        let mut latest: Vec<RoutineRunView> = Vec::new();
                        for routine in &r.routines {
                            if let Ok(rr) = api::list_routine_runs(&session, &routine.id).await {
                                if let Some(run) =
                                    rr.runs.into_iter().max_by_key(|x| x.started_at)
                                {
                                    latest.push(run);
                                }
                            }
                        }
                        if !alive.load(Ordering::Relaxed) {
                            return;
                        }
                        set_routines.set(r.routines);
                        set_runs.set(latest);
                    }
                    _ => set_error.set(Some(
                        "The floor could not be loaded; it will retry.".to_string(),
                    )),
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
    {
        let alive = alive.clone();
        let alive_cleanup = alive.clone();
        let load = load.clone();
        let window = web_sys::window().expect("window");
        let cb = Closure::wrap(Box::new(move || {
            if alive.load(Ordering::Relaxed) {
                load();
            }
        }) as Box<dyn FnMut()>);
        let handle = window
            .set_interval_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                5000,
            )
            .expect("interval");
        POLL_TIMERS.with(|timers| timers.borrow_mut().push((handle, cb)));
        on_cleanup(move || {
            alive_cleanup.store(false, Ordering::Relaxed);
            if let Some(w) = web_sys::window() {
                w.clear_interval_with_handle(handle);
            }
            POLL_TIMERS.with(|timers| {
                timers.borrow_mut().retain(|(h, _)| *h != handle);
            });
        });
    }

    let act = load.clone();
    let nav_open = nav.open.clone();
    let focus_needs = focus.clone();
    let focus_working = focus.clone();
    let focus_finished = focus.clone();
    let focus_standing = focus.clone();
    let focus_kpi = focus.clone();
    let nav_kpi = nav_open.clone();

    view! {
        <div class="surface wit">
            <h2>"Live floor"</h2>
            <p class="wit-note">
                "Agent work you can watch as it happens. Anything here opens the session behind it."
            </p>
            {move || {
                error
                    .get()
                    .map(|e| {
                        view! { <p class="wit-error">{e}</p> }
                            .into_any()
                    })
            }}
            {(focus_kpi == "all").then(move || {
                view! {
                    <div class="kpi-row">
                        {move || {
                            let now = js_sys::Date::now() as i64;
                            let needs = approvals.get();
                            let needs_n = needs.len();
                            let needs_chip = needs
                                .iter()
                                .map(|a| a.created_at)
                                .min()
                                .map(|oldest| {
                                    let mins = (now - oldest).max(0) / 60_000;
                                    if mins >= 60 {
                                        format!("oldest waiting {}h {}m", mins / 60, mins % 60)
                                    } else {
                                        format!("oldest waiting {mins}m")
                                    }
                                })
                                .unwrap_or_else(|| "nothing waiting".to_string());
                            let all_sessions = sessions.get();
                            let working_n = all_sessions
                                .iter()
                                .filter(|s| is_live(&s.state))
                                .count();
                            let parked_n = all_sessions
                                .iter()
                                .filter(|s| s.state == "AwaitingApproval")
                                .count();
                            let week_ago = now - 7 * 86_400_000;
                            let finished_n = all_sessions
                                .iter()
                                .filter(|s| s.state == "Completed")
                                .count();
                            let finished_week = all_sessions
                                .iter()
                                .filter(|s| {
                                    s.state == "Completed" && s.created_at >= week_ago
                                })
                                .count();
                            let all_routines = routines.get();
                            let standing_n = all_routines.iter().filter(|r| r.enabled).count();
                            let nav_needs = nav_kpi.clone();
                            let nav_working = nav_kpi.clone();
                            let nav_finished = nav_kpi.clone();
                            let nav_standing = nav_kpi.clone();
                            view! {
                                <>
                                    <button
                                        type="button"
                                        class="kpi-card"
                                        on:click=move |_| {
                                            nav_needs(PaneState::surface("approvals"))
                                        }
                                    >
                                        <span class="kpi-label">"Needs you"</span>
                                        <span class="kpi-num">{needs_n}</span>
                                        <span class="kpi-chip">{needs_chip}</span>
                                    </button>
                                    <button
                                        type="button"
                                        class="kpi-card"
                                        on:click=move |_| {
                                            nav_working(
                                                PaneState::with_arg("agents", "sessions"),
                                            )
                                        }
                                    >
                                        <span class="kpi-label">"Working now"</span>
                                        <span class="kpi-num">{working_n}</span>
                                        <span class="kpi-chip">
                                            {format!("{parked_n} parked at a gate")}
                                        </span>
                                    </button>
                                    <button
                                        type="button"
                                        class="kpi-card"
                                        on:click=move |_| {
                                            nav_finished(
                                                PaneState::with_arg("agents", "sessions"),
                                            )
                                        }
                                    >
                                        <span class="kpi-label">"Just finished"</span>
                                        <span class="kpi-num">{finished_n}</span>
                                        <span class="kpi-chip kpi-chip-up">
                                            {format!("+{finished_week} this week")}
                                        </span>
                                    </button>
                                    <button
                                        type="button"
                                        class="kpi-card"
                                        on:click=move |_| {
                                            nav_standing(PaneState::surface("routines"))
                                        }
                                    >
                                        <span class="kpi-label">"Standing work"</span>
                                        <span class="kpi-num">{standing_n}</span>
                                        <span class="kpi-chip">
                                            {format!("of {} routines", all_routines.len())}
                                        </span>
                                    </button>
                                </>
                            }
                        }}
                    </div>
                }
            })}
            <div class="wit-zones">
                {(focus_needs == "all" || focus_needs == "needs")
                    .then(|| {
                        let act = act.clone();
                        let session = session.clone();
                        let nav_open = nav_open.clone();
                        view! {
                            <section class="wit-zone">
                                <h3>"Needs you"</h3>
                                {move || {
                                    let items = approvals.get();
                                    if items.is_empty() {
                                        view! {
                                            <p class="wit-empty">
                                                "Nothing needs you. Gated work will wait here for a decision."
                                            </p>
                                        }
                                            .into_any()
                                    } else {
                                        items
                                            .into_iter()
                                            .map(|approval| {
                                                let load = act.clone();
                                                let session = session.clone();
                                                let nav_open = nav_open.clone();
                                                view! {
                                                    <ApprovalCard
                                                        approval=approval
                                                        on_decide=Callback::new(move |(id, approve): (
                                                            String,
                                                            bool,
                                                        )| {
                                                            let session = session.clone();
                                                            let load = load.clone();
                                                            spawn_local(async move {
                                                                match api::decide_approval(
                                                                    &session, &id, approve,
                                                                )
                                                                .await
                                                                {
                                                                    Ok(_) => load(),
                                                                    Err(e) => set_error
                                                                        .set(Some(e.message)),
                                                                }
                                                            });
                                                        })
                                                        on_open=Callback::new(move |sid: String| {
                                                            nav_open(
                                                                PaneState::with_arg("session", &sid),
                                                            );
                                                        })
                                                    />
                                                }
                                                    .into_any()
                                            })
                                            .collect::<Vec<_>>()
                                            .into_any()
                                    }
                                }}
                            </section>
                        }
                            .into_any()
                    })}
                {(focus_working == "all" || focus_working == "working")
                    .then(|| {
                        let nav_open = nav_open.clone();
                        view! {
                            <section class="wit-zone">
                                <h3>"Working now"</h3>
                                {move || {
                                    let items: Vec<_> = sessions
                                        .get()
                                        .into_iter()
                                        .filter(|s| is_live(&s.state))
                                        .collect();
                                    if items.is_empty() {
                                        view! {
                                            <p class="wit-empty">
                                                "No agents are working right now."
                                            </p>
                                        }
                                            .into_any()
                                    } else {
                                        items
                                            .into_iter()
                                            .map(|s| {
                                                let sub = s
                                                    .transcript
                                                    .last()
                                                    .map(|e| {
                                                        truncate(
                                                            &format!("{}: {}", e.kind, e.text),
                                                            120,
                                                        )
                                                    })
                                                    .unwrap_or_default();
                                                let who = agent_label(
                                                    &creds.get_untracked(),
                                                    &s.agent_id,
                                                );
                                                floor_session_row(s, &nav_open, sub, who)
                                            })
                                            .collect::<Vec<_>>()
                                            .into_any()
                                    }
                                }}
                            </section>
                        }
                            .into_any()
                    })}
                {(focus_finished == "all" || focus_finished == "finished")
                    .then(|| {
                        let nav_open = nav_open.clone();
                        view! {
                            <section class="wit-zone">
                                <h3>"Just finished"</h3>
                                {move || {
                                    let mut items: Vec<_> = sessions
                                        .get()
                                        .into_iter()
                                        .filter(|s| !is_live(&s.state))
                                        .collect();
                                    items
                                        .sort_by_key(|s| {
                                            std::cmp::Reverse(s.ended_at.unwrap_or(s.created_at))
                                        });
                                    items.truncate(8);
                                    if items.is_empty() {
                                        view! {
                                            <p class="wit-empty">
                                                "Nothing has finished yet."
                                            </p>
                                        }
                                            .into_any()
                                    } else {
                                        items
                                            .into_iter()
                                            .map(|s| {
                                                let sub = if let Some(f) = &s.failure {
                                                    truncate(&format!("failed: {f}"), 120)
                                                } else if let Some(r) = &s.result_summary {
                                                    truncate(r, 120)
                                                } else {
                                                    format!(
                                                        "finished {}",
                                                        fmt_time(
                                                            s.ended_at.unwrap_or(s.created_at),
                                                        ),
                                                    )
                                                };
                                                let who = agent_label(
                                                    &creds.get_untracked(),
                                                    &s.agent_id,
                                                );
                                                floor_session_row(s, &nav_open, sub, who)
                                            })
                                            .collect::<Vec<_>>()
                                            .into_any()
                                    }
                                }}
                            </section>
                        }
                            .into_any()
                    })}
                {(focus_standing == "all" || focus_standing == "standing")
                    .then(|| {
                        let nav_open = nav_open.clone();
                        view! {
                            <section class="wit-zone">
                                <h3>"Standing work"</h3>
                                {move || {
                                    let items = routines.get();
                                    let all_runs = runs.get();
                                    if items.is_empty() {
                                        view! {
                                            <p class="wit-empty">
                                                "No routines yet. Standing work runs on its schedule under standing approvals."
                                            </p>
                                        }
                                            .into_any()
                                    } else {
                                        items
                                            .into_iter()
                                            .map(|routine| {
                                                let last = all_runs
                                                    .iter()
                                                    .find(|r| r.routine_id == routine.id);
                                                let sub = match last {
                                                    Some(run) => {
                                                        format!(
                                                            "{} · last run {} {}",
                                                            trigger_summary(&routine.trigger),
                                                            run.state,
                                                            fmt_time(run.started_at),
                                                        )
                                                    }
                                                    None => trigger_summary(&routine.trigger),
                                                };
                                                let chip = if routine.enabled {
                                                    ("Standing".to_string(), "wit-chip-ok".to_string())
                                                } else {
                                                    ("Paused".to_string(), "wit-chip-idle".to_string())
                                                };
                                                let name = routine.name.clone();
                                                let last_session = last
                                                    .and_then(|r| r.session_id.clone());
                                                let nav_open = nav_open.clone();
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="wit-row"
                                                        on:click=move |_| {
                                                            if let Some(sid) = &last_session {
                                                                nav_open(
                                                                    PaneState::with_arg("session", sid),
                                                                );
                                                            }
                                                        }
                                                    >
                                                        <span class="wit-row-main">
                                                            <span class="wit-row-title">{name}</span>
                                                            <span class="wit-row-sub">{sub}</span>
                                                        </span>
                                                        <span class=chip.1>{chip.0}</span>
                                                    </button>
                                                }
                                                    .into_any()
                                            })
                                            .collect::<Vec<_>>()
                                            .into_any()
                                    }
                                }}
                            </section>
                        }
                            .into_any()
                    })}
            </div>
        </div>
    }
}

/* ------------------------------------------------ routines */

/// The Routines surface (path item 16; creation flow per
/// brief section 5: name, then define, then content, then
/// boundaries). A routine is standing work: an instruction
/// an agent runs on a trigger, under a grant scope and
/// whatever standing approvals it has been given.
#[component]
pub fn RoutinesPane(initial_arg: Option<String>, nav: Nav) -> impl IntoView {
    let session = session();
    let (routines, set_routines) = signal(Vec::<RoutineView>::new());
    let (creds, set_creds) = signal(Vec::<AgentCredentialView>::new());
    let (personas, set_personas) = signal(Vec::<PersonaView>::new());
    let (runs, set_runs) = signal(Vec::<RoutineRunView>::new());
    let (standing, set_standing) = signal(Vec::<RoutineStandingApprovalView>::new());
    let (error, set_error) = signal(Option::<String>::None);
    let initial_selection = initial_arg.filter(|a| a != "new" && a != "all");
    let (selected, set_selected) = signal(initial_selection.clone());

    // Create form.
    let (name, set_name) = signal(String::new());
    let (agent_id, set_agent_id) = signal(String::new());
    let (persona_id, set_persona_id) = signal(String::new());
    let (instruction, set_instruction) = signal(String::new());
    let (trigger_kind, set_trigger_kind) = signal("schedule".to_string());
    let (interval_mins, set_interval_mins) = signal("60".to_string());
    let (event_kind, set_event_kind) = signal(String::new());
    let (condition, set_condition) = signal(String::new());
    let (scope_preset, set_scope_preset) = signal("Read and Write".to_string());
    // Standing grant form.
    let (gate, set_gate) = signal("send_mail".to_string());
    let (days, set_days) = signal("30".to_string());

    let alive = Arc::new(AtomicBool::new(true));
    on_cleanup({
        let alive = alive.clone();
        move || alive.store(false, Ordering::Relaxed)
    });

    let load: Arc<dyn Fn() + Send + Sync> = {
        let session = session.clone();
        let alive = alive.clone();
        Arc::new(move || {
            let session = session.clone();
            let alive = alive.clone();
            spawn_local(async move {
                let got_r = api::list_routines(&session).await;
                let got_c = api::list_agent_credentials(&session).await;
                let got_p = api::list_personas(&session).await;
                if !alive.load(Ordering::Relaxed) {
                    return;
                }
                if let Ok(c) = got_c {
                    set_creds.set(c.credentials);
                }
                if let Ok(p) = got_p {
                    set_personas.set(p.personas);
                }
                match got_r {
                    Ok(list) => {
                        set_error.set(None);
                        set_routines.set(list.routines);
                    }
                    Err(e) => {
                        set_error.set(Some(e.message));
                        return;
                    }
                }
                if let Some(rid) = selected.get_untracked() {
                    if let Ok(rr) = api::list_routine_runs(&session, &rid).await {
                        if alive.load(Ordering::Relaxed) {
                            set_runs.set(rr.runs);
                        }
                    }
                    if let Ok(sa) = api::list_routine_standing(&session, &rid).await {
                        if alive.load(Ordering::Relaxed) {
                            set_standing.set(sa.standing_approvals);
                        }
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
    let act: Arc<
        dyn Fn(
                std::pin::Pin<
                    Box<dyn std::future::Future<Output = Result<(), api::ApiError>>>,
                >,
            ) + Send
            + Sync,
    > = {
        let load = load.clone();
        Arc::new(move |fut| {
            let load = load.clone();
            spawn_local(async move {
                match fut.await {
                    Ok(()) => load(),
                    Err(e) => set_error.set(Some(e.message)),
                }
            });
        })
    };

    let act_create = act.clone();
    let session_create = session.clone();
    let act_list = act.clone();
    let session_list = session.clone();
    let nav_list = nav.clone();
    let act_detail = act.clone();
    let session_detail = session.clone();
    let nav_detail = nav.clone();
    let load_pick = load.clone();

    view! {
        <div class="surface wit">
            <h2>"Routines"</h2>
            <p class="muted">
                "Standing work: an agent runs the instruction on its trigger, inside the grant you set. Gated actions still wait unless a standing approval covers them."
            </p>
            {move || {
                error
                    .get()
                    .map(|e| {
                        view! { <p class="wit-error">{e}</p> }
                    })
            }}

            <h3>"New routine"</h3>
            <div class="row">
                <span class="muted">"Templates:"</span>
                <button
                    type="button"
                    on:click=move |_| {
                        set_name.set("Move deals after calls".to_string());
                        set_trigger_kind.set("event".to_string());
                        set_event_kind.set("call.ended".to_string());
                        set_condition.set("Was this a call with a customer?".to_string());
                        set_instruction.set(
                            "When a call ends, read its transcript and move the company's deal to the stage the call reached.\nDO call.transcript {\"call_id\": \"$event.object_id\"}\nDO crm.apply_call_outcome {\"call_id\": \"$event.object_id\"}"
                                .to_string(),
                        );
                    }
                >
                    "Move deals after calls"
                </button>
            </div>
            <div class="wit-form">
                <label>
                    "Name"
                    <input
                        type="text"
                        placeholder="e.g. Morning sweep"
                        prop:value=move || name.get()
                        on:input=move |ev| set_name.set(event_target_value(&ev))
                    />
                </label>
                <label>
                    "Agent"
                    <select
                        prop:value=move || agent_id.get()
                        on:change=move |ev| set_agent_id.set(event_target_value(&ev))
                    >
                        <option value="">"Choose an agent"</option>
                        {move || {
                            creds
                                .get()
                                .into_iter()
                                .map(|c| {
                                    view! {
                                        <option value=c.id.clone()>
                                            {format!("{} ({})", c.label, scope_summary(&c.scope))}
                                        </option>
                                    }
                                })
                                .collect_view()
                        }}
                    </select>
                </label>
                <label>
                    "Persona cap (optional)"
                    <select
                        prop:value=move || persona_id.get()
                        on:change=move |ev| set_persona_id.set(event_target_value(&ev))
                    >
                        <option value="">"No persona"</option>
                        {move || {
                            personas
                                .get()
                                .into_iter()
                                .map(|p| {
                                    view! { <option value=p.id.clone()>{p.name.clone()}</option> }
                                })
                                .collect_view()
                        }}
                    </select>
                </label>
                <label>
                    "Instruction"
                    <textarea
                        rows="4"
                        placeholder="What the agent should do each run. Lines of the form DO <method> <json> become planned acts."
                        prop:value=move || instruction.get()
                        on:input=move |ev| set_instruction.set(event_target_value(&ev))
                    />
                </label>
                <label>
                    "Trigger"
                    <select
                        prop:value=move || trigger_kind.get()
                        on:change=move |ev| set_trigger_kind.set(event_target_value(&ev))
                    >
                        <option value="schedule">"On a schedule"</option>
                        <option value="event">"On an event"</option>
                    </select>
                </label>
                {move || {
                    if trigger_kind.get() == "event" {
                        view! {
                            <label>
                                "Event kind"
                                <select
                                    prop:value=move || {
                                        let k = event_kind.get();
                                        if ["call.ended", "mail.received", "task.created"]
                                            .contains(&k.as_str())
                                        {
                                            k
                                        } else {
                                            String::new()
                                        }
                                    }
                                    on:change=move |ev| {
                                        set_event_kind.set(event_target_value(&ev))
                                    }
                                >
                                    <option value="">"Custom kind (type below)"</option>
                                    <option value="call.ended">"Call ended"</option>
                                    <option value="mail.received">"Mail received"</option>
                                    <option value="task.created">"Task created"</option>
                                </select>
                                <input
                                    type="text"
                                    placeholder="or a custom event kind, e.g. call.ended"
                                    prop:value=move || event_kind.get()
                                    on:input=move |ev| {
                                        set_event_kind.set(event_target_value(&ev))
                                    }
                                />
                            </label>
                            <label>
                                "Only run if (optional)"
                                <input
                                    type="text"
                                    placeholder="e.g. Was this a call with a customer?"
                                    prop:value=move || condition.get()
                                    on:input=move |ev| set_condition.set(event_target_value(&ev))
                                />
                            </label>
                        }
                            .into_any()
                    } else {
                        view! {
                            <label>
                                "Every (minutes)"
                                <input
                                    type="text"
                                    prop:value=move || interval_mins.get()
                                    on:input=move |ev| {
                                        set_interval_mins.set(event_target_value(&ev))
                                    }
                                />
                            </label>
                        }
                            .into_any()
                    }
                }}
                <label>
                    "Grant scope"
                    <select
                        prop:value=move || scope_preset.get()
                        on:change=move |ev| set_scope_preset.set(event_target_value(&ev))
                    >
                        {SCOPE_PRESETS
                            .iter()
                            .map(|p| view! { <option value=*p>{*p}</option> })
                            .collect_view()}
                    </select>
                </label>
                <button
                    type="button"
                    class="primary"
                    on:click=move |_| {
                        let session = session_create.clone();
                        let act = act_create.clone();
                        let name_v = name.get_untracked();
                        let cred_v = agent_id.get_untracked();
                        let persona_v = persona_id.get_untracked();
                        let instr_v = instruction.get_untracked();
                        let trigger_v = if trigger_kind.get_untracked() == "event" {
                            serde_json::json!({
                                "kind": "event",
                                "event_kind": event_kind.get_untracked(),
                            })
                        } else {
                            let mins: i64 = interval_mins
                                .get_untracked()
                                .parse()
                                .unwrap_or(60)
                                .max(1);
                            serde_json::json!({
                                "kind": "schedule",
                                "interval_millis": mins * 60_000,
                            })
                        };
                        let condition_v = condition.get_untracked();
                        let body = serde_json::json!({
                            "name": name_v,
                            "credential_id": cred_v,
                            "condition": if condition_v.trim().is_empty() {
                                serde_json::Value::Null
                            } else {
                                serde_json::Value::String(condition_v)
                            },
                            "persona_id": if persona_v.is_empty() {
                                serde_json::Value::Null
                            } else {
                                serde_json::Value::String(persona_v)
                            },
                            "instruction": instr_v,
                            "scope_preset": scope_preset.get_untracked(),
                            "trigger": trigger_v,
                        });
                        act(Box::pin(async move {
                            let created = api::create_routine(&session, body).await?;
                            set_selected.set(Some(created.id));
                            Ok(())
                        }));
                    }
                >
                    "Create routine"
                </button>
            </div>

            <h3>"Standing work"</h3>
            <div class="wit-list">
                {move || {
                    let items = routines.get();
                    if items.is_empty() {
                        return view! { <p class="muted">"No routines yet."</p> }.into_any();
                    }
                    let act = act_list.clone();
                    let session = session_list.clone();
                    let load_pick = load_pick.clone();
                    items
                        .into_iter()
                        .map(|routine| {
                            let rid = routine.id.clone();
                            let rid_toggle = rid.clone();
                            let is_selected = selected.get_untracked().as_deref()
                                == Some(routine.id.as_str());
                            let chip = if routine.enabled {
                                ("Standing", "wit-chip wit-chip-ok")
                            } else {
                                ("Paused", "wit-chip wit-chip-idle")
                            };
                            let failures = routine.consecutive_failures;
                            let act = act.clone();
                            let session = session.clone();
                            let load_pick = load_pick.clone();
                            view! {
                                <div
                                    class=if is_selected {
                                        "wit-row wit-row-selected"
                                    } else {
                                        "wit-row"
                                    }
                                    on:click=move |_| {
                                        set_selected.set(Some(rid.clone()));
                                        load_pick();
                                    }
                                >
                                    <span class="wit-row-main">
                                        <span class="wit-row-title">{routine.name.clone()}</span>
                                        <span class="wit-row-sub">
                                            {trigger_summary(&routine.trigger)}
                                        </span>
                                        <span class="wit-row-sub">
                                            {if failures > 0 {
                                                format!("{failures} consecutive failures")
                                            } else {
                                                "No failures".to_string()
                                            }}
                                        </span>
                                    </span>
                                    <span class=chip.1>{chip.0}</span>
                                    <button
                                        type="button"
                                        on:click=move |ev| {
                                            ev.stop_propagation();
                                            let session = session.clone();
                                            let act = act.clone();
                                            let id = rid_toggle.clone();
                                            let enable = !routine.enabled;
                                            act(Box::pin(async move {
                                                api::set_routine_enabled(&session, &id, enable)
                                                    .await?;
                                                Ok(())
                                            }));
                                        }
                                    >
                                        {if routine.enabled { "Pause" } else { "Resume" }}
                                    </button>
                                </div>
                            }
                                .into_any()
                        })
                        .collect::<Vec<_>>()
                        .into_any()
                }}
            </div>

            {move || {
                let routine = routines
                    .get()
                    .into_iter()
                    .find(|r| Some(&r.id) == selected.get_untracked().as_ref())?;
                let act = act_detail.clone();
                let session = session_detail.clone();
                let nav_open = nav_detail.clone();
                let act_grant = act.clone();
                let session_grant = session.clone();
                let act_run = act.clone();
                let session_run = session.clone();
                let rid = routine.id.clone();
                let rid_grant = rid.clone();
                let rid_run = rid.clone();
                let active_standing: Vec<_> = standing
                    .get()
                    .into_iter()
                    .filter(|s| s.revoked_at.is_none())
                    .collect();
                Some(
                    view! {
                        <div class="wit-detail">
                            <h3>{routine.name.clone()}</h3>
                            <p class="muted">{first_line(&routine.instruction)}</p>
                            <p class="muted">
                                {format!(
                                    "{} · grant: {}",
                                    trigger_summary(&routine.trigger),
                                    scope_summary(&routine.grant_scope),
                                )}
                            </p>
                            <button
                                type="button"
                                on:click=move |_| {
                                    let session = session_run.clone();
                                    let act = act_run.clone();
                                    let id = rid_run.clone();
                                    act(Box::pin(async move {
                                        api::run_routine(&session, &id).await?;
                                        Ok(())
                                    }));
                                }
                            >
                                "Run now"
                            </button>

                            <h3>"Standing approvals"</h3>
                            {if active_standing.is_empty() {
                                view! {
                                    <p class="muted">
                                        "None. Gated actions in a run will park and wait — unattended runs stall at the first gate without cover."
                                    </p>
                                }
                                    .into_any()
                            } else {
                                active_standing
                                    .into_iter()
                                    .map(|sa| {
                                        let act = act.clone();
                                        let session = session.clone();
                                        let said = sa.id.clone();
                                        view! {
                                            <div class="wit-row">
                                                <span class="wit-row-main">
                                                    <span class="wit-row-title">
                                                        {sa.gate_label.clone()}
                                                    </span>
                                                    <span class="wit-row-sub">
                                                        {format!(
                                                            "until {}",
                                                            fmt_time(sa.expires_at),
                                                        )}
                                                    </span>
                                                </span>
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        let session = session.clone();
                                                        let act = act.clone();
                                                        let id = said.clone();
                                                        act(Box::pin(async move {
                                                            api::revoke_routine_standing(
                                                                    &session, &id,
                                                                )
                                                                .await?;
                                                            Ok(())
                                                        }));
                                                    }
                                                >
                                                    "Revoke"
                                                </button>
                                            </div>
                                        }
                                            .into_any()
                                    })
                                    .collect::<Vec<_>>()
                                    .into_any()
                            }}
                            <div class="wit-form-inline">
                                <label>
                                    "Gate"
                                    <select
                                        prop:value=move || gate.get()
                                        on:change=move |ev| set_gate.set(event_target_value(&ev))
                                    >
                                        {GATE_CLASSES
                                            .iter()
                                            .map(|(key, label)| {
                                                view! { <option value=*key>{*label}</option> }
                                            })
                                            .collect_view()}
                                    </select>
                                </label>
                                <label>
                                    "Days"
                                    <input
                                        type="text"
                                        prop:value=move || days.get()
                                        on:input=move |ev| set_days.set(event_target_value(&ev))
                                    />
                                </label>
                                <button
                                    type="button"
                                    on:click=move |_| {
                                        let session = session_grant.clone();
                                        let act = act_grant.clone();
                                        let id = rid_grant.clone();
                                        let g = gate.get_untracked();
                                        let d: i64 = days
                                            .get_untracked()
                                            .parse()
                                            .unwrap_or(30)
                                            .clamp(1, 3650);
                                        act(Box::pin(async move {
                                            api::grant_routine_standing(&session, &id, &g, d)
                                                .await?;
                                            Ok(())
                                        }));
                                    }
                                >
                                    "Grant"
                                </button>
                            </div>

                            <h3>"Run log"</h3>
                            <div class="wit-list">
                                {move || {
                                    let items = runs.get();
                                    if items.is_empty() {
                                        return view! {
                                            <p class="muted">"No runs yet."</p>
                                        }
                                            .into_any();
                                    }
                                    let nav_open = nav_open.clone();
                                    items
                                        .into_iter()
                                        .map(|run| {
                                            let nav_open = nav_open.clone();
                                            let sid = run.session_id.clone();
                                            view! {
                                                <div
                                                    class="wit-row"
                                                    on:click=move |_| {
                                                        if let Some(s) = &sid {
                                                            (nav_open.open)(
                                                                PaneState::with_arg("session", s),
                                                            );
                                                        }
                                                    }
                                                >
                                                    <span class="wit-row-main">
                                                        <span class="wit-row-title">
                                                            {truncate(&run.summary, 90)}
                                                        </span>
                                                        <span class="wit-row-sub">
                                                            {format!(
                                                                "{} · {}",
                                                                run.trigger_kind,
                                                                fmt_time(run.started_at),
                                                            )}
                                                        </span>
                                                    </span>
                                                    <StateChip state=run.state.clone() />
                                                </div>
                                            }
                                                .into_any()
                                        })
                                        .collect::<Vec<_>>()
                                        .into_any()
                                }}
                            </div>
                        </div>
                    }
                        .into_any(),
                )
            }}
        </div>
    }
}
