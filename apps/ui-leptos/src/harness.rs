//! The visual harness (foundation card 0b), ported: renders the
//! built components in isolation, in every state their build
//! cards list, in both themes — the same DOM contract as the
//! React harness (section[data-harness-card], .harness-theme
//! panels with data-theme-panel, .harness-state blocks), so the
//! same screenshot grading applies to the port.
//!
//! Phase 1 covers the Stage 1 primitives (cards 9–17). Cards
//! 1–8 are shell compositions and render an explicit
//! not-yet-ported state until their Phase 2/3 port lands — a
//! placeholder is shown, never silently skipped.

use crate::components::*;
use crate::icons::Icon;
use crate::shell::*;
use leptos::prelude::*;

/// Which theme panel a card body is being rendered into —
/// provided by Themed so card 7's button can open the create
/// modal under its own panel's theme, as the React harness does.
#[derive(Clone, Copy)]
struct PanelTheme(&'static str);

/// The create modal's page-level state, provided by HarnessApp:
/// card 7's buttons open it; the modal itself renders once at
/// the page root.
#[derive(Clone, Copy)]
struct CreateMenuState {
    open: ReadSignal<bool>,
    set_open: WriteSignal<bool>,
    theme: ReadSignal<&'static str>,
    set_theme: WriteSignal<&'static str>,
}

fn create_types() -> Vec<CreateType> {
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

fn rail_items() -> Vec<RailItem> {
    [
        ("inbox", "Inbox", "inbox", None, true),
        ("files", "Files", "folder", None, false),
        ("tasks", "Tasks", "tasks", None, false),
        ("documents", "Documents", "document", None, false),
        ("messages", "Messages", "chat", None, false),
        ("mail", "Mail", "mail", None, false),
        ("calendar", "Calendar", "calendar", None, false),
        ("crm", "CRM", "building", None, false),
        ("databases", "Databases", "database", None, false),
        ("search", "Search", "search", None, false),
    ]
    .iter()
    .map(|(id, label, icon, badge, dot)| RailItem {
        id: id.to_string(),
        label: label.to_string(),
        icon,
        badge: *badge,
        dot: *dot,
    })
    .collect()
}

fn rail_foot() -> Vec<RailItem> {
    [
        ("settings", "Settings", "sliders"),
        ("help", "Help", "help"),
        ("download", "Download", "download"),
    ]
    .iter()
    .map(|(id, label, icon)| RailItem {
        id: id.to_string(),
        label: label.to_string(),
        icon,
        badge: None,
        dot: false,
    })
    .collect()
}

const PHOTO_SRC: &str = "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 40'><rect width='40' height='40' fill='%23dbe7ff'/><circle cx='20' cy='16' r='7' fill='%232b4a9e'/><path d='M6 40c2-8 7-11 14-11s12 3 14 11z' fill='%232b4a9e'/></svg>";

#[component]
fn Themed(theme: &'static str, children: Children) -> impl IntoView {
    provide_context(PanelTheme(theme));
    view! {
        <div class="harness-theme" data-theme=theme data-theme-panel=theme>
            <span class="harness-theme-label">{theme}</span>
            {children()}
        </div>
    }
}

#[component]
fn Card(id: &'static str, title: &'static str, children: ChildrenFn) -> impl IntoView {
    let light = children.clone();
    let dark = children.clone();
    view! {
        <section class="harness-card" data-harness-card=id>
            <h2>{format!("Card {id} — {title}")}</h2>
            <div class="harness-themes">
                <Themed theme="light">{light()}</Themed>
                <Themed theme="dark">{dark()}</Themed>
            </div>
        </section>
    }
}

#[component]
fn State(label: &'static str, children: Children) -> impl IntoView {
    view! {
        <div class="harness-state">
            <span class="harness-state-label">{label}</span>
            {children()}
        </div>
    }
}

#[component]
#[allow(dead_code)]
fn NotYetPorted(phase: &'static str) -> impl IntoView {
    view! {
        <State label="not yet ported">
            <InlineEmptyText>{format!("Ports in {phase} — graded then.")}</InlineEmptyText>
        </State>
    }
}

/// Card 1's shell demo: rail + sidebar + content composed
/// exactly as the React harness composes it.
#[component]
fn ShellDemo() -> impl IntoView {
    view! {
        <div class="harness-frame" style="height: 430px">
            <div class="cmp-shell" style="min-height: 0; flex: 1">
                <IconRail
                    items=rail_items()
                    foot_items=rail_foot()
                    active_id="inbox".to_string()
                />
                <div class="cmp-shell-sidebar">
                    <WorkspaceSwitcher
                        name="Northwind Studio".to_string()
                        workspaces=vec![
                            WorkspaceOption {
                                id: "w1".to_string(),
                                name: "Northwind Studio".to_string(),
                            },
                            WorkspaceOption {
                                id: "w2".to_string(),
                                name: "Field Notes".to_string(),
                            },
                        ]
                        current_id="w1".to_string()
                    />
                    <div class="cmp-pane-head-row">
                        <span class="cmp-pane-title">
                            "Inbox"
                            <Icon name="chevron-down" size=14 />
                        </span>
                        <CreateAffordance variant="split" label="New".to_string() />
                    </div>
                    <SidebarGroups
                        groups=vec![SidebarGroup::new(vec![
                            SidebarListItem::new("default", "Default").icon("inbox").badge(3),
                            SidebarListItem::new("signal", "Signal").icon("spark"),
                            SidebarListItem::new("noise", "Noise").icon("bell"),
                            SidebarListItem::new("snoozed", "Snoozed").icon("help"),
                            SidebarListItem::new("done", "Done").icon("check"),
                        ])]
                        active_id="default".to_string()
                    />
                    <div class="cmp-shell-foot">
                        <div class="cmp-member-row">
                            <Avatar name="Ada Field".to_string() size="small" />
                            <span style="flex: 1">"Ada Field"</span>
                        </div>
                    </div>
                </div>
                <div class="cmp-shell-main">
                    <TopBar icon="inbox" title="Inbox".to_string() create_label="New".to_string() />
                    <div style="padding: var(--space-4)">
                        <BreadcrumbTrail segments=vec![
                            Crumb { label: "Inbox".to_string() },
                            Crumb { label: "Default".to_string() },
                        ] />
                        <p style="color: var(--color-text-secondary); font-size: var(--text-sm)">
                            "Content region. The shell frames every surface and never unmounts on navigation."
                        </p>
                    </div>
                </div>
            </div>
        </div>
    }
}

/// Card 7's body: the open button needs its panel's theme and
/// the page-level modal state, both from context.
#[component]
fn Card7Body() -> impl IntoView {
    let panel = use_context::<PanelTheme>().map(|p| p.0).unwrap_or("light");
    let state = use_context::<CreateMenuState>().expect("create menu state");
    view! {
        <State label="closed state — open it to grade the modal (keyboard selects, click creates)">
            <div class="harness-row">
                <PrimaryButton
                    icon="plus"
                    on_click=Callback::new(move |_| {
                        state.set_theme.set(panel);
                        state.set_open.set(true);
                    })
                >
                    "Open create menu"
                </PrimaryButton>
                <span style="font-size: var(--text-sm); color: var(--color-text-secondary)">
                    "Default selection is the first type; the confirm button names it. Search filters the list."
                </span>
            </div>
        </State>
    }
}

#[component]
pub fn HarnessApp() -> impl IntoView {
    let (create_open, set_create_open) = signal(false);
    let (modal_theme, set_modal_theme) = signal("light");
    let (tab, set_tab) = signal("timeline".to_string());
    provide_context(CreateMenuState {
        open: create_open,
        set_open: set_create_open,
        theme: modal_theme,
        set_theme: set_modal_theme,
    });
    let tabs = || {
        ["timeline", "tasks", "notes", "files"]
            .iter()
            .map(|id| RecordTab {
                id: id.to_string(),
                label: id[0..1].to_uppercase() + &id[1..],
            })
            .collect::<Vec<_>>()
    };
    view! {
        <div class="harness-page">
            <h1>"Component harness — Stage 1 (shell & primitives) — Leptos port"</h1>

            <Card id="1" title="App shell: icon rail + sidebar">
                {move || {
                    view! {
                        <State label="rail + sidebar + content; Inbox active; unread dot on rail, count in sidebar">
                            <ShellDemo />
                        </State>
                    }
                    .into_any()
                }}
            </Card>
            <Card id="2" title="Pane sidebar">
                {move || {
                    view! {
                        <State label="Home form: title, split create, grouped lists, one empty group">
                            <div class="harness-frame" style="height: 300px">
                                <PaneSidebar
                                    title="Home".to_string()
                                    create_label="New".to_string()
                                    groups=vec![
                                        SidebarGroup::titled(
                                            "Recent",
                                            vec![
                                                SidebarListItem::new("r1", "Launch checklist")
                                                    .icon("tasks"),
                                                SidebarListItem::new("r2", "Pricing notes")
                                                    .icon("document"),
                                            ],
                                        ),
                                        SidebarGroup::titled("Pinned", vec![])
                                            .empty_text("Nothing pinned yet"),
                                    ]
                                    active_id="r1".to_string()
                                />
                            </div>
                        </State>
                        <State label="Chat form: section groups">
                            <div class="harness-frame" style="height: 240px">
                                <PaneSidebar
                                    title="Messages".to_string()
                                    create_label="New".to_string()
                                    groups=vec![
                                        SidebarGroup::titled(
                                            "Channels",
                                            vec![
                                                SidebarListItem::new("c1", "general").icon("chat"),
                                                SidebarListItem::new("c2", "support")
                                                    .icon("chat")
                                                    .badge(2),
                                            ],
                                        ),
                                        SidebarGroup::titled(
                                            "Direct",
                                            vec![SidebarListItem::new("d1", "Ada Field").icon("chat")],
                                        ),
                                    ]
                                    active_id="c1".to_string()
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>
            <Card id="3" title="Breadcrumb trail">
                {move || {
                    view! {
                        <State label="plain path">
                            <BreadcrumbTrail segments=vec![
                                Crumb { label: "Companies".to_string() },
                                Crumb { label: "Airbnb".to_string() },
                            ] />
                        </State>
                        <State label="path with record counter">
                            <BreadcrumbTrail
                                segments=vec![
                                    Crumb { label: "Companies".to_string() },
                                    Crumb { label: "Airbnb".to_string() },
                                ]
                                counter=(1, 5)
                            />
                        </State>
                        <State label="narrow / truncated form (260px)">
                            <div style="width: 260px">
                                <BreadcrumbTrail
                                    segments=vec![
                                        Crumb { label: "Workspaces".to_string() },
                                        Crumb { label: "Northwind Studio".to_string() },
                                        Crumb { label: "Companies".to_string() },
                                        Crumb { label: "Airbnb International".to_string() },
                                    ]
                                    counter=(3, 12)
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>
            <Card id="4" title="Top bar (standard)">
                {move || {
                    view! {
                        <State label="object icon + title + Create">
                            <div class="harness-frame">
                                <TopBar
                                    icon="building"
                                    title="Companies".to_string()
                                    create_label="Create".to_string()
                                />
                            </div>
                        </State>
                        <State label="title only, icon cluster at right">
                            <div class="harness-frame">
                                <TopBar title="Settings".to_string()>
                                    <KebabButton />
                                    <Avatar name="Ada Field".to_string() size="small" />
                                </TopBar>
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>
            <Card id="5" title="Settings sidebar">
                {move || {
                    view! {
                        <State label="User / Workspace / Other groups; Profile active">
                            <div class="harness-frame" style="height: 340px">
                                <SettingsSidebar
                                    groups=vec![
                                        SidebarGroup::titled(
                                            "User",
                                            vec![
                                                SidebarListItem::new("profile", "Profile").icon("user"),
                                                SidebarListItem::new("appearance", "Appearance")
                                                    .icon("spark"),
                                                SidebarListItem::new("notifications", "Notifications")
                                                    .icon("bell"),
                                            ],
                                        ),
                                        SidebarGroup::titled(
                                            "Workspace",
                                            vec![
                                                SidebarListItem::new("general", "General").icon("sliders"),
                                                SidebarListItem::new("members", "Members").icon("user"),
                                                SidebarListItem::new("billing", "Billing").icon("card"),
                                            ],
                                        ),
                                        SidebarGroup::titled(
                                            "Other",
                                            vec![
                                                SidebarListItem::new("developers", "Developers")
                                                    .icon("code"),
                                                SidebarListItem::new("about", "About").icon("help"),
                                            ],
                                        ),
                                    ]
                                    active_id="profile".to_string()
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>
            <Card id="6" title="Record tab bar">
                {move || {
                    view! {
                        <State label="Timeline active (default)">
                            <RecordTabBar
                                tabs=tabs()
                                active=Signal::derive(move || "timeline".to_string())
                            />
                        </State>
                        <State label="interactive — click to switch">
                            <RecordTabBar
                                tabs=tabs()
                                active=tab.into()
                                on_select=Callback::new(move |id: String| set_tab.set(id))
                            />
                        </State>
                    }
                    .into_any()
                }}
            </Card>
            <Card id="7" title="Create menu modal">
                {move || view! { <Card7Body /> }.into_any()}
            </Card>
            <Card id="8" title="Workspace switcher">
                {move || {
                    view! {
                        <State label="closed form (click to open the menu — provisional)">
                            <div style="max-width: 232px">
                                <WorkspaceSwitcher
                                    name="Northwind Studio".to_string()
                                    workspaces=vec![
                                        WorkspaceOption {
                                            id: "w1".to_string(),
                                            name: "Northwind Studio".to_string(),
                                        },
                                        WorkspaceOption {
                                            id: "w2".to_string(),
                                            name: "Field Notes".to_string(),
                                        },
                                        WorkspaceOption {
                                            id: "w3".to_string(),
                                            name: "Archive".to_string(),
                                        },
                                    ]
                                    current_id="w1".to_string()
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="9" title="Primary button">
                {move || {
                    view! {
                        <State label="default / with icon / disabled / full width">
                            <div class="harness-row">
                                <PrimaryButton>"Create"</PrimaryButton>
                                <PrimaryButton icon="plus">"New Field"</PrimaryButton>
                                <PrimaryButton disabled=true>"Create"</PrimaryButton>
                            </div>
                            <div style="max-width: 260px">
                                <PrimaryButton full_width=true>"Save changes"</PrimaryButton>
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="10" title="Secondary button">
                {move || {
                    view! {
                        <State label="beside the primary (hierarchy) / with icon / disabled">
                            <div class="harness-row">
                                <SecondaryButton>"Cancel"</SecondaryButton>
                                <PrimaryButton>"Create"</PrimaryButton>
                            </div>
                            <div class="harness-row">
                                <SecondaryButton icon="export">"Export"</SecondaryButton>
                                <SecondaryButton disabled=true>"Cancel"</SecondaryButton>
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="11" title="Create affordance">
                {move || {
                    view! {
                        <State label="split-button form (pane headers)">
                            <div class="harness-row">
                                <CreateAffordance variant="split" label="New".to_string() />
                            </div>
                        </State>
                        <State label="table-foot row form">
                            <div
                                class="harness-frame"
                                style="min-height: 0; display: block; padding: var(--space-1)"
                            >
                                <CreateAffordance variant="row" label="New".to_string() />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="12" title="Kebab / ellipsis button">
                {move || {
                    view! {
                        <State label="horizontal and vertical; the first carries a menu (click to open)">
                            <div class="harness-row">
                                <KebabButton>
                                    <button type="button">"Rename"</button>
                                    <button type="button">"Duplicate"</button>
                                    <button type="button">"Delete"</button>
                                </KebabButton>
                                <KebabButton orientation="vertical" />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="13" title="Avatar">
                {move || {
                    view! {
                        <State label="initial form, several hues, three sizes">
                            <div class="harness-row">
                                <Avatar name="Ada Field".to_string() size="medium" />
                                <Avatar name="Northwind Studio".to_string() size="medium" />
                                <Avatar name="June Park".to_string() size="small" />
                                <Avatar name="Tom Reyes".to_string() size="inline" />
                                <Avatar name="Ada Field".to_string() size="inline" />
                            </div>
                        </State>
                        <State label="photo form">
                            <div class="harness-row">
                                <Avatar
                                    name="Ada Field".to_string()
                                    kind="photo"
                                    size="medium"
                                    src=PHOTO_SRC.to_string()
                                />
                                <Avatar
                                    name="Ada Field".to_string()
                                    kind="photo"
                                    size="small"
                                    src=PHOTO_SRC.to_string()
                                />
                            </div>
                        </State>
                        <State label="agent logo form">
                            <div class="harness-row">
                                <Avatar name="Intendant Agent".to_string() kind="logo" size="medium" />
                                <Avatar name="Intendant Agent".to_string() kind="logo" size="small" />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="14" title="Stage / status pill">
                {move || {
                    view! {
                        <State label="opportunity stages 1–5">
                            <div class="harness-row">
                                <StagePill label="New".to_string() tone_class="stage-1" />
                                <StagePill label="Screening".to_string() tone_class="stage-2" />
                                <StagePill label="Meeting".to_string() tone_class="stage-3" />
                                <StagePill label="Proposal".to_string() tone_class="stage-4" />
                                <StagePill label="Customer".to_string() tone_class="stage-5" />
                            </div>
                        </State>
                        <State label="task statuses">
                            <div class="harness-row">
                                <StagePill label="In progress".to_string() tone_class="info" />
                                <StagePill label="Not Started".to_string() tone_class="neutral" />
                                <StagePill label="Completed".to_string() tone_class="success" />
                                <StagePill label="Canceled".to_string() tone_class="danger" />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="15" title="Record chip">
                {move || {
                    view! {
                        <State label="initial-tile form in three contexts: bare, table cell, relation list">
                            <div class="harness-row">
                                <RecordChip name="Airbnb".to_string() />
                                <RecordChip name="Northwind Studio".to_string() />
                            </div>
                            <div
                                class="harness-frame"
                                style="min-height: 0; display: block; padding: var(--space-2) var(--space-3)"
                            >
                                <RecordChip name="Anthropic".to_string() />
                                <span style="color: var(--color-text-tertiary); font-size: var(--text-sm); margin-left: var(--space-4)">
                                    "anthropic.com"
                                </span>
                            </div>
                            <div style="display: flex; flex-direction: column; gap: var(--space-1)">
                                <RecordChip name="Figma".to_string() />
                                <RecordChip name="Stripe".to_string() />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="16" title="Illustrated / full-page empty state">
                {move || {
                    view! {
                        <State label="Tasks surface copy">
                            <div class="harness-frame">
                                <EmptyStateFull
                                    headline="Add your first Task".to_string()
                                    copy="Tasks keep work visible: a status, a priority, and an owner for everything your team takes on."
                                        .to_string()
                                    cta_label="Create Task".to_string()
                                />
                            </div>
                        </State>
                        <State label="Agents surface copy">
                            <div class="harness-frame">
                                <EmptyStateFull
                                    headline="Add your first Agent".to_string()
                                    copy="Agents work inside this workspace under the same permissions as the people who sponsor them."
                                        .to_string()
                                    cta_label="Create Agent".to_string()
                                />
                            </div>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <Card id="17" title="Inline empty text">
                {move || {
                    view! {
                        <State label="in a section">
                            <div
                                class="harness-frame"
                                style="min-height: 0; display: block; padding: var(--space-3)"
                            >
                                <InlineEmptyText>"No relations found"</InlineEmptyText>
                            </div>
                        </State>
                        <State label="in a calendar section">
                            <InlineEmptyText>"No upcoming events"</InlineEmptyText>
                        </State>
                    }
                    .into_any()
                }}
            </Card>

            <div data-theme=move || modal_theme.get() style="display: contents">
                <CreateMenuModal
                    open=create_open
                    types=create_types()
                    on_close=Callback::new(move |_| set_create_open.set(false))
                    on_pick=Callback::new(move |_| set_create_open.set(false))
                />
            </div>
            <p style="color: #fff; font-size: 13px; margin: 0">
                <Icon name="check" size=13 />
                " Harness end — every ported state above is rendered from production tokens."
            </p>
        </div>
    }
}
