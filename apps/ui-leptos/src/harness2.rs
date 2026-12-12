//! Visual harness, Stage 2 (the CRM core loop, cards 18–38):
//! every Stage 2 component in the states its build card
//! lists, in both themes, against demo metadata and data
//! shaped like the real object registry. Mirrors the React
//! harness2 fixture-for-fixture.

use crate::components::{Avatar, EmptyStateFull, PrimaryButton, SecondaryButton};
use crate::crm::*;
use crate::crm2::*;
use crate::harness::{Card, PanelTheme, State};
use crate::icons::Icon;
use crate::shell::RecordTab;
use leptos::prelude::*;
use serde_json::{json, Value};
use std::collections::HashMap;

/* ------------------------------------------- demo metadata */

pub fn stage_options() -> Vec<FieldOption> {
    vec![
        FieldOption::staged("New", "New", 1),
        FieldOption::staged("Screening", "Screening", 2),
        FieldOption::staged("Meeting", "Meeting", 3),
        FieldOption::staged("Proposal", "Proposal", 4),
        FieldOption::staged("Customer", "Customer", 5),
    ]
}

pub fn company_fields() -> Vec<FieldDef> {
    vec![
        FieldDef::new("name", "Name", "Text").group("General"),
        FieldDef::new("domain", "Domain", "Links").group("General").domain(),
        FieldDef::new("stage", "Stage", "Select").options(stage_options()).group("Business"),
        FieldDef::new("revenue", "Revenue", "Currency").group("Business"),
        FieldDef::new("employees", "Employees", "Number").group("Business"),
        FieldDef::new("lastInteraction", "Last interaction", "DateTime").group("System"),
        FieldDef::new("owner", "Owner", "Actor").group("System"),
    ]
}

fn rec(id: &str, v: Value) -> RecordData {
    RecordData::new(id, v.as_object().cloned().unwrap_or_default())
}

fn ms(iso: &str) -> i64 {
    parse_iso_to_millis(iso)
}

pub fn companies() -> Vec<RecordData> {
    vec![
        rec("c1", json!({ "name": "Airbnb", "domain": { "domain": "airbnb.com" }, "stage": "Customer", "revenue": { "micros": 9_900_000_000_000i64, "code": "USD" }, "employees": 6900, "lastInteraction": ms("2026-12-05T15:30:00Z"), "owner": "Ada Field" })),
        rec("c2", json!({ "name": "Anthropic", "domain": { "domain": "anthropic.com" }, "stage": "Proposal", "revenue": { "micros": 3_000_000_000_000i64, "code": "USD" }, "employees": 2400, "lastInteraction": ms("2026-12-06T09:12:00Z"), "owner": "Ada Field" })),
        rec("c3", json!({ "name": "Stripe", "domain": { "domain": "stripe.com" }, "stage": "Meeting", "revenue": { "micros": 5_100_000_000_000i64, "code": "USD" }, "employees": 8200, "lastInteraction": ms("2026-12-02T18:45:00Z"), "owner": "June Park" })),
        rec("c4", json!({ "name": "Figma", "domain": { "domain": "figma.com" }, "stage": "Screening", "revenue": null, "employees": 1600, "lastInteraction": ms("2026-11-28T11:00:00Z"), "owner": "June Park" })),
        rec("c5", json!({ "name": "Notion", "domain": null, "stage": "New", "revenue": null, "employees": null, "lastInteraction": null, "owner": null })),
        rec("c6", json!({ "name": "Linear", "domain": { "domain": "linear.app" }, "stage": "Meeting", "revenue": { "micros": 720_000_000_000i64, "code": "USD" }, "employees": 320, "lastInteraction": ms("2026-12-07T08:05:00Z"), "owner": "Tom Reyes" })),
    ]
}

#[allow(dead_code)]
pub fn people_fields() -> Vec<FieldDef> {
    vec![
        FieldDef::new("name", "Name", "Text").group("General"),
        FieldDef::new("emails", "Email", "Emails").group("Contact"),
        FieldDef::new("phones", "Phone", "Phones").group("Contact"),
        FieldDef::new("company", "Company", "Relation").group("Work"),
        FieldDef::new("role", "Role", "Text").group("Work"),
    ]
}

#[allow(dead_code)]
pub fn people() -> Vec<RecordData> {
    vec![
        rec("p1", json!({ "name": "Maya Chen", "emails": ["maya@airbnb.com"], "phones": ["+1 415 555 0132"], "company": [{ "id": "c1", "name": "Airbnb" }], "role": "Head of Partnerships" })),
        rec("p2", json!({ "name": "Jordan Ellis", "emails": ["jordan@anthropic.com"], "phones": [], "company": [{ "id": "c2", "name": "Anthropic" }], "role": "Ops Lead" })),
        rec("p3", json!({ "name": "Priya Nair", "emails": [], "phones": [], "company": [{ "id": "c1", "name": "Airbnb" }], "role": "" })),
    ]
}

pub fn deal_stage_field() -> FieldDef {
    FieldDef::new("stage", "Stage", "Select").options(stage_options())
}

pub fn deal_fields() -> Vec<FieldDef> {
    vec![
        FieldDef::new("name", "Opportunity", "Text"),
        deal_stage_field(),
        FieldDef::new("amount", "Amount", "Currency"),
        FieldDef::new("closeDate", "Close date", "Date"),
        FieldDef::new("company", "Company", "Relation"),
    ]
}

pub fn deals() -> Vec<RecordData> {
    vec![
        rec("d1", json!({ "name": "Airbnb — Platform expansion", "stage": "Proposal", "amount": { "micros": 240_000_000_000i64, "code": "USD" }, "closeDate": "2027-01-30", "company": [{ "id": "c1", "name": "Airbnb" }] })),
        rec("d2", json!({ "name": "Anthropic — Pilot", "stage": "Meeting", "amount": { "micros": 85_000_000_000i64, "code": "USD" }, "closeDate": "2027-02-14", "company": [{ "id": "c2", "name": "Anthropic" }] })),
        rec("d3", json!({ "name": "Stripe — Renewal", "stage": "Customer", "amount": { "micros": 410_000_000_000i64, "code": "USD" }, "closeDate": "2026-12-20", "company": [{ "id": "c3", "name": "Stripe" }] })),
        rec("d4", json!({ "name": "Figma — Team plan", "stage": "Screening", "amount": { "micros": 36_000_000_000i64, "code": "USD" }, "closeDate": "2027-03-05", "company": [{ "id": "c4", "name": "Figma" }] })),
        rec("d5", json!({ "name": "Linear — Evaluation", "stage": "New", "amount": { "micros": 12_000_000_000i64, "code": "USD" }, "closeDate": "2027-03-22", "company": [{ "id": "c6", "name": "Linear" }] })),
    ]
}

pub fn task_status_field() -> FieldDef {
    FieldDef::new("status", "Status", "Select").options(vec![
        FieldOption::staged("Not Started", "Not Started", 2),
        FieldOption::staged("In Progress", "In Progress", 3),
        FieldOption::staged("In Review", "In Review", 4),
        FieldOption::staged("Completed", "Completed", 5),
        FieldOption::staged("Canceled", "Canceled", 1),
    ])
}

pub fn task_fields() -> Vec<FieldDef> {
    vec![
        FieldDef::new("title", "Task", "Text"),
        task_status_field(),
        FieldDef::new("priority", "Priority", "Select").options(vec![
            FieldOption::staged("Low", "Low", 2),
            FieldOption::staged("Medium", "Medium", 3),
            FieldOption::staged("High", "High", 1),
        ]),
        FieldDef::new("assignee", "Assignee", "Actor"),
    ]
}

pub fn tasks() -> Vec<RecordData> {
    vec![
        rec("t1", json!({ "title": "Draft launch announcement", "status": "In Progress", "priority": "High", "assignee": "Ada Field" })),
        rec("t2", json!({ "title": "Review pricing page", "status": "Not Started", "priority": "Medium", "assignee": "June Park" })),
        rec("t3", json!({ "title": "Ship onboarding flow", "status": "In Review", "priority": "High", "assignee": "Tom Reyes" })),
        rec("t4", json!({ "title": "Archive Q3 reports", "status": "Completed", "priority": "Low", "assignee": "Ada Field" })),
    ]
}

pub fn pipeline_fields() -> Vec<FieldDef> {
    vec![
        FieldDef::new("company", "Company", "Relation"),
        FieldDef::new("stage", "Stage", "Select").options(stage_options()),
        FieldDef::new("outcome", "Outcome", "Select").options(vec![
            FieldOption::staged("Open", "Open", 3),
            FieldOption::staged("Won", "Won", 5),
            FieldOption::staged("Lost", "Lost", 1),
        ]),
        FieldDef::new("owner", "Owner", "Actor"),
        FieldDef::new("revenue", "Revenue", "Currency"),
        FieldDef::new("currency", "Revenue currency", "Text"),
    ]
}

pub fn pipeline_rows() -> Vec<RecordData> {
    vec![
        rec("d1", json!({ "company": [{ "id": "c1", "name": "Airbnb" }], "stage": "Proposal", "outcome": "Open", "owner": "Ada Field", "revenue": { "micros": 240_000_000_000i64, "code": "USD" }, "currency": "USD" })),
        rec("d3", json!({ "company": [{ "id": "c3", "name": "Stripe" }], "stage": "Customer", "outcome": "Won", "owner": "June Park", "revenue": { "micros": 410_000_000_000i64, "code": "USD" }, "currency": "USD" })),
    ]
}

/* ---------------------------------------------- sections */

/// Page-level panel state for cards 28 and 35, provided by
/// Stage2Harness: the opener buttons set the theme from their
/// own panel (via PanelTheme) and flip these signals.
#[derive(Clone, Copy)]
pub struct Stage2PanelCtx {
    pub panel_theme: RwSignal<&'static str>,
    pub side_open: RwSignal<bool>,
    pub create_open: RwSignal<bool>,
}

#[component]
fn TableDemo(#[prop(default = false)] interactive: bool) -> impl IntoView {
    let (view_state, set_view_state) = signal(ViewState::default());
    let (selected, set_selected) = signal(vec!["c2".to_string()]);
    let visible = Signal::derive(move || {
        apply_view(&companies(), &company_fields(), &view_state.get())
    });
    let shown_fields = Signal::derive(move || {
        company_fields()
            .into_iter()
            .filter(|f| !view_state.get().hidden_field_ids.contains(&f.id))
            .collect::<Vec<_>>()
    });
    let count = Signal::derive(move || visible.get().len());
    let sort_sig = Signal::derive(move || view_state.get().sort);
    view! {
        <div class="harness-frame" style="display: block">
            <ViewBar
                view_name="All Companies".to_string()
                count=count
                fields=company_fields()
                view=Signal::from(view_state)
                on_view_change=Callback::new(move |v: ViewState| set_view_state.set(v))
            />
            {move || {
                let fields_now = shown_fields.get();
                let table = if interactive {
                    view! {
                        <DataTable
                            fields=fields_now.clone()
                            records=visible
                            title_field_id="name".to_string()
                            sort=sort_sig
                            on_sort_change=Callback::new(move |s: Option<ViewSort>| {
                                set_view_state
                                    .update(|v| {
                                        v.sort = s;
                                    })
                            })
                            selected_ids=Signal::from(selected)
                            on_selection_change=Callback::new(move |ids: Vec<String>| {
                                set_selected.set(ids)
                            })
                            on_add_column=Callback::new(|_| {})
                            on_add_row=Callback::new(|_| {})
                        />
                    }
                        .into_any()
                } else {
                    view! {
                        <DataTable
                            fields=fields_now.clone()
                            records=visible
                            title_field_id="name".to_string()
                            sort=sort_sig
                            on_sort_change=Callback::new(move |s: Option<ViewSort>| {
                                set_view_state
                                    .update(|v| {
                                        v.sort = s;
                                    })
                            })
                            on_add_column=Callback::new(|_| {})
                            on_add_row=Callback::new(|_| {})
                        />
                    }
                        .into_any()
                };
                view! {
                    {table}
                    <AggregateFooter fields=fields_now records=visible />
                }
            }}
        </div>
    }
}

#[component]
fn RecordPageDemo() -> impl IntoView {
    let (tab, set_tab) = signal("timeline".to_string());
    let (fav, set_fav) = signal(false);
    let airbnb = std::sync::Arc::new(companies().into_iter().next().expect("c1"));

    let header = view! {
        <RecordHeader
            name="Airbnb".to_string()
            meta="Last interacted Dec 5, 2026, 3:30 PM".to_string()
            quick_actions=vec![
                QuickAction { label: "airbnb.com".to_string(), icon: Some("globe") },
                QuickAction { label: "Email".to_string(), icon: Some("mail") },
                QuickAction { label: "Task".to_string(), icon: Some("tasks") },
                QuickAction { label: "+ Add to pipeline".to_string(), icon: Some("plus") },
            ]
        />
    }
    .into_any();

    let left = view! {
        <>
            {["General", "Business", "System"]
                .into_iter()
                .map(|g| {
                    let rec = airbnb.clone();
                    view! {
                        <FieldGroupSection title=g.to_string()>
                            {company_fields()
                                .into_iter()
                                .filter(|f| f.group.as_deref() == Some(g))
                                .map(|f| {
                                    let v = rec.get(&f.id);
                                    view! { <FieldRow field=f value=v /> }
                                })
                                .collect::<Vec<_>>()}
                        </FieldGroupSection>
                    }
                })
                .collect::<Vec<_>>()}
            <RelationSection
                title="People".to_string()
                records=vec![
                    LinkedRecord { id: "p1".to_string(), name: "Maya Chen".to_string() },
                    LinkedRecord { id: "p3".to_string(), name: "Priya Nair".to_string() },
                ]
            />
            <RelationSection
                title="Opportunities".to_string()
                records=vec![
                    LinkedRecord {
                        id: "d1".to_string(),
                        name: "Airbnb — Platform expansion".to_string(),
                    },
                ]
            />
        </>
    }
    .into_any();

    let actions = view! {
        <RecordIconCluster
            favourite=Signal::from(fav)
            on_toggle_favourite=Callback::new(move |_| set_fav.update(|v| *v = !*v))
            comment_count=2
            has_prev=false
            has_next=true
        />
    }
    .into_any();

    view! {
        <div class="harness-frame" style="display: block">
            <RecordPageLayout
                header=header
                left=left
                tabs=vec![
                    RecordTab { id: "timeline".to_string(), label: "Timeline".to_string() },
                    RecordTab { id: "tasks".to_string(), label: "Tasks".to_string() },
                    RecordTab { id: "notes".to_string(), label: "Notes".to_string() },
                    RecordTab { id: "files".to_string(), label: "Files".to_string() },
                ]
                active_tab=Signal::from(tab)
                on_tab_select=Callback::new(move |id: String| set_tab.set(id))
                tab_content={
                    std::sync::Arc::new(move || {
                        if tab.get() == "timeline" {
                        view! {
                            <div style="display: flex; flex-direction: column; gap: var(--space-3)">
                                <p style="margin: 0; font-size: var(--text-sm); color: var(--color-text-secondary)">
                                    "Dec 5 — Stage changed to Customer · Ada Field"
                                </p>
                                <p style="margin: 0; font-size: var(--text-sm); color: var(--color-text-secondary)">
                                    "Dec 2 — Email thread with Maya Chen · Mail sync"
                                </p>
                            </div>
                        }
                            .into_any()
                        } else {
                            view! {
                                <p style="margin: 0; font-size: var(--text-sm); color: var(--color-text-tertiary)">
                                    "Nothing here yet"
                                </p>
                            }
                                .into_any()
                        }
                    }) as crate::crm2::ViewFn
                }
                actions=actions
            />
        </div>
    }
}

/// Card 28's opener: needs its panel's theme (context) and
/// the page-level panel state (context).
#[component]
fn Card28Body() -> impl IntoView {
    let panel = use_context::<PanelTheme>().map(|p| p.0).unwrap_or("light");
    let ctx = use_context::<Stage2PanelCtx>().expect("stage2 panel ctx");
    view! {
        <State label="opens over the list (dark form provisional, unevidenced)">
            <PrimaryButton
                on_click=Callback::new(move |_| {
                    ctx.panel_theme.set(panel);
                    ctx.side_open.set(true);
                })
            >
                "Open record panel"
            </PrimaryButton>
        </State>
    }
}

/// Card 35's openers: same pattern as card 28.
#[component]
fn Card35Body() -> impl IntoView {
    let panel = use_context::<PanelTheme>().map(|p| p.0).unwrap_or("light");
    let ctx = use_context::<Stage2PanelCtx>().expect("stage2 panel ctx");
    view! {
        <State label="company form generated from field definitions (dark provisional)">
            <div class="harness-row">
                <PrimaryButton
                    icon="plus"
                    on_click=Callback::new(move |_| {
                        ctx.panel_theme.set(panel);
                        ctx.create_open.set(true);
                    })
                >
                    "New Company"
                </PrimaryButton>
                <SecondaryButton
                    on_click=Callback::new(move |_| {
                        ctx.panel_theme.set(panel);
                        ctx.create_open.set(true);
                    })
                >
                    "New Task (same generator)"
                </SecondaryButton>
            </div>
        </State>
    }
}

#[component]
pub fn Stage2Harness() -> impl IntoView {
    let panel_theme = RwSignal::new("light");
    let side_open = RwSignal::new(false);
    let create_open = RwSignal::new(false);
    provide_context(Stage2PanelCtx { panel_theme, side_open, create_open });

    let rich_text = RwSignal::new(
        "# Launch notes\nWelcome to the **beta**, @Ada Field.\n- First item\n- Second item with a [link](https://example.com)"
            .to_string(),
    );
    let input_val = RwSignal::new("Airbnb".to_string());
    let search_val = RwSignal::new(String::new());
    let sel_val = RwSignal::new(Option::<String>::Some("Meeting".to_string()));
    let editable_stage = RwSignal::new(json!("Meeting"));
    let deals_sig = RwSignal::new(deals());
    let sent_log = RwSignal::new(Vec::<String>::new());

    let move_deal = Callback::new(move |(rec, to): (RecordData, String)| {
        deals_sig.update(|prev| {
            for r in prev.iter_mut() {
                if r.id == rec.id {
                    r.values.insert("stage".to_string(), json!(to));
                }
            }
        });
    });


    view! {
        <>
            <h1 style="margin-top: var(--space-8)">
                "Component harness — Stage 2 (CRM core loop)"
            </h1>

            <Card id="18" title="Data table">
                {move || {
                    view! {
                        <State label="populated, 6 companies, mixed field types; one row selected (checked state token-defined, unevidenced)">
                            <TableDemo interactive=true />
                        </State>
                        <State label="empty (0 records)">
                            <div class="harness-frame" style="display: block">
                                <DataTable
                                    fields=company_fields()
                                    records=Signal::derive(|| Vec::new())
                                    title_field_id="name".to_string()
                                    on_add_column=Callback::new(|_| {})
                                />
                                <AggregateFooter
                                    fields=company_fields()
                                    records=Signal::derive(|| Vec::new())
                                />
                            </div>
                        </State>
                        <State label="loading skeleton">
                            <div class="harness-frame" style="display: block">
                                <DataTable
                                    fields=company_fields()
                                    records=Signal::derive(|| Vec::new())
                                    title_field_id="name".to_string()
                                    loading=true
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="19" title="Aggregate footer bar">
                {move || {
                    view! {
                        <State label="count + LinkedIn-style empty % + revenue sum over visible rows; Add calculation on the rest">
                            <div class="harness-frame" style="display: block">
                                <DataTable
                                    fields=company_fields()
                                    records=Signal::derive(|| companies())
                                    title_field_id="name".to_string()
                                />
                                <AggregateFooter
                                    fields=company_fields()
                                    records=Signal::derive(|| companies())
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="20" title="View bar">
                {move || {
                    view! {
                        <State label="over a table — Filter/Sort/Options menus open on click (menus provisional, spec-built)">
                            <TableDemo />
                        </State>
                        <State label="over a board">
                            <div class="harness-frame" style="display: block">
                                <ViewBar
                                    view_name="Pipeline".to_string()
                                    count=Signal::derive(move || deals_sig.get().len())
                                    fields=deal_fields()
                                    view=Signal::derive(|| ViewState::default())
                                    on_view_change=Callback::new(|_: ViewState| {})
                                />
                                <KanbanBoard
                                    group_field=deal_stage_field()
                                    records=Signal::derive(move || deals_sig.get())
                                    card_fields=deal_fields()
                                    title_field_id="name".to_string()
                                    on_move=move_deal
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="21" title="Kanban board">
                {move || {
                    view! {
                        <State label="pipeline stages, populated; Customer column holds one card; drag a card to change its stage (build decision, gap #24)">
                            <div class="harness-frame" style="display: block">
                                <KanbanBoard
                                    group_field=deal_stage_field()
                                    records=Signal::derive(move || deals_sig.get())
                                    card_fields=deal_fields()
                                    title_field_id="name".to_string()
                                    on_move=move_deal
                                    on_add_in_column=Callback::new(|_: String| {})
                                />
                            </div>
                        </State>
                        <State label="task statuses">
                            <div class="harness-frame" style="display: block">
                                <KanbanBoard
                                    group_field=task_status_field()
                                    records=Signal::derive(|| tasks())
                                    card_fields=task_fields()
                                    title_field_id="title".to_string()
                                    on_move=Callback::new(|_: (RecordData, String)| {})
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="22" title="Board card">
                {move || {
                    view! {
                        <State label="deal card (configured fields: amount, close date, company chip)">
                            <div style="width: 248px">
                                <BoardCard
                                    record=deals().into_iter().next().expect("d1")
                                    fields=deal_fields()
                                    title_field_id="name".to_string()
                                />
                            </div>
                        </State>
                        <State label="task card (title, priority pill, assignee)">
                            <div style="width: 248px">
                                <BoardCard
                                    record=tasks().into_iter().next().expect("t1")
                                    fields=task_fields()
                                    title_field_id="title".to_string()
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="23" title="Record page layout">
                {move || {
                    view! {
                        <State label="company record: header + groups + relations left, tabs right, icon cluster top-right">
                            <RecordPageDemo />
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="24" title="Record header">
                {move || {
                    view! {
                        <State label="tile + name + last-interacted meta + quick-action chips">
                            <RecordHeader
                                name="Airbnb".to_string()
                                meta="Last interacted Dec 5, 2026, 3:30 PM".to_string()
                                quick_actions=vec![
                                    QuickAction {
                                        label: "airbnb.com".to_string(),
                                        icon: Some("globe"),
                                    },
                                    QuickAction { label: "Email".to_string(), icon: Some("mail") },
                                    QuickAction { label: "Task".to_string(), icon: Some("tasks") },
                                    QuickAction {
                                        label: "+ Add to pipeline".to_string(),
                                        icon: Some("plus"),
                                    },
                                ]
                            />
                        </State>
                        <State label="with settled attribution (agent last touch, per the design brief)">
                            <RecordHeader
                                name="Anthropic".to_string()
                                meta="Last interacted Dec 6, 2026, 9:12 AM".to_string()
                                attribution=Attribution {
                                    actor_name: "Enrichment Agent".to_string(),
                                    actor_kind: "agent",
                                    detail: Some("session: Q4 enrichment".to_string()),
                                }
                            />
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="25" title="Field group section">
                {move || {
                    view! {
                        <State label="metadata-defined groups; chevron collapses (collapsed form provisional)">
                            <div style="max-width: 420px">
                                <FieldGroupSection title="General".to_string()>
                                    <FieldRow field=company_fields()[0].clone() value=json!("Airbnb") />
                                    <FieldRow
                                        field=company_fields()[1].clone()
                                        value=json!({ "domain": "airbnb.com" })
                                    />
                                </FieldGroupSection>
                                <FieldGroupSection title="Business".to_string()>
                                    <FieldRow field=company_fields()[2].clone() value=json!("Customer") />
                                    <FieldRow
                                        field=company_fields()[3].clone()
                                        value=json!({ "micros": 9_900_000_000_000i64, "code": "USD" })
                                    />
                                </FieldGroupSection>
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="26" title="Field row">
                {move || {
                    view! {
                        <State label="evidenced types, filled and empty (placeholder)">
                            <div style="max-width: 420px">
                                <FieldRow field=company_fields()[0].clone() value=json!("Airbnb") />
                                <FieldRow field=company_fields()[2].clone() value=json!("Meeting") />
                                <FieldRow
                                    field=company_fields()[1].clone()
                                    value=json!({ "domain": "airbnb.com" })
                                />
                                <FieldRow
                                    field=company_fields()[3].clone()
                                    value=json!({ "micros": 5_100_000_000_000i64, "code": "USD" })
                                />
                                <FieldRow
                                    field=company_fields()[5].clone()
                                    value=json!(ms("2026-12-02T18:45:00Z"))
                                />
                                <FieldRow field=company_fields()[6].clone() value=json!("June Park") />
                                <FieldRow field=company_fields()[3].clone() value=Value::Null />
                            </div>
                        </State>
                        <State label="spec-only types (provisional — graded against the value domains): Rating, Full Name, Morph Relation, Structured JSON, Array">
                            <div style="max-width: 420px">
                                <FieldRow
                                    field=FieldDef::new("rating", "Rating", "Rating")
                                    value=json!(4)
                                />
                                <FieldRow
                                    field=FieldDef::new("fn", "Full name", "FullName")
                                    value=json!({ "first": "Maya", "last": "Chen" })
                                />
                                <FieldRow
                                    field=FieldDef::new("mr", "Attachments", "MorphRelation")
                                    value=json!([{ "id": "x1", "name": "Q4 brief.pdf" }])
                                />
                                <FieldRow
                                    field=FieldDef::new("json", "Metadata", "Json")
                                    value=json!({ "source": "import", "tier": 2 })
                                />
                                <FieldRow
                                    field=FieldDef::new("arr", "Tags", "Array")
                                    value=json!(["enterprise", "west"])
                                />
                            </div>
                        </State>
                        <State label="edit-in-place (provisional): click the stage value">
                            <div style="max-width: 420px">
                                {move || {
                                    view! {
                                        <FieldRow
                                            field=company_fields()[2].clone()
                                            value=editable_stage.get()
                                            editable=true
                                            on_commit=Callback::new(move |v: Value| {
                                                editable_stage.set(v)
                                            })
                                        />
                                    }
                                }}
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="27" title="Relation section">
                {move || {
                    view! {
                        <State label="populated — chips are the linked records, viewed from this end">
                            <div style="max-width: 380px">
                                <RelationSection
                                    title="People".to_string()
                                    records=vec![
                                        LinkedRecord {
                                            id: "p1".to_string(),
                                            name: "Maya Chen".to_string(),
                                        },
                                        LinkedRecord {
                                            id: "p3".to_string(),
                                            name: "Priya Nair".to_string(),
                                        },
                                    ]
                                />
                            </div>
                        </State>
                        <State label="empty — heading + add affordance, not a blank block">
                            <div style="max-width: 380px">
                                <RelationSection
                                    title="Opportunities".to_string()
                                    records=Vec::new()
                                    on_add=Callback::new(|_| {})
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="28" title="Record side panel">
                {move || view! { <Card28Body /> }.into_any()}
            </Card>

            <Card id="29" title="Record icon action cluster">
                {move || {
                    view! {
                        <State label="settled; prev disabled at the list start">
                            <RecordIconCluster comment_count=2 has_prev=false has_next=true />
                        </State>
                        <State label="favourite on (filled state unevidenced, token-defined)">
                            <RecordIconCluster
                                favourite=Signal::derive(|| true)
                                has_prev=true
                                has_next=true
                            />
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="30" title="Text input">
                {move || {
                    view! {
                        <State label="filled / empty / error">
                            <div style="max-width: 320px; display: flex; flex-direction: column; gap: var(--space-3)">
                                <TextInput
                                    label="Name".to_string()
                                    value=Signal::derive(move || input_val.get())
                                    on_change=Callback::new(move |v: String| input_val.set(v))
                                />
                                <TextInput
                                    label="Domain".to_string()
                                    value=Signal::derive(|| String::new())
                                    on_change=Callback::new(|_: String| {})
                                    placeholder="example.com".to_string()
                                />
                                <TextInput
                                    label="Domain".to_string()
                                    value=Signal::derive(|| "not a domain".to_string())
                                    on_change=Callback::new(|_: String| {})
                                    error="Enter a valid domain".to_string()
                                />
                            </div>
                        </State>
                        <State label="focused state renders when the first field is focused (blue outline)">
                            <div style="max-width: 320px">
                                <TextInput
                                    label="Name".to_string()
                                    value=Signal::derive(|| String::new())
                                    on_change=Callback::new(|_: String| {})
                                    placeholder="Focus me".to_string()
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="31" title="Search field">
                {move || {
                    view! {
                        <State label="pane placement">
                            <div style="max-width: 260px">
                                <SearchField
                                    value=Signal::derive(move || search_val.get())
                                    on_change=Callback::new(move |v: String| search_val.set(v))
                                    placeholder="Search companies…"
                                />
                            </div>
                        </State>
                        <State label="settings placement, query entered">
                            <div style="max-width: 320px">
                                <SearchField
                                    value=Signal::derive(|| "field".to_string())
                                    on_change=Callback::new(|_: String| {})
                                    placeholder="Search a field…"
                                    placement="settings"
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="32" title="Composer (unified input)">
                {move || {
                    view! {
                        <State label="channel variant — type @ for mentions, / for skills; send enables with text">
                            <Composer
                                variant="channel"
                                people=vec![
                                    ComposerPerson { id: "u1".to_string(), name: "Ada Field".to_string() },
                                    ComposerPerson {
                                        id: "u2".to_string(),
                                        name: "June Park".to_string(),
                                    },
                                ]
                                commands=vec![
                                    ComposerCommand { id: "s1".to_string(), label: "summarise".to_string() },
                                    ComposerCommand {
                                        id: "s2".to_string(),
                                        label: "draft-reply".to_string(),
                                    },
                                ]
                                on_send=Callback::new(move |t: String| {
                                    sent_log.update(|l| l.push(t))
                                })
                            />
                            {move || {
                                let log = sent_log.get();
                                (!log.is_empty())
                                    .then(|| {
                                        let last = log.last().cloned().unwrap_or_default();
                                        view! {
                                            <p style="font-size: var(--text-sm); color: var(--color-text-secondary)">
                                                {format!("Sent: {last}")}
                                            </p>
                                        }
                                    })
                            }}
                        </State>
                        <State label="comment variant">
                            <Composer variant="comment" on_send=Callback::new(|_: String| {}) />
                        </State>
                        <State label="discussion variant">
                            <Composer variant="discussion" on_send=Callback::new(|_: String| {}) />
                        </State>
                        <State label="agent variant (model picker slot — card 57 lands in Stage 6)">
                            <Composer
                                variant="agent"
                                placeholder="Ask the agent… @ mention, / skills".to_string()
                                agent_extras=view! {
                                    <span class="cmp-quick-chip" style="align-self: center">
                                        <Icon name="spark" size=13 />
                                        "Default model"
                                    </span>
                                }
                                    .into_any()
                                on_send=Callback::new(|_: String| {})
                            />
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="33" title="Select / dropdown field">
                {move || {
                    view! {
                        <State label="panel variant (click to open — lists the field's defined options only)">
                            <div style="max-width: 300px">
                                <SelectField
                                    label="Stage".to_string()
                                    value=Signal::derive(move || sel_val.get())
                                    options=stage_options()
                                    on_change=Callback::new(move |v: Option<String>| sel_val.set(v))
                                    variant="panel"
                                />
                            </div>
                        </State>
                        <State label="pill variant">
                            <SelectField
                                value=Signal::derive(move || sel_val.get())
                                options=stage_options()
                                on_change=Callback::new(move |v: Option<String>| sel_val.set(v))
                                variant="pill"
                            />
                        </State>
                        <State label="settings-row variant">
                            <div style="max-width: 420px">
                                <SelectField
                                    label="Record opening".to_string()
                                    value=Signal::derive(|| Some("panel".to_string()))
                                    options=vec![
                                        FieldOption::new("panel", "Side panel"),
                                        FieldOption::new("page", "Full page"),
                                    ]
                                    on_change=Callback::new(|_: Option<String>| {})
                                    variant="settings"
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="34" title="Rich text editor + body">
                {move || {
                    view! {
                        <State label="empty editor (placeholder idiom)">
                            <RichTextEditor
                                value=Signal::derive(|| String::new())
                                on_change=Callback::new(|_: String| {})
                            />
                        </State>
                        <State label="populated editor (provisional — unevidenced state; blocks reorder by drag)">
                            <RichTextEditor
                                value=Signal::derive(move || rich_text.get())
                                on_change=Callback::new(move |t: String| rich_text.set(t))
                            />
                        </State>
                        <State label="rendered body: headings, bullets, bold, mention, link">
                            {move || {
                                view! { <RichTextBody text=rich_text.get() /> }
                            }}
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="35" title="Create record side panel">
                {move || view! { <Card35Body /> }.into_any()}
            </Card>

            <Card id="36" title="CRM sidebar">
                {move || {
                    view! {
                        <State label="Records / Sales / Pipelines / footer actions">
                            <div class="harness-frame" style="height: 430px">
                                <CrmSidebar
                                    company_count=6
                                    people_count=3
                                    pipelines=vec![
                                        CrmPipelineRef { id: "pl1".to_string(), name: "Sales pipeline".to_string() },
                                    ]
                                    active_id="companies".to_string()
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="37" title="Companies table (populated)">
                {move || {
                    view! {
                        <State label="populated with the tutorial banner pinned on top">
                            <div class="harness-frame" style="display: block">
                                <DataTable
                                    fields=company_fields()
                                    records=Signal::derive(|| companies())
                                    title_field_id="name".to_string()
                                    banner=view! {
                                        <div class="cmp-table-banner">
                                            <span>
                                                "Watch the tutorial: importing and organising companies"
                                            </span>
                                            <SecondaryButton>"Watch tutorial"</SecondaryButton>
                                        </div>
                                    }
                                        .into_any()
                                />
                                <AggregateFooter
                                    fields=company_fields()
                                    records=Signal::derive(|| companies())
                                />
                            </div>
                        </State>
                        <State label="team-gated state (CRM unavailable until a team exists)">
                            <div class="harness-frame">
                                <EmptyStateFull
                                    headline="Create a team to use the CRM".to_string()
                                    copy="Companies, people and pipelines live in a team. Create one to start tracking your relationships."
                                        .to_string()
                                    cta_label="Create team".to_string()
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="38" title="Pipeline table">
                {move || {
                    view! {
                        <State label="deal table: company / stage / outcome / owner / revenue, with per-column calculations">
                            <div class="harness-frame" style="display: block">
                                <DataTable
                                    fields=pipeline_fields()
                                    records=Signal::derive(|| pipeline_rows())
                                    title_field_id="company".to_string()
                                    row_numbers=true
                                    on_add_column=Callback::new(|_| {})
                                />
                                <AggregateFooter
                                    fields=pipeline_fields()
                                    records=Signal::derive(|| pipeline_rows())
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <div data-theme=move || panel_theme.get() style="display: contents">
                <RecordSidePanel
                    open=Signal::derive(move || side_open.get())
                    title="Airbnb".to_string()
                    on_close=Callback::new(move |_| side_open.set(false))
                >
                    <RecordHeader
                        name="Airbnb".to_string()
                        meta="Last interacted Dec 5, 2026, 3:30 PM".to_string()
                    />
                    <FieldGroupSection title="General".to_string()>
                        <FieldRow field=company_fields()[0].clone() value=json!("Airbnb") />
                        <FieldRow field=company_fields()[1].clone() value=json!({ "domain": "airbnb.com" }) />
                    </FieldGroupSection>
                    <FieldGroupSection title="Business".to_string()>
                        <FieldRow field=company_fields()[2].clone() value=json!("Customer") />
                        <FieldRow
                            field=company_fields()[3].clone()
                            value=json!({ "micros": 9_900_000_000_000i64, "code": "USD" })
                        />
                    </FieldGroupSection>
                    <RelationSection
                        title="People".to_string()
                        records=vec![
                            LinkedRecord { id: "p1".to_string(), name: "Maya Chen".to_string() },
                            LinkedRecord { id: "p3".to_string(), name: "Priya Nair".to_string() },
                        ]
                    />
                </RecordSidePanel>
                <CreateRecordPanel
                    open=Signal::derive(move || create_open.get())
                    object_name="Company".to_string()
                    icon="building"
                    fields={company_fields().into_iter().take(5).collect::<Vec<_>>() }
                    on_close=Callback::new(move |_| create_open.set(false))
                    on_submit=Callback::new(move |_: HashMap<String, Value>| {
                        create_open.set(false)
                    })
                />
            </div>
            <p style="color: #fff; font-size: 13px; margin: 0">
                <Icon name="check" size=13 />
                {" Stage 2 harness end — every Stage 2 state above is rendered from production tokens."}
                <span style="margin-left: var(--space-3)">
                    <Avatar name="Ada Field".to_string() size="inline" />
                    {" demo data only"}
                </span>
            </p>
        </>
    }
}
