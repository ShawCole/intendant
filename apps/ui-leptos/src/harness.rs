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
use leptos::prelude::*;

const PHOTO_SRC: &str = "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 40'><rect width='40' height='40' fill='%23dbe7ff'/><circle cx='20' cy='16' r='7' fill='%232b4a9e'/><path d='M6 40c2-8 7-11 14-11s12 3 14 11z' fill='%232b4a9e'/></svg>";

#[component]
fn Themed(theme: &'static str, children: Children) -> impl IntoView {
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
fn NotYetPorted(phase: &'static str) -> impl IntoView {
    view! {
        <State label="not yet ported">
            <InlineEmptyText>{format!("Ports in {phase} — graded then.")}</InlineEmptyText>
        </State>
    }
}

#[component]
pub fn HarnessApp() -> impl IntoView {
    view! {
        <div class="harness-page">
            <h1>"Component harness — Stage 1 (shell & primitives) — Leptos port"</h1>

            <Card id="1" title="App shell: icon rail + sidebar">
                {move || view! { <NotYetPorted phase="Phase 3 (shell port)" /> }.into_any()}
            </Card>
            <Card id="2" title="Pane sidebar">
                {move || view! { <NotYetPorted phase="Phase 3 (shell port)" /> }.into_any()}
            </Card>
            <Card id="3" title="Breadcrumb trail">
                {move || view! { <NotYetPorted phase="Phase 2 (component port)" /> }.into_any()}
            </Card>
            <Card id="4" title="Top bar (standard)">
                {move || view! { <NotYetPorted phase="Phase 2 (component port)" /> }.into_any()}
            </Card>
            <Card id="5" title="Settings sidebar">
                {move || view! { <NotYetPorted phase="Phase 2 (component port)" /> }.into_any()}
            </Card>
            <Card id="6" title="Record tab bar">
                {move || view! { <NotYetPorted phase="Phase 2 (component port)" /> }.into_any()}
            </Card>
            <Card id="7" title="Create menu modal">
                {move || view! { <NotYetPorted phase="Phase 2 (component port)" /> }.into_any()}
            </Card>
            <Card id="8" title="Workspace switcher">
                {move || view! { <NotYetPorted phase="Phase 2 (component port)" /> }.into_any()}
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
                                <CreateAffordance variant="split" label="New" />
                            </div>
                        </State>
                        <State label="table-foot row form">
                            <div
                                class="harness-frame"
                                style="min-height: 0; display: block; padding: var(--space-1)"
                            >
                                <CreateAffordance variant="row" label="New" />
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

            <p style="color: #fff; font-size: 13px; margin: 0">
                <Icon name="check" size=13 />
                " Harness end — every ported state above is rendered from production tokens."
            </p>
        </div>
    }
}
