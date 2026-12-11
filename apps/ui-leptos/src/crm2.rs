//! Stage 2 — the CRM core loop (build cards 18–38), part 2:
//! the data table, board card and kanban board, the record
//! components (header, groups, rows, relations, page layout),
//! the slide-over panels, the composer, the rich text pair,
//! and the CRM sidebar. All generated from Field Definitions
//! via the single FieldValue renderer in crm.rs.

use crate::components::{
    Avatar, CreateAffordance, InlineEmptyText, KebabButton, PrimaryButton, RecordChip, StagePill,
};
use crate::crm::*;
use crate::icons::Icon;
use crate::shell::{RecordTab, RecordTabBar, SidebarGroup, SidebarGroups, SidebarListItem};
use leptos::prelude::*;
use serde_json::Value;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/// A repeatable view factory (footer / tab-content slots):
/// an Arc'd closure the slot's owner calls on every render.
pub type ViewFn = std::sync::Arc<dyn Fn() -> AnyView + Send + Sync>;

/// Per-type icon for field rows and table headers.
pub fn field_icon(ty: &str) -> &'static str {
    match ty {
        "Text" => "type",
        "Number" | "BigNumber" => "hash",
        "Date" => "calendar",
        "DateTime" => "clock",
        "Select" | "MultiSelect" => "chevron-down",
        "Currency" => "card",
        "Links" => "globe",
        "Emails" => "mail",
        "Phones" => "phone",
        "Actor" => "user",
        "Relation" | "MorphRelation" => "link",
        "RichText" => "document",
        "Boolean" => "check",
        "Rating" => "star",
        "Files" => "folder",
        _ => "document",
    }
}

/* -------------------------------------------- data table */
/* Card 18 — the metadata-driven table. The checked-checkbox
   state has no visual evidence in either library; it is
   token-defined and flagged (card 18). */

#[component]
pub fn DataTable(
    fields: Vec<FieldDef>,
    records: Signal<Vec<RecordData>>,
    title_field_id: String,
    #[prop(optional)] sort: Option<Signal<Option<ViewSort>>>,
    #[prop(optional)] on_sort_change: Option<Callback<Option<ViewSort>>>,
    #[prop(optional)] selected_ids: Option<Signal<Vec<String>>>,
    #[prop(optional)] on_selection_change: Option<Callback<Vec<String>>>,
    #[prop(optional)] on_open_record: Option<Callback<RecordData>>,
    #[prop(optional)] on_add_column: Option<Callback<()>>,
    #[prop(optional)] on_add_row: Option<Callback<()>>,
    #[prop(default = false)] row_numbers: bool,
    #[prop(default = false)] loading: bool,
    #[prop(optional)] banner: Option<AnyView>,
) -> impl IntoView {
    let selectable = on_selection_change.is_some();
    let fields_head = fields.clone();
    let fields_body = fields.clone();
    let fields_skel = fields.clone();
    let title_for_rows = title_field_id.clone();

    let all_selected = move || {
        let recs = records.get();
        !recs.is_empty()
            && selected_ids
                .map(|sel| recs.iter().all(|r| sel.get().contains(&r.id)))
                .unwrap_or(false)
    };

    view! {
        <div class="cmp-table-wrap">
            {banner}
            <table class="cmp-table">
                <thead>
                    <tr>
                        {row_numbers.then(|| view! { <th class="cmp-table-num">"#"</th> })}
                        {selectable
                            .then(|| {
                                view! {
                                    <th class="cmp-table-check">
                                        <input
                                            type="checkbox"
                                            prop:checked=move || all_selected()
                                            aria-label="Select all rows"
                                            on:change=move |_| {
                                                if let Some(cb) = on_selection_change {
                                                    if all_selected() {
                                                        cb.run(Vec::new());
                                                    } else {
                                                        cb.run(
                                                            records
                                                                .get_untracked()
                                                                .iter()
                                                                .map(|r| r.id.clone())
                                                                .collect(),
                                                        );
                                                    }
                                                }
                                            }
                                        />
                                    </th>
                                }
                            })}
                        {fields_head
                            .into_iter()
                            .map(|f| {
                                let f_id = f.id.clone();
                                let sort_arrow = move || {
                                    let s = sort.and_then(|sig| sig.get())?;
                                    if s.field_id != f_id {
                                        return None;
                                    }
                                    Some(
                                        view! {
                                            <span class="cmp-table-sort">
                                                {if s.dir == "asc" { "↑" } else { "↓" }}
                                            </span>
                                        },
                                    )
                                };
                                let f_click = f.id.clone();
                                view! {
                                    <th class="cmp-table-head">
                                        <button
                                            type="button"
                                            class="cmp-table-head-btn"
                                            on:click=move |_| {
                                                if let Some(cb) = on_sort_change {
                                                    let cur = sort
                                                        .and_then(|sig| sig.get_untracked());
                                                    let next = match &cur {
                                                        Some(s) if s.field_id == f_click => {
                                                            if s.dir == "asc" {
                                                                Some(ViewSort {
                                                                    field_id: f_click.clone(),
                                                                    dir: "desc",
                                                                })
                                                            } else {
                                                                None
                                                            }
                                                        }
                                                        _ => {
                                                            Some(ViewSort {
                                                                field_id: f_click.clone(),
                                                                dir: "asc",
                                                            })
                                                        }
                                                    };
                                                    cb.run(next);
                                                }
                                            }
                                        >
                                            <Icon name=field_icon(f.ty) size=13 />
                                            <span class="cmp-table-head-label">{f.label.clone()}</span>
                                            {sort_arrow}
                                        </button>
                                    </th>
                                }
                            })
                            .collect::<Vec<_>>()}
                        {on_add_column
                            .map(|cb| {
                                view! {
                                    <th class="cmp-table-addcol">
                                        <button
                                            type="button"
                                            class="cmp-table-addcol-btn"
                                            aria-label="Add column"
                                            on:click=move |_| cb.run(())
                                        >
                                            <Icon name="plus" size=14 />
                                        </button>
                                    </th>
                                }
                            })}
                    </tr>
                </thead>
                <tbody>
                    {move || {
                        if loading {
                            return (0..3)
                                .map(|_| {
                                    view! {
                                        <tr class="cmp-table-skeleton-row">
                                            {row_numbers
                                                .then(|| view! { <td class="cmp-table-num"></td> })}
                                            {selectable
                                                .then(|| view! { <td class="cmp-table-check"></td> })}
                                            {fields_skel
                                                .iter()
                                                .map(|_| {
                                                    view! {
                                                        <td>
                                                            <span class="cmp-skeleton"></span>
                                                        </td>
                                                    }
                                                })
                                                .collect::<Vec<_>>()}
                                            {on_add_column.map(|_| view! { <td></td> })}
                                        </tr>
                                    }
                                })
                                .collect::<Vec<_>>()
                                .into_any();
                        }
                        records
                            .get()
                            .into_iter()
                            .enumerate()
                            .map(|(ri, r)| {
                                let is_selected = selected_ids
                                    .map(|sel| sel.get().contains(&r.id))
                                    .unwrap_or(false);
                                let r_for_toggle = r.clone();
                                let title = record_title(&r, &title_for_rows);
                                let title_aria = title.clone();
                                view! {
                                    <tr class=if is_selected {
                                        "cmp-table-row cmp-table-row-selected"
                                    } else {
                                        "cmp-table-row"
                                    }>
                                        {row_numbers
                                            .then(|| {
                                                view! { <td class="cmp-table-num">{ri + 1}</td> }
                                            })}
                                        {selectable
                                            .then(|| {
                                                view! {
                                                    <td class="cmp-table-check">
                                                        <input
                                                            type="checkbox"
                                                            prop:checked=is_selected
                                                            aria-label=format!("Select {title_aria}")
                                                            on:change=move |_| {
                                                                if let (Some(sel), Some(cb)) = (
                                                                    selected_ids,
                                                                    on_selection_change,
                                                                ) {
                                                                    let mut next = sel.get_untracked();
                                                                    if next.contains(&r_for_toggle.id) {
                                                                        next.retain(|x| x != &r_for_toggle.id);
                                                                    } else {
                                                                        next.push(
                                                                            r_for_toggle.id.clone(),
                                                                        );
                                                                    }
                                                                    cb.run(next);
                                                                }
                                                            }
                                                        />
                                                    </td>
                                                }
                                            })}
                                        {fields_body
                                            .iter()
                                            .map(|f| {
                                                let is_title = f.id == title_for_rows;
                                                let cell_value = r.get(&f.id);
                                                let r_open = r.clone();
                                                let f_clone = f.clone();
                                                view! {
                                                    <td class="cmp-table-cell">
                                                        {if is_title {
                                                            match on_open_record {
                                                                Some(cb) => {
                                                                    view! {
                                                                        <RecordChip
                                                                            name=title.clone()
                                                                            on_click=Callback::new(move |_| {
                                                                                cb.run(r_open.clone())
                                                                            })
                                                                        />
                                                                    }
                                                                        .into_any()
                                                                }
                                                                None => {
                                                                    view! { <RecordChip name=title.clone() /> }
                                                                        .into_any()
                                                                }
                                                            }
                                                        } else {
                                                            match on_open_record {
                                                                Some(cb) => {
                                                                    view! {
                                                                        <FieldValue
                                                                            field=f_clone.clone()
                                                                            value=cell_value.clone()
                                                                            on_open_record=Callback::new(move |id: String| {
                                                                                if let Some(target) = records
                                                                                    .get_untracked()
                                                                                    .into_iter()
                                                                                    .find(|x| x.id == id)
                                                                                {
                                                                                    cb.run(target);
                                                                                }
                                                                            })
                                                                        />
                                                                    }
                                                                        .into_any()
                                                                }
                                                                None => {
                                                                    view! {
                                                                        <FieldValue
                                                                            field=f_clone
                                                                            value=cell_value
                                                                        />
                                                                    }
                                                                        .into_any()
                                                                }
                                                            }
                                                        }}
                                                    </td>
                                                }
                                            })
                                            .collect::<Vec<_>>()}
                                        {on_add_column.map(|_| view! { <td></td> })}
                                    </tr>
                                }
                            })
                            .collect::<Vec<_>>()
                            .into_any()
                    }}
                </tbody>
            </table>
            {on_add_row
                .map(|cb| {
                    view! {
                        <CreateAffordance variant="row" label="New".to_string() on_create=cb />
                    }
                })}
        </div>
    }
}

/* ------------------------------------------- board card */
/* Card 22 — a record rendered in miniature: its fields are
   the board view's configured fields. Opening the card opens
   the record. */

#[component]
pub fn BoardCard(
    record: RecordData,
    fields: Vec<FieldDef>,
    title_field_id: String,
    #[prop(optional)] on_open: Option<Callback<RecordData>>,
    #[prop(default = false)] draggable: bool,
    #[prop(optional)] on_drag_start: Option<Callback<RecordData>>,
) -> impl IntoView {
    let shown: Vec<FieldDef> = fields
        .into_iter()
        .filter(|f| f.id != title_field_id)
        .collect();
    let title = record_title(&record, &title_field_id);
    let rec_open = record.clone();
    let rec_key = record.clone();
    let rec_drag = record.clone();
    view! {
        <div
            class="cmp-board-card"
            draggable=draggable.to_string()
            role=on_open.map(|_| "button")
            tabindex=on_open.map(|_| "0")
            on:dragstart=move |_| {
                if let Some(cb) = on_drag_start {
                    cb.run(rec_drag.clone());
                }
            }
            on:click=move |_| {
                if let Some(cb) = on_open {
                    cb.run(rec_open.clone());
                }
            }
            on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                if ev.key() == "Enter" {
                    if let Some(cb) = on_open {
                        cb.run(rec_key.clone());
                    }
                }
            }
        >
            <div class="cmp-board-card-head">
                <span class="cmp-board-card-title">{title}</span>
                <span class="cmp-board-grip" aria-hidden="true">
                    <Icon name="dots-vertical" size=13 />
                </span>
            </div>
            {shown
                .into_iter()
                .filter_map(|f| {
                    let v = record.get(&f.id);
                    if is_empty_value(&v) {
                        return None;
                    }
                    Some(
                        view! {
                            <div class="cmp-board-field">
                                <span class="cmp-board-field-label">{f.label.clone()}</span>
                                <FieldValue field=f value=v />
                            </div>
                        },
                    )
                })
                .collect::<Vec<_>>()}
        </div>
    }
}

/* ------------------------------------------ kanban board */
/* Card 21 — a view over the same records as the table,
   grouped by a Select/Stage field. Drag is the invocation
   this product ships (a build decision, gap #24). */

#[component]
pub fn KanbanBoard(
    group_field: FieldDef,
    records: Signal<Vec<RecordData>>,
    card_fields: Vec<FieldDef>,
    title_field_id: String,
    on_move: Callback<(RecordData, String)>,
    #[prop(optional)] on_open_record: Option<Callback<RecordData>>,
    #[prop(optional)] on_add_in_column: Option<Callback<String>>,
) -> impl IntoView {
    let (drag_id, set_drag_id) = signal(Option::<String>::None);
    let (over_stage, set_over_stage) = signal(Option::<String>::None);
    let stages = group_field.options.clone();
    let shown_card_fields: Vec<FieldDef> = card_fields
        .iter()
        .filter(|f| f.id != group_field.id)
        .cloned()
        .collect();
    let money_field = card_fields.iter().find(|f| f.ty == "Currency").cloned();
    let group_id = group_field.id.clone();

    view! {
        <div class="cmp-board">
            {stages
                .into_iter()
                .map(|stage| {
                    let stage_value = stage.value.clone();
                    let stage_value_drop = stage.value.clone();
                    let stage_value_over = stage.value.clone();
                    let stage_value_leave = stage.value.clone();
                    let group_id_col = group_id.clone();
                    let shown = shown_card_fields.clone();
                    let money = money_field.clone();
                    let title_col = title_field_id.clone();
                    let stage_add_value = stage.value.clone();
                    view! {
                        <div
                            class=move || {
                                if over_stage.get().as_deref() == Some(stage_value_over.as_str()) {
                                    "cmp-board-col cmp-board-col-over"
                                } else {
                                    "cmp-board-col"
                                }
                            }
                            on:dragover=move |ev: leptos::ev::DragEvent| {
                                ev.prevent_default();
                                set_over_stage.set(Some(stage_value.clone()));
                            }
                            on:dragleave=move |_| {
                                if over_stage.get_untracked().as_deref()
                                    == Some(stage_value_leave.as_str())
                                {
                                    set_over_stage.set(None);
                                }
                            }
                            on:drop=move |ev: leptos::ev::DragEvent| {
                                ev.prevent_default();
                                let rec = drag_id
                                    .get_untracked()
                                    .and_then(|id| {
                                        records
                                            .get_untracked()
                                            .into_iter()
                                            .find(|r| r.id == id)
                                    });
                                set_over_stage.set(None);
                                set_drag_id.set(None);
                                if let Some(rec) = rec {
                                    on_move.run((rec, stage_value_drop.clone()));
                                }
                            }
                        >
                            {move || {
                                let recs = records.get();
                                let in_stage: Vec<RecordData> = recs
                                    .iter()
                                    .filter(|r| {
                                        r.get(&group_id_col).as_str().unwrap_or("")
                                            == stage.value
                                    })
                                    .cloned()
                                    .collect();
                                let col_empty = in_stage.is_empty();
                                let total = money.as_ref().and_then(|mf| {
                                    let mut micros: i64 = 0;
                                    let mut seen = false;
                                    for r in &in_stage {
                                        if let Value::Object(o) = r.get(&mf.id) {
                                            if let Some(m) = o
                                                .get("micros")
                                                .and_then(|m| m.as_i64())
                                            {
                                                micros += m;
                                                seen = true;
                                            }
                                        }
                                    }
                                    seen.then(|| {
                                        format_currency(
                                            &serde_json::json!({ "micros": micros, "code": "USD" }),
                                        )
                                    })
                                });
                                view! {
                                    <div class="cmp-board-col-head">
                                        <StagePill
                                            label=stage.label.clone()
                                            tone_class=format!(
                                                "stage-{}",
                                                stage.stage.unwrap_or(3),
                                            )
                                        />
                                        <span class="cmp-board-col-count">{in_stage.len()}</span>
                                        {total
                                            .map(|t| {
                                                view! {
                                                    <span class="cmp-board-col-total">{t}</span>
                                                }
                                            })}
                                    </div>
                                    <div class="cmp-board-col-body">
                                        {in_stage
                                            .into_iter()
                                            .map(|r| {
                                                match on_open_record {
                                                    Some(cb) => {
                                                        view! {
                                                            <BoardCard
                                                                record=r
                                                                fields=shown.clone()
                                                                title_field_id=title_col.clone()
                                                                draggable=true
                                                                on_drag_start=Callback::new(move |rec: RecordData| {
                                                                    set_drag_id.set(Some(rec.id.clone()));
                                                                })
                                                                on_open=cb
                                                            />
                                                        }
                                                            .into_any()
                                                    }
                                                    None => {
                                                        view! {
                                                            <BoardCard
                                                                record=r
                                                                fields=shown.clone()
                                                                title_field_id=title_col.clone()
                                                                draggable=true
                                                                on_drag_start=Callback::new(move |rec: RecordData| {
                                                                    set_drag_id.set(Some(rec.id.clone()));
                                                                })
                                                            />
                                                        }
                                                            .into_any()
                                                    }
                                                }
                                            })
                                            .collect::<Vec<_>>()}
                                        {col_empty
                                            .then(|| {
                                                view! {
                                                    <p class="cmp-board-col-empty">"No records"</p>
                                                }
                                            })}
                                    </div>
                                }
                            }}
                            {on_add_in_column
                                .map(|cb| {
                                    let stage_add = stage_add_value.clone();
                                    view! {
                                        <CreateAffordance
                                            variant="row"
                                            label="New".to_string()
                                            on_create=Callback::new(move |_| {
                                                cb.run(stage_add.clone())
                                            })
                                        />
                                    }
                                })}
                        </div>
                    }
                })
                .collect::<Vec<_>>()}
        </div>
    }
}

/* ------------------------------------------ record header */
/* Card 24 — logo/initial tile + record name; quick-action
   chips; the "Last interacted" meta line. Settled attribution
   renders in the same meta line (design brief). */

#[derive(Clone, PartialEq)]
pub struct Attribution {
    pub actor_name: String,
    /// "person" | "agent"
    pub actor_kind: &'static str,
    pub detail: Option<String>,
}

#[derive(Clone, PartialEq)]
pub struct QuickAction {
    pub label: String,
    pub icon: Option<&'static str>,
}

#[component]
pub fn RecordHeader(
    name: String,
    #[prop(optional)] logo_src: Option<String>,
    #[prop(optional)] meta: Option<String>,
    #[prop(optional)] attribution: Option<Attribution>,
    #[prop(optional)] quick_actions: Option<Vec<QuickAction>>,
) -> impl IntoView {
    let tile = match &logo_src {
        Some(src) => view! { <img class="cmp-record-logo" src=src.clone() alt="" /> }.into_any(),
        None => {
            let first = crate::components::initials_of(&name)
                .chars()
                .take(1)
                .collect::<String>();
            view! {
                <span class=format!(
                    "cmp-record-tile cmp-hue-{}",
                    crate::components::hue_index(&name),
                )>{first}</span>
            }
            .into_any()
        }
    };
    let has_meta_row = meta.is_some() || attribution.is_some();
    view! {
        <div class="cmp-record-header">
            <div class="cmp-record-title-row">
                {tile}
                <h2 class="cmp-record-name">{name}</h2>
            </div>
            {has_meta_row
                .then(|| {
                    let meta_text = meta.clone().unwrap_or_default();
                    view! {
                        <p class="cmp-record-meta">
                            {meta_text}
                            {attribution
                                .map(|a| {
                                    view! {
                                        <span class="cmp-record-attribution">
                                            {if meta.is_some() { " · " } else { "" }}
                                            "Last touched by "
                                            <Avatar
                                                name=a.actor_name.clone()
                                                size="inline"
                                                kind=if a.actor_kind == "agent" {
                                                    "logo"
                                                } else {
                                                    "initial"
                                                }
                                            />
                                            {" "}
                                            {a.actor_name.clone()}
                                            {a
                                                .detail
                                                .map(|d| format!(" — {d}"))
                                                .unwrap_or_default()}
                                        </span>
                                    }
                                })}
                        </p>
                    }
                })}
            {quick_actions
                .filter(|q| !q.is_empty())
                .map(|actions| {
                    view! {
                        <div class="cmp-record-actions">
                            {actions
                                .into_iter()
                                .map(|a| {
                                    view! {
                                        <button type="button" class="cmp-quick-chip">
                                            {a
                                                .icon
                                                .map(|icon| view! { <Icon name=icon size=13 /> })}
                                            {a.label.clone()}
                                        </button>
                                    }
                                })
                                .collect::<Vec<_>>()}
                        </div>
                    }
                })}
        </div>
    }
}

/* -------------------------------------- field group section */
/* Card 25 — a collapsible group under a chevron heading.
   The collapsed state is provisional (implied, not evidenced). */

#[component]
pub fn FieldGroupSection(
    title: String,
    #[prop(default = true)] default_open: bool,
    children: ChildrenFn,
) -> impl IntoView {
    let (open, set_open) = signal(default_open);
    view! {
        <section class="cmp-field-group">
            <button
                type="button"
                class="cmp-field-group-head"
                aria-expanded=move || open.get().to_string()
                on:click=move |_| set_open.update(|v| *v = !*v)
            >
                {move || {
                    view! {
                        <Icon
                            name=if open.get() { "chevron-down" } else { "chevron-right" }
                            size=13
                        />
                    }
                }}
                {title}
            </button>
            {move || open.get().then(|| view! { <div class="cmp-field-group-body">{children()}</div> })}
        </section>
    }
}

/* ---------------------------------------------- field row */
/* Card 26 — icon + label at left; value at right; grey
   placeholder when empty. Edit-in-place is provisional. */

#[component]
pub fn FieldRow(
    field: FieldDef,
    value: Value,
    #[prop(default = false)] editable: bool,
    #[prop(optional)] on_commit: Option<Callback<Value>>,
    #[prop(optional)] on_open_record: Option<Callback<String>>,
) -> impl IntoView {
    let (editing, set_editing) = signal(false);
    let empty = is_empty_value(&value);
    let field_for_editor = field.clone();
    let value_for_editor = value.clone();
    view! {
        <div class="cmp-field-row">
            <span class="cmp-field-row-label">
                <Icon name=field_icon(field.ty) size=13 />
                {field.label.clone()}
            </span>
            <span
                class=if editable {
                    "cmp-field-row-value cmp-field-row-editable"
                } else {
                    "cmp-field-row-value"
                }
                title=editable.then_some("Click to edit")
                on:click=move |_| {
                    if editable && !editing.get_untracked() {
                        set_editing.set(true);
                    }
                }
            >
                {move || {
                    if editing.get() {
                        if let Some(cb) = on_commit {
                            return view! {
                                <FieldEditor
                                    field=field_for_editor.clone()
                                    value=value_for_editor.clone()
                                    auto_focus=true
                                    on_commit=Callback::new(move |v: Value| {
                                        set_editing.set(false);
                                        cb.run(v);
                                    })
                                />
                            }
                            .into_any();
                        }
                    }
                    if empty {
                        view! { <span class="cmp-field-placeholder">"Empty"</span> }.into_any()
                    } else {
                        match on_open_record {
                            Some(cb) => {
                                view! {
                                    <FieldValue
                                        field=field.clone()
                                        value=value.clone()
                                        on_open_record=cb
                                    />
                                }
                                    .into_any()
                            }
                            None => {
                                view! {
                                    <FieldValue field=field.clone() value=value.clone() />
                                }
                                    .into_any()
                            }
                        }
                    }
                }}
            </span>
        </div>
    }
}

/* ----------------------------------------- relation section */
/* Card 27 — relations are bidirectional: a link stored once
   is viewed from both ends. */

#[component]
pub fn RelationSection(
    title: String,
    records: Vec<LinkedRecord>,
    #[prop(optional)] on_open_record: Option<Callback<String>>,
    #[prop(optional)] on_add: Option<Callback<()>>,
) -> impl IntoView {
    let empty_label = format!("No {} linked yet", title.to_lowercase());
    view! {
        <section class="cmp-relation">
            <div class="cmp-relation-head">
                <span class="cmp-relation-title">{title.clone()}</span>
                <span class="cmp-relation-tools">
                    {on_add
                        .map(|cb| {
                            view! {
                                <button
                                    type="button"
                                    class="cmp-relation-tool"
                                    aria-label=format!("Add to {title}")
                                    on:click=move |_| cb.run(())
                                >
                                    <Icon name="plus" size=13 />
                                </button>
                            }
                        })}
                    <button
                        type="button"
                        class="cmp-relation-tool"
                        aria-label=format!("Open {title} in full")
                    >
                        <Icon name="export" size=13 />
                    </button>
                </span>
            </div>
            {if records.is_empty() {
                view! { <InlineEmptyText>{empty_label}</InlineEmptyText> }.into_any()
            } else {
                view! {
                    <div class="cmp-relation-chips">
                        {records
                            .into_iter()
                            .map(|r| {
                                let id = r.id.clone();
                                match on_open_record {
                                    Some(cb) => {
                                        view! {
                                            <RecordChip
                                                name=r.name
                                                on_click=Callback::new(move |_| {
                                                    cb.run(id.clone())
                                                })
                                            />
                                        }
                                            .into_any()
                                    }
                                    None => view! { <RecordChip name=r.name /> }.into_any(),
                                }
                            })
                            .collect::<Vec<_>>()}
                    </div>
                }
                    .into_any()
            }}
        </section>
    }
}

/* --------------------------------- record icon action cluster */
/* Card 29 — comment, favourite, previous/next, kebab. The
   favourite's filled state and the disabled-at-list-ends
   state are token/spec-defined, flagged. */

#[component]
pub fn RecordIconCluster(
    #[prop(optional)] favourite: Option<Signal<bool>>,
    #[prop(optional)] on_toggle_favourite: Option<Callback<()>>,
    #[prop(optional)] on_comment: Option<Callback<()>>,
    #[prop(optional)] comment_count: Option<u32>,
    #[prop(optional)] on_prev: Option<Callback<()>>,
    #[prop(optional)] on_next: Option<Callback<()>>,
    #[prop(default = false)] has_prev: bool,
    #[prop(default = false)] has_next: bool,
) -> impl IntoView {
    let fav = move || favourite.map(|s| s.get()).unwrap_or(false);
    view! {
        <span class="cmp-icon-cluster">
            <button
                type="button"
                class="cmp-icon-btn"
                aria-label="Comments"
                on:click=move |_| {
                    if let Some(cb) = on_comment {
                        cb.run(());
                    }
                }
            >
                <Icon name="chat" size=15 />
                {comment_count
                    .filter(|n| *n > 0)
                    .map(|n| view! { <span class="cmp-icon-count">{n}</span> })}
            </button>
            <button
                type="button"
                class=move || {
                    if fav() { "cmp-icon-btn cmp-icon-btn-active" } else { "cmp-icon-btn" }
                }
                aria-label=move || {
                    if fav() { "Remove from favourites" } else { "Add to favourites" }
                }
                aria-pressed=move || fav().to_string()
                on:click=move |_| {
                    if let Some(cb) = on_toggle_favourite {
                        cb.run(());
                    }
                }
            >
                {move || {
                    view! {
                        <Icon name=if fav() { "heart-filled" } else { "heart" } size=15 />
                    }
                }}
            </button>
            <button
                type="button"
                class="cmp-icon-btn"
                aria-label="Previous record"
                disabled=!has_prev
                on:click=move |_| {
                    if let Some(cb) = on_prev {
                        cb.run(());
                    }
                }
            >
                <Icon name="chevron-left" size=15 />
            </button>
            <button
                type="button"
                class="cmp-icon-btn"
                aria-label="Next record"
                disabled=!has_next
                on:click=move |_| {
                    if let Some(cb) = on_next {
                        cb.run(());
                    }
                }
            >
                <Icon name="chevron-right" size=15 />
            </button>
            <KebabButton />
        </span>
    }
}

/* ------------------------------------- record page layout */
/* Card 23 — left column = header, field groups, relations;
   right = the record tab bar over tabbed content; the icon
   cluster sits at top-right. */

#[component]
pub fn RecordPageLayout(
    header: AnyView,
    left: AnyView,
    tabs: Vec<RecordTab>,
    active_tab: Signal<String>,
    on_tab_select: Callback<String>,
    tab_content: ViewFn,
    #[prop(optional)] actions: Option<AnyView>,
) -> impl IntoView {
    view! {
        <div class="cmp-record-page">
            <div class="cmp-record-main">
                {header}
                <div class="cmp-record-fields">{left}</div>
            </div>
            <div class="cmp-record-side">
                <div class="cmp-record-side-head">
                    <RecordTabBar
                        tabs=tabs
                        active=active_tab
                        on_select=Callback::new(move |id: String| on_tab_select.run(id))
                    />
                    {actions}
                </div>
                <div class="cmp-record-tab-body">{move || tab_content()}</div>
            </div>
        </div>
    }
}

/* ---------------------------------------------- slide-over */
/* The shared right-hand slide-over shell behind cards 28
   and 35. The panel is an overlay; the list never unmounts
   beneath it. */

#[component]
pub fn SlideOver(
    open: Signal<bool>,
    title: String,
    icon: Option<&'static str>,
    on_close: Callback<()>,
    #[prop(optional)] footer: Option<ViewFn>,
    #[prop(default = false)] wide: bool,
    children: ChildrenFn,
) -> impl IntoView {
    // Escape closes while open (one listener for the panel's
    // life, acting only while open).
    let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    Effect::new(move |_| {
        let alive_handler = alive.clone();
        let document = web_sys::window()
            .expect("browser window")
            .document()
            .expect("browser document");
        let cb = Closure::wrap(Box::new(move |ev: web_sys::KeyboardEvent| {
            if !alive_handler.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            if open.get_untracked() && ev.key() == "Escape" {
                on_close.run(());
            }
        }) as Box<dyn Fn(web_sys::KeyboardEvent)>);
        let _ = document
            .add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
        // The listener itself is forgotten (leaked) by
        // design, but it goes inert on disposal: firing on
        // disposed signals after unmount traps the app.
        let alive_cleanup = alive.clone();
        on_cleanup(move || {
            alive_cleanup.store(false, std::sync::atomic::Ordering::Relaxed);
        });
        cb.forget();
    });

    let title_for_aria = title.clone();
    view! {
        {move || {
            if !open.get() {
                return None;
            }
            Some(
                view! {
                    <div
                        class="cmp-slideover-scrim"
                        on:mousedown=move |ev: leptos::ev::MouseEvent| {
                            let target = ev.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok());
                            let current = ev
                                .current_target()
                                .and_then(|t| t.dyn_into::<web_sys::Node>().ok());
                            if let (Some(t), Some(c)) = (target, current) {
                                if t.is_same_node(Some(&c)) {
                                    on_close.run(());
                                }
                            }
                        }
                    >
                        <div
                            class=if wide {
                                "cmp-slideover cmp-slideover-wide"
                            } else {
                                "cmp-slideover"
                            }
                            role="dialog"
                            aria-modal="true"
                            aria-label=title_for_aria.clone()
                        >
                            <div class="cmp-slideover-head">
                                <span class="cmp-slideover-title">
                                    {icon.map(|i| view! { <Icon name=i size=15 /> })}
                                    {title.clone()}
                                </span>
                                <button
                                    type="button"
                                    class="cmp-icon-btn"
                                    aria-label="Close panel"
                                    on:click=move |_| on_close.run(())
                                >
                                    <Icon name="x" size=15 />
                                </button>
                            </div>
                            <div class="cmp-slideover-body">{children()}</div>
                            {footer
                                .clone()
                                .map(|f| {
                                    view! { <div class="cmp-slideover-foot">{f()}</div> }
                                })}
                        </div>
                    </div>
                },
            )
        }}
    }
}

/* Card 28 — the record side panel: the record page's content
   compressed into the slide-over. Its dark form is
   token-derived and unevidenced — provisional. */
#[component]
pub fn RecordSidePanel(
    open: Signal<bool>,
    title: String,
    on_close: Callback<()>,
    children: ChildrenFn,
) -> impl IntoView {
    view! {
        <SlideOver open=open title=title icon=None on_close=on_close wide=true>
            {children()}
        </SlideOver>
    }
}

/* --------------------------------- create record side panel */
/* Card 35 — the field form generated from the object's Field
   Definitions; submit pinned at the bottom with its
   Ctrl+Enter annotation. Its dark form and validation-error
   state are unevidenced — the error treatment is the
   product's inline form error, flagged. */

#[component]
pub fn CreateRecordPanel(
    open: Signal<bool>,
    object_name: String,
    #[prop(optional)] icon: Option<&'static str>,
    fields: Vec<FieldDef>,
    on_close: Callback<()>,
    on_submit: Callback<HashMap<String, Value>>,
    #[prop(optional)] error: Option<String>,
) -> impl IntoView {
    let values = RwSignal::new(HashMap::<String, Value>::new());
    // Reset to empty values whenever the panel opens.
    Effect::new(move |prev: Option<bool>| {
        let is_open = open.get();
        if is_open && prev != Some(true) {
            values.set(HashMap::new());
        }
        is_open
    });
    let submit = std::sync::Arc::new(move || on_submit.run(values.get_untracked()));
    view! {
        <SlideOver
            open=open
            title=format!("New {object_name}")
            icon=icon
            on_close=on_close
            footer={
                let submit = submit.clone();
                std::sync::Arc::new(move || {
                    let submit = submit.clone();
                    view! {
                        <>
                            <span class="cmp-create-hint">
                                <kbd>"Ctrl"</kbd>
                                {" "}
                                <kbd>"↵"</kbd>
                                {" to create"}
                            </span>
                            <PrimaryButton
                                icon="plus"
                                on_click=Callback::new(move |_| submit())
                            >
                                "Create"
                            </PrimaryButton>
                        </>
                    }
                        .into_any()
                }) as ViewFn
            }
        >
            <div
                class="cmp-create-form"
                on:keydown={
                    let submit = submit.clone();
                    move |ev: leptos::ev::KeyboardEvent| {
                        if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) {
                            ev.prevent_default();
                            submit();
                        }
                    }
                }
            >
                {error
                    .clone()
                    .map(|e| view! { <p class="cmp-form-error">{e}</p> })}
                {fields
                    .iter()
                    .map(|f| {
                        view! {
                            <div class="cmp-create-field">
                                <CreateFieldControl field=f.clone() values=values />
                            </div>
                        }
                    })
                    .collect::<Vec<_>>()}
                <button type="submit" class="cmp-visually-hidden" tabindex="-1">
                    "Create"
                </button>
            </div>
        </SlideOver>
    }
}

#[component]
fn CreateFieldControl(
    field: FieldDef,
    values: RwSignal<HashMap<String, Value>>,
) -> impl IntoView {
    let fid = field.id.clone();
    let fid_write = fid.clone();
    let get_value = move || {
        values
            .get_untracked()
            .get(&fid)
            .cloned()
            .unwrap_or(Value::Null)
    };
    let write = move |v: Value| {
        values.update(|m| {
            m.insert(fid_write.clone(), v);
        });
    };
    let write = std::sync::Arc::new(write);

    match field.ty {
        "Select" => {
            let fid2 = field.id.clone();
            let options = field.options.clone();
            view! {
                <SelectField
                    label=field.label.clone()
                    value=Signal::derive(move || {
                        match values.get().get(&fid2) {
                            Some(Value::String(s)) => Some(s.clone()),
                            _ => None,
                        }
                    })
                    options=options
                    on_change=Callback::new(move |v: Option<String>| {
                        write(match v {
                            Some(s) => Value::String(s),
                            None => Value::Null,
                        })
                    })
                    variant="panel"
                />
            }
            .into_any()
        }
        "Boolean" => {
            let fid2 = field.id.clone();
            view! {
                <label class="cmp-create-check">
                    <input
                        type="checkbox"
                        prop:checked=move || {
                            values
                                .get()
                                .get(&fid2)
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false)
                        }
                        on:change=move |ev| {
                            write(Value::Bool(event_target_checked(&ev)))
                        }
                    />
                    {field.label.clone()}
                </label>
            }
            .into_any()
        }
        "Number" | "BigNumber" => view! {
            <TextInput
                label=field.label.clone()
                input_type="number"
                value=Signal::derive(move || match get_value() {
                    Value::Null => String::new(),
                    other => other.to_string(),
                })
                on_change=Callback::new(move |s: String| {
                    if s.is_empty() {
                        write(Value::Null);
                    } else if let Ok(n) = s.parse::<f64>() {
                        write(
                            serde_json::Number::from_f64(n)
                                .map(Value::Number)
                                .unwrap_or(Value::Null),
                        );
                    }
                })
            />
        }
        .into_any(),
        "Date" => view! {
            <TextInput
                label=field.label.clone()
                input_type="date"
                value=Signal::derive(move || match get_value() {
                    Value::String(s) => s,
                    _ => String::new(),
                })
                on_change=Callback::new(move |s: String| {
                    write(if s.is_empty() { Value::Null } else { Value::String(s) })
                })
            />
        }
        .into_any(),
        "Currency" => view! {
            <TextInput
                label=field.label.clone()
                input_type="number"
                value=Signal::derive(move || match get_value() {
                    Value::Object(ref o) => o
                        .get("micros")
                        .and_then(|m| m.as_f64())
                        .map(|m| {
                            let v = m / 1_000_000.0;
                            if v == v.trunc() {
                                format!("{}", v as i64)
                            } else {
                                format!("{v}")
                            }
                        })
                        .unwrap_or_default(),
                    _ => String::new(),
                })
                on_change=Callback::new(move |s: String| {
                    if s.is_empty() {
                        write(Value::Null);
                    } else if let Ok(n) = s.parse::<f64>() {
                        write(
                            serde_json::json!({
                                "micros": (n * 1_000_000.0).round() as i64,
                                "code": "USD",
                            }),
                        );
                    }
                })
            />
        }
        .into_any(),
        "Emails" | "Phones" | "Array" => view! {
            <TextInput
                label=field.label.clone()
                value=Signal::derive(move || as_string_list(&get_value()).join(", "))
                on_change=Callback::new(move |s: String| {
                    if s.trim().is_empty() {
                        write(Value::Null);
                    } else {
                        write(
                            Value::Array(
                                s.split(',')
                                    .map(|x| x.trim().to_string())
                                    .filter(|x| !x.is_empty())
                                    .map(Value::String)
                                    .collect(),
                            ),
                        );
                    }
                })
            />
        }
        .into_any(),
        "Links" => view! {
            <TextInput
                label=field.label.clone()
                placeholder="example.com".to_string()
                value=Signal::derive(move || match get_value() {
                    Value::Object(ref o) => o
                        .get("domain")
                        .or_else(|| o.get("url"))
                        .and_then(|d| d.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    Value::String(ref s) => s.clone(),
                    _ => String::new(),
                })
                on_change=Callback::new(move |s: String| {
                    let t = s.trim();
                    write(
                        if t.is_empty() {
                            Value::Null
                        } else {
                            serde_json::json!({ "domain": t })
                        },
                    )
                })
            />
        }
        .into_any(),
        "Relation" | "MorphRelation" => view! {
            <TextInput
                label=field.label.clone()
                placeholder="Chosen on the record".to_string()
                value=Signal::derive(move || {
                    as_linked_records(&get_value())
                        .iter()
                        .map(|r| r.name.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                on_change=Callback::new(move |_: String| {})
            />
        }
        .into_any(),
        _ => view! {
            <TextInput
                label=field.label.clone()
                value=Signal::derive(move || match get_value() {
                    Value::Null => String::new(),
                    Value::String(s) => s,
                    other => other.to_string(),
                })
                on_change=Callback::new(move |s: String| {
                    write(if s.is_empty() { Value::Null } else { Value::String(s) })
                })
            />
        }
        .into_any(),
    }
}

/* ----------------------------------------------- composer */
/* Card 32 — the unified input: one component across chat,
   comments, discussion and agent sessions. "@" opens mention
   insertion; "/" opens the skills/commands popover. Send is
   disabled until there is text. */

#[derive(Clone, PartialEq)]
pub struct ComposerPerson {
    pub id: String,
    pub name: String,
}

#[derive(Clone, PartialEq)]
pub struct ComposerCommand {
    pub id: String,
    pub label: String,
}

/// Finds a trailing trigger token in the text up to the
/// cursor: returns (byte index of the trigger char, trigger,
/// query) when the text ends with (start|whitespace)(@|/)
/// followed by word chars / dashes.
fn find_trigger(upto: &str) -> Option<(usize, char, String)> {
    let bytes = upto.as_bytes();
    let mut start = bytes.len();
    while start > 0 {
        let c = bytes[start - 1] as char;
        if c.is_alphanumeric() || c == '-' || c == '_' {
            start -= 1;
        } else {
            break;
        }
    }
    if start == 0 {
        return None;
    }
    let trigger = bytes[start - 1] as char;
    if trigger != '@' && trigger != '/' {
        return None;
    }
    if start >= 2 {
        let before = bytes[start - 2] as char;
        if !before.is_whitespace() {
            return None;
        }
    }
    Some((start - 1, trigger, upto[start..].to_string()))
}

#[component]
pub fn Composer(
    #[prop(default = "channel")] variant: &'static str,
    #[prop(optional)] placeholder: Option<String>,
    #[prop(optional)] people: Option<Vec<ComposerPerson>>,
    #[prop(optional)] commands: Option<Vec<ComposerCommand>>,
    #[prop(optional)] agent_extras: Option<AnyView>,
    on_send: Callback<String>,
) -> impl IntoView {
    let (text, set_text) = signal(String::new());
    let (popover, set_popover) = signal(Option::<&'static str>::None);
    let (query, set_query) = signal(String::new());
    let area_ref = NodeRef::<leptos::html::Textarea>::new();

    let default_placeholder = match variant {
        "discussion" => "Add to the discussion… @ mention, / skills",
        "comment" => "Write a comment… @ mention, / skills",
        _ => "Message… @ mention, / skills",
    };
    let placeholder_text = placeholder.unwrap_or_else(|| default_placeholder.to_string());

    let detect = move |value: &str| {
        let cursor = area_ref
            .get_untracked()
            .and_then(|el| el.selection_start().ok().flatten())
            .map(|c| c as usize)
            .unwrap_or(value.len());
        let upto = &value[..cursor.min(value.len())];
        match find_trigger(upto) {
            Some((_, trigger, q)) => {
                set_popover.set(Some(if trigger == '@' { "mention" } else { "command" }));
                set_query.set(q);
            }
            None => {
                set_popover.set(None);
                set_query.set(String::new());
            }
        }
    };
    let detect = std::sync::Arc::new(detect);

    let insert_token = move |token: &str| {
        let current = text.get_untracked();
        let cursor = area_ref
            .get_untracked()
            .and_then(|el| el.selection_start().ok().flatten())
            .map(|c| c as usize)
            .unwrap_or(current.len());
        let cursor = cursor.min(current.len());
        let upto = &current[..cursor];
        let rest = &current[cursor..];
        let replaced = match find_trigger(upto) {
            Some((start, _, _)) => format!("{}{} ", &upto[..start], token),
            None => upto.to_string(),
        };
        set_text.set(format!("{replaced}{rest}"));
        set_popover.set(None);
        if let Some(el) = area_ref.get_untracked() {
            let cb = Closure::wrap(Box::new(move || {
                let _ = el.focus();
            }) as Box<dyn Fn()>);
            if let Some(window) = web_sys::window() {
                let _ = window
                    .request_animation_frame(cb.as_ref().unchecked_ref());
            }
            cb.forget();
        }
    };
    let insert_token = std::sync::Arc::new(insert_token);

    let send = move || {
        let trimmed = text.get_untracked().trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        on_send.run(trimmed);
        set_text.set(String::new());
        set_popover.set(None);
    };
    let send = std::sync::Arc::new(send);

    let people_list = people.unwrap_or_default();
    let command_list = commands.unwrap_or_default();
    let placeholder_attr = placeholder_text.clone();
    let detect_input = detect.clone();
    let send_key = send.clone();

    view! {
        <div class=format!("cmp-composer cmp-composer-{variant}")>
            {move || {
                match popover.get() {
                    Some("mention") => {
                        let q = query.get().to_lowercase();
                        let matches: Vec<ComposerPerson> = people_list
                            .iter()
                            .filter(|p| p.name.to_lowercase().contains(&q))
                            .cloned()
                            .collect();
                        Some(
                            view! {
                                <div class="cmp-composer-pop" role="listbox" aria-label="Mention">
                                    {matches
                                        .iter()
                                        .map(|p| {
                                            let token = format!("@{}", p.name);
                                            let insert = insert_token.clone();
                                            view! {
                                                <button
                                                    type="button"
                                                    class="cmp-composer-pop-row"
                                                    on:click=move |_| insert(&token)
                                                >
                                                    <Avatar name=p.name.clone() size="inline" />
                                                    {p.name.clone()}
                                                </button>
                                            }
                                        })
                                        .collect::<Vec<_>>()}
                                    {matches
                                        .is_empty()
                                        .then(|| {
                                            view! {
                                                <span class="cmp-composer-pop-empty">
                                                    "No people match"
                                                </span>
                                            }
                                        })}
                                </div>
                            }
                                .into_any(),
                        )
                    }
                    Some("command") => {
                        let q = query.get().to_lowercase();
                        let matches: Vec<ComposerCommand> = command_list
                            .iter()
                            .filter(|c| c.label.to_lowercase().contains(&q))
                            .cloned()
                            .collect();
                        Some(
                            view! {
                                <div class="cmp-composer-pop" role="listbox" aria-label="Commands">
                                    {matches
                                        .iter()
                                        .map(|c| {
                                            let token = format!("/{}", c.label);
                                            let insert = insert_token.clone();
                                            view! {
                                                <button
                                                    type="button"
                                                    class="cmp-composer-pop-row"
                                                    on:click=move |_| insert(&token)
                                                >
                                                    <Icon name="spark" size=13 />
                                                    {c.label.clone()}
                                                </button>
                                            }
                                        })
                                        .collect::<Vec<_>>()}
                                    {matches
                                        .is_empty()
                                        .then(|| {
                                            view! {
                                                <span class="cmp-composer-pop-empty">
                                                    "No skills match"
                                                </span>
                                            }
                                        })}
                                </div>
                            }
                                .into_any(),
                        )
                    }
                    _ => None,
                }
            }}
            <div class="cmp-composer-box">
                <button type="button" class="cmp-composer-tool" aria-label="Attach">
                    <Icon name="plus" size=16 />
                </button>
                <textarea
                    node_ref=area_ref
                    class="cmp-composer-input"
                    rows=1
                    prop:value=move || text.get()
                    placeholder=placeholder_attr.clone()
                    aria-label=placeholder_attr
                    on:input=move |ev| {
                        let v = event_target_value(&ev);
                        set_text.set(v.clone());
                        detect_input(&v);
                    }
                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                        if ev.key() == "Enter" && !ev.shift_key() {
                            ev.prevent_default();
                            send_key();
                        }
                        if ev.key() == "Escape" {
                            set_popover.set(None);
                        }
                    }
                ></textarea>
                {agent_extras}
                <button type="button" class="cmp-composer-tool" aria-label="Dictate">
                    <Icon name="mic" size=16 />
                </button>
                <button
                    type="button"
                    class=move || {
                        if text.get().trim().is_empty() {
                            "cmp-composer-send"
                        } else {
                            "cmp-composer-send cmp-composer-send-ready"
                        }
                    }
                    aria-label="Send"
                    disabled=move || text.get().trim().is_empty()
                    on:click=move |_| send()
                >
                    <Icon name="send" size=15 />
                </button>
            </div>
        </div>
    }
}

/* --------------------------------------------- rich text */
/* Card 34 — the Rich Text type's editor and rendered body.
   The editor works in blocks (one input per line) and hands
   the caller a serialised body on every change. Mentions
   inside the body are Links. */

/// Splits one line into inline runs: **bold**, *italic*,
/// [label](href), and @mentions. The mention match mirrors
/// the reference renderer's lazy semantics: it ends at the
/// first following boundary (whitespace, end, or sentence
/// punctuation), so "@Ada Field" renders the mention "@Ada".
fn render_inline(text: &str) -> Vec<AnyView> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let byte_at = |ci: usize| -> usize {
        if ci < chars.len() { chars[ci].0 } else { text.len() }
    };
    let char_at = |ci: usize| -> Option<char> { chars.get(ci).map(|(_, c)| *c) };
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let is_boundary = |c: Option<char>| match c {
        None => true,
        Some(c) => c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':' | '!' | '?'),
    };

    let mut parts: Vec<AnyView> = Vec::new();
    let mut plain_start = 0usize; // char index
    let mut i = 0usize; // char index
    let push_plain = |parts: &mut Vec<AnyView>, from: usize, to: usize| {
        if to > from {
            parts.push(text[byte_at(from)..byte_at(to)].to_string().into_any());
        }
    };

    while i < chars.len() {
        let c = chars[i].1;
        // **bold**
        if c == '*' && char_at(i + 1) == Some('*') {
            let mut j = i + 2;
            let mut found = None;
            while j + 1 < chars.len() + 1 && j < chars.len() {
                if chars[j].1 == '*' && char_at(j + 1) == Some('*') {
                    found = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(j) = found {
                push_plain(&mut parts, plain_start, i);
                let inner = text[byte_at(i + 2)..byte_at(j)].to_string();
                parts.push(view! { <strong>{inner}</strong> }.into_any());
                i = j + 2;
                plain_start = i;
                continue;
            }
        }
        // *italic*
        if c == '*' && char_at(i + 1) != Some('*') {
            let mut j = i + 1;
            let mut found = None;
            while j < chars.len() {
                if chars[j].1 == '*' {
                    found = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(j) = found {
                if j > i + 1 {
                    push_plain(&mut parts, plain_start, i);
                    let inner = text[byte_at(i + 1)..byte_at(j)].to_string();
                    parts.push(view! { <em>{inner}</em> }.into_any());
                    i = j + 1;
                    plain_start = i;
                    continue;
                }
            }
        }
        // [label](href)
        if c == '[' {
            let mut close = None;
            let mut j = i + 1;
            while j < chars.len() {
                if chars[j].1 == ']' && char_at(j + 1) == Some('(') {
                    close = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(j) = close {
                let mut k = j + 2;
                let mut end = None;
                while k < chars.len() {
                    if chars[k].1 == ')' {
                        end = Some(k);
                        break;
                    }
                    k += 1;
                }
                if let Some(k) = end {
                    push_plain(&mut parts, plain_start, i);
                    let label = text[byte_at(i + 1)..byte_at(j)].to_string();
                    let href = text[byte_at(j + 2)..byte_at(k)].to_string();
                    parts.push(
                        view! {
                            <a
                                href=href
                                on:click=|ev: leptos::ev::MouseEvent| ev.prevent_default()
                            >
                                {label}
                            </a>
                        }
                        .into_any(),
                    );
                    i = k + 1;
                    plain_start = i;
                    continue;
                }
            }
        }
        // @mention (lazy: ends at the first boundary)
        if c == '@' && char_at(i + 1).map(is_word).unwrap_or(false) {
            let mut k = i + 1; // last consumed char index
            loop {
                let next = char_at(k + 1);
                if is_boundary(next) {
                    break;
                }
                match next {
                    Some(nc) if is_word(nc) || nc == ' ' => {
                        k += 1;
                    }
                    _ => break,
                }
            }
            push_plain(&mut parts, plain_start, i);
            let token = text[byte_at(i)..byte_at(k + 1)].to_string();
            parts.push(view! { <span class="cmp-mention">{token}</span> }.into_any());
            i = k + 1;
            plain_start = i;
            continue;
        }
        i += 1;
    }
    push_plain(&mut parts, plain_start, chars.len());
    parts
}

#[component]
pub fn RichTextBody(text: String) -> impl IntoView {
    let mut blocks: Vec<AnyView> = Vec::new();
    let mut bullets: Vec<String> = Vec::new();
    let flush = |blocks: &mut Vec<AnyView>, bullets: &mut Vec<String>| {
        if !bullets.is_empty() {
            let items = std::mem::take(bullets);
            blocks.push(
                view! {
                    <ul>
                        {items
                            .into_iter()
                            .map(|b| view! { <li>{render_inline(&b)}</li> })
                            .collect::<Vec<_>>()}
                    </ul>
                }
                .into_any(),
            );
        }
    };
    for line in text.split('\n') {
        if let Some(item) = line.strip_prefix("- ") {
            bullets.push(item.to_string());
            continue;
        }
        flush(&mut blocks, &mut bullets);
        if let Some(h) = line.strip_prefix("## ") {
            blocks.push(view! { <h3>{render_inline(h)}</h3> }.into_any());
        } else if let Some(h) = line.strip_prefix("# ") {
            blocks.push(view! { <h2>{render_inline(h)}</h2> }.into_any());
        } else if line.trim().is_empty() {
            blocks.push(view! { <p class="cmp-richtext-gap"></p> }.into_any());
        } else {
            blocks.push(view! { <p>{render_inline(line)}</p> }.into_any());
        }
    }
    flush(&mut blocks, &mut bullets);
    view! { <div class="cmp-richtext-body">{blocks}</div> }
}

#[component]
pub fn RichTextEditor(
    value: Signal<String>,
    on_change: Callback<String>,
    #[prop(default = "Type '/' for commands, '@' for mentions")] placeholder: &'static str,
) -> impl IntoView {
    let initial = value.get_untracked();
    let initial_blocks: Vec<String> = if initial.is_empty() {
        vec![String::new()]
    } else {
        initial.split('\n').map(|s| s.to_string()).collect()
    };
    let blocks = RwSignal::new(initial_blocks);
    let (slash_for, set_slash_for) = signal(Option::<usize>::None);
    let (drag_idx, set_drag_idx) = signal(Option::<usize>::None);

    let commit = move |next: Vec<String>| {
        on_change.run(next.join("\n"));
        blocks.set(next);
    };
    let commit = std::sync::Arc::new(commit);

    let commit_slash = commit.clone();
    let apply_slash = move |idx: usize, kind: &str| {
        let prefix = match kind {
            "h1" => "# ",
            "h2" => "## ",
            "bullet" => "- ",
            _ => "",
        };
        let mut next = blocks.get_untracked();
        if let Some(block) = next.get_mut(idx) {
            let trimmed = block.trim_start();
            let stripped = if let Some(rest) = trimmed.strip_prefix('/') {
                let after_token = rest
                    .find(|c: char| c.is_whitespace())
                    .map(|pos| &rest[pos + 1..])
                    .unwrap_or("");
                after_token.to_string()
            } else {
                block.clone()
            };
            *block = format!("{prefix}{stripped}");
        }
        set_slash_for.set(None);
        commit_slash(next);
    };
    let apply_slash = std::sync::Arc::new(apply_slash);

    view! {
        <div class="cmp-richtext-editor">
            {move || {
                let current = blocks.get();
                let single = current.len() == 1;
                current
                    .into_iter()
                    .enumerate()
                    .map(|(i, block)| {
                        let commit_input = commit.clone();
                        let commit_key = commit.clone();
                        let commit_drop = commit.clone();
                        let apply = apply_slash.clone();
                        let block_for_key = block.clone();
                        view! {
                            <div
                                class="cmp-richtext-block"
                                draggable="true"
                                on:dragstart=move |_| set_drag_idx.set(Some(i))
                                on:dragover=|ev: leptos::ev::DragEvent| ev.prevent_default()
                                on:drop=move |ev: leptos::ev::DragEvent| {
                                    ev.prevent_default();
                                    let from = drag_idx.get_untracked();
                                    if let Some(from) = from {
                                        if from != i {
                                            let mut next = blocks.get_untracked();
                                            if from < next.len() {
                                                let moved = next.remove(from);
                                                let at = i.min(next.len());
                                                next.insert(at, moved);
                                            }
                                            set_drag_idx.set(None);
                                            commit_drop(next);
                                        }
                                    }
                                }
                            >
                                <span class="cmp-richtext-handle" aria-hidden="true">
                                    <Icon name="dots-vertical" size=12 />
                                </span>
                                <input
                                    class="cmp-richtext-line"
                                    prop:value=block.clone()
                                    placeholder=if i == 0 && single { placeholder } else { "" }
                                    aria-label=format!("Block {}", i + 1)
                                    on:input=move |ev| {
                                        let v = event_target_value(&ev);
                                        let mut next = blocks.get_untracked();
                                        if let Some(slot) = next.get_mut(i) {
                                            *slot = v.clone();
                                        }
                                        set_slash_for
                                            .set(
                                                if v.trim_start().starts_with('/') {
                                                    Some(i)
                                                } else {
                                                    None
                                                },
                                            );
                                        commit_input(next);
                                    }
                                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                                        if ev.key() == "Enter" {
                                            ev.prevent_default();
                                            let mut next = blocks.get_untracked();
                                            next.insert(i + 1, String::new());
                                            commit_key(next);
                                            // Focus the new block's input
                                            // once it renders.
                                            let cb = Closure::wrap(
                                                Box::new(move || {
                                                    if let Some(document) = web_sys::window()
                                                        .and_then(|w| w.document())
                                                    {
                                                        if let Ok(list) = document
                                                            .query_selector_all(".cmp-richtext-line")
                                                        {
                                                            if let Some(node) = list.item(i as u32 + 1) {
                                                                if let Ok(el) = node
                                                                    .dyn_into::<web_sys::HtmlElement>()
                                                                {
                                                                    let _ = el.focus();
                                                                }
                                                            }
                                                        }
                                                    }
                                                }) as Box<dyn Fn()>,
                                            );
                                            if let Some(window) = web_sys::window() {
                                                let _ = window
                                                    .request_animation_frame(
                                                        cb.as_ref().unchecked_ref(),
                                                    );
                                            }
                                            cb.forget();
                                        }
                                        if ev.key() == "Backspace" && block_for_key.is_empty()
                                            && blocks.get_untracked().len() > 1
                                        {
                                            ev.prevent_default();
                                            let next: Vec<String> = blocks
                                                .get_untracked()
                                                .into_iter()
                                                .enumerate()
                                                .filter(|(j, _)| *j != i)
                                                .map(|(_, b)| b)
                                                .collect();
                                            commit_key(next);
                                        }
                                    }
                                />
                                {move || {
                                    (slash_for.get() == Some(i))
                                        .then(|| {
                                            let apply = apply.clone();
                                            view! {
                                                <span class="cmp-richtext-slash">
                                                    <button
                                                        type="button"
                                                        on:click={
                                                            let apply = apply.clone();
                                                            move |_| apply(i, "h1")
                                                        }
                                                    >
                                                        "Heading 1"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        on:click={
                                                            let apply = apply.clone();
                                                            move |_| apply(i, "h2")
                                                        }
                                                    >
                                                        "Heading 2"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        on:click={
                                                            let apply = apply.clone();
                                                            move |_| apply(i, "bullet")
                                                        }
                                                    >
                                                        "Bulleted list"
                                                    </button>
                                                    <button
                                                        type="button"
                                                        on:click=move |_| apply(i, "text")
                                                    >
                                                        "Text"
                                                    </button>
                                                </span>
                                            }
                                        })
                                }}
                            </div>
                        }
                    })
                    .collect::<Vec<_>>()
            }}
        </div>
    }
}

/* ---------------------------------------------- CRM sidebar */
/* Card 36 — the pane sidebar specialised for CRM: Records,
   Sales, Pipelines, and the footer actions. */

#[derive(Clone, PartialEq)]
pub struct CrmPipelineRef {
    pub id: String,
    pub name: String,
}

#[component]
pub fn CrmSidebar(
    #[prop(optional)] company_count: Option<u32>,
    #[prop(optional)] people_count: Option<u32>,
    pipelines: Vec<CrmPipelineRef>,
    #[prop(optional)] active_id: Option<String>,
    #[prop(optional)] on_select: Option<Callback<String>>,
) -> impl IntoView {
    let companies_item = SidebarListItem::new("companies", "Companies").icon("building");
    let companies_item = match company_count {
        Some(n) => companies_item.badge_count(n),
        None => companies_item,
    };
    let people_item = SidebarListItem::new("people", "People").icon("user");
    let people_item = match people_count {
        Some(n) => people_item.badge_count(n),
        None => people_item,
    };
    let record_items = vec![companies_item, people_item];
    let mut pipeline_items: Vec<SidebarListItem> = pipelines
        .iter()
        .map(|p| SidebarListItem::new(&format!("pipeline:{}", p.id), &p.name).icon("card"))
        .collect();
    pipeline_items.push(SidebarListItem::new("new-pipeline", "New pipeline").icon("plus"));

    let groups = vec![
        SidebarGroup::titled("Records", record_items),
        SidebarGroup::titled(
            "Sales",
            vec![
                SidebarListItem::new("tasks", "Tasks").icon("tasks"),
                SidebarListItem::new("email", "Email").icon("mail"),
                SidebarListItem::new("notes", "Notes").icon("document"),
                SidebarListItem::new("calls", "Calls").icon("phone"),
            ],
        ),
        SidebarGroup::titled("Pipelines", pipeline_items),
    ];

    let foot_button = move |id: &'static str, icon: &'static str, label: &'static str| {
        view! {
            <button
                type="button"
                on:click=move |_| {
                    if let Some(cb) = on_select {
                        cb.run(id.to_string());
                    }
                }
            >
                <Icon name=icon size=14 />
                {label}
            </button>
        }
    };

    view! {
        <div class="cmp-pane-sidebar cmp-crm-sidebar">
            <SidebarGroups groups=groups active_id=active_id.unwrap_or_default() />
            <div class="cmp-crm-foot">
                {foot_button("import", "import", "Import")}
                {foot_button("export", "export", "Export")}
                {foot_button("crm-settings", "sliders", "CRM settings")}
            </div>
        </div>
    }
}
