//! Stage 1 shell compositions, ported from the React component
//! library (cards 1–8): same class names, same DOM shape, same
//! interaction behaviour — menus that close on outside
//! mousedown, the create modal's two pick paths (click creates
//! at once; keyboard selection only selects, Enter or the
//! confirm button creates), and recency bumping on pick.

use crate::components::{hue_index, initials_of, CreateAffordance, InlineEmptyText, PrimaryButton};
use crate::icons::Icon;
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/* --------------------------------------------- icon rail */

#[derive(Clone)]
pub struct RailItem {
    pub id: String,
    pub label: String,
    pub icon: &'static str,
    pub badge: Option<u32>,
    pub dot: bool,
}

#[component]
pub fn IconRail(
    items: Vec<RailItem>,
    #[prop(optional)] foot_items: Vec<RailItem>,
    #[prop(optional)] active_id: Option<String>,
    #[prop(optional)] on_select: Option<Callback<(String, leptos::ev::MouseEvent)>>,
    #[prop(optional)] on_context_menu_item: Option<Callback<(String, leptos::ev::MouseEvent)>>,
) -> impl IntoView {
    let render_item = move |item: &RailItem, active_id: &Option<String>| {
        let active = active_id.as_deref() == Some(item.id.as_str());
        let badge = match item.badge {
            Some(b) if b > 0 => view! {
                <span class="cmp-rail-badge">{if b > 99 { "99+".to_string() } else { b.to_string() }}</span>
            }
            .into_any(),
            _ if item.dot => view! { <span class="cmp-rail-dot"></span> }.into_any(),
            _ => view! { <></> }.into_any(),
        };
        let select_id = item.id.clone();
        let context_id = item.id.clone();
        view! {
            <button
                type="button"
                class=if active { "cmp-rail-item cmp-rail-active" } else { "cmp-rail-item" }
                aria-label=item.label.clone()
                aria-current=active.then_some("page")
                on:click=move |ev| {
                    if let Some(cb) = on_select {
                        cb.run((select_id.clone(), ev));
                    }
                }
                on:contextmenu=move |ev| {
                    if let Some(cb) = on_context_menu_item {
                        cb.run((context_id.clone(), ev));
                    }
                }
            >
                <Icon name=item.icon size=20 />
                {badge}
                // The rail is icon-only (card 1): the surface's
                // name rides in a tooltip shown on hover and
                // keyboard focus — never a native title.
                <span class="cmp-rail-tip" role="tooltip">
                    {item.label.clone()}
                </span>
            </button>
        }
    };
    let foot = (!foot_items.is_empty()).then(|| {
        let active_id = active_id.clone();
        view! {
            <div class="cmp-rail-group cmp-rail-foot">
                {foot_items.iter().map(|i| render_item(i, &active_id)).collect::<Vec<_>>()}
            </div>
        }
    });
    view! {
        <nav class="cmp-rail" aria-label="Surfaces">
            <div class="cmp-rail-group">
                {items.iter().map(|i| render_item(i, &active_id)).collect::<Vec<_>>()}
            </div>
            {foot}
        </nav>
    }
}

/* ---------------------------------- workspace switcher */

#[derive(Clone)]
pub struct WorkspaceOption {
    pub id: String,
    pub name: String,
}

#[component]
pub fn WorkspaceSwitcher(
    name: String,
    #[prop(optional)] workspaces: Vec<WorkspaceOption>,
    #[prop(optional)] current_id: Option<String>,
) -> impl IntoView {
    let (open, set_open) = signal(false);
    let wrap_ref = NodeRef::<leptos::html::Div>::new();

    let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    Effect::new(move |_| {
        let alive_handler = alive.clone();
        let document = web_sys::window()
            .expect("browser window")
            .document()
            .expect("browser document");
        let cb = Closure::wrap(Box::new(move |ev: web_sys::MouseEvent| {
            if !alive_handler.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            if !open.get_untracked() {
                return;
            }
            if let (Some(div), Some(target)) = (wrap_ref.get_untracked(), ev.target()) {
                let div_node: &web_sys::Node = div.as_ref();
                if let Ok(target_node) = target.dyn_into::<web_sys::Node>() {
                    if div_node.contains(Some(&target_node)) {
                        return;
                    }
                }
            }
            set_open.set(false);
        }) as Box<dyn Fn(web_sys::MouseEvent)>);
        let _ = document
            .add_event_listener_with_callback("mousedown", cb.as_ref().unchecked_ref());
        // The listener itself is forgotten (leaked) by
        // design, but it goes inert on disposal: firing on
        // disposed signals after unmount traps the app.
        let alive_cleanup = alive.clone();
        on_cleanup(move || {
            alive_cleanup.store(false, std::sync::atomic::Ordering::Relaxed);
        });
        cb.forget();
    });

    let tile_cls = format!("cmp-switcher-tile cmp-hue-{}", hue_index(&name));
    let tile_letter = initials_of(&name).chars().take(1).collect::<String>();
    let menu = move || {
        if !open.get() || workspaces.is_empty() {
            return None;
        }
        let current_id = current_id.clone();
        Some(view! {
            <div class="cmp-switcher-menu" role="listbox" aria-label="Workspaces">
                {workspaces
                    .iter()
                    .map(|w| {
                        let current = current_id.as_deref() == Some(w.id.as_str());
                        let w_name = w.name.clone();
                        view! {
                            <button
                                type="button"
                                role="option"
                                aria-selected=current.to_string()
                                class=if current {
                                    "cmp-switcher-option cmp-switcher-current"
                                } else {
                                    "cmp-switcher-option"
                                }
                                on:click=move |_| set_open.set(false)
                            >
                                <span class=format!(
                                    "cmp-switcher-tile cmp-hue-{}",
                                    hue_index(&w_name),
                                )>
                                    {initials_of(&w_name).chars().take(1).collect::<String>()}
                                </span>
                                <span class="cmp-switcher-name">{w_name}</span>
                                {current.then(|| view! { <Icon name="check" size=14 /> })}
                            </button>
                        }
                    })
                    .collect::<Vec<_>>()}
            </div>
        })
    };
    view! {
        <div class="cmp-switcher" node_ref=wrap_ref>
            <button
                type="button"
                class="cmp-switcher-main"
                aria-haspopup="listbox"
                aria-expanded=move || open.get().to_string()
                on:click=move |_| set_open.update(|v| *v = !*v)
            >
                <span class=tile_cls>{tile_letter}</span>
                <span class="cmp-switcher-name">{name}</span>
                <Icon name="chevron-down" size=14 />
            </button>
            {menu}
        </div>
    }
}

/* --------------------------------------- sidebar lists */

#[derive(Clone)]
pub struct SidebarListItem {
    pub id: String,
    pub label: String,
    pub icon: Option<&'static str>,
    pub badge: Option<u32>,
    /// "alert" (default) is the unread form — a red count.
    /// "count" is a neutral census count (object totals).
    pub badge_count_tone: bool,
}

impl SidebarListItem {
    pub fn new(id: &str, label: &str) -> Self {
        SidebarListItem {
            id: id.to_string(),
            label: label.to_string(),
            icon: None,
            badge: None,
            badge_count_tone: false,
        }
    }
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn badge(mut self, badge: u32) -> Self {
        self.badge = Some(badge);
        self
    }
    pub fn badge_count(mut self, badge: u32) -> Self {
        self.badge = Some(badge);
        self.badge_count_tone = true;
        self
    }
}

#[derive(Clone)]
pub struct SidebarGroup {
    pub title: Option<String>,
    pub items: Vec<SidebarListItem>,
    pub empty_text: Option<String>,
}

impl SidebarGroup {
    pub fn new(items: Vec<SidebarListItem>) -> Self {
        SidebarGroup { title: None, items, empty_text: None }
    }
    pub fn titled(title: &str, items: Vec<SidebarListItem>) -> Self {
        SidebarGroup { title: Some(title.to_string()), items, empty_text: None }
    }
    pub fn empty_text(mut self, text: &str) -> Self {
        self.empty_text = Some(text.to_string());
        self
    }
}

#[component]
pub fn SidebarGroups(
    groups: Vec<SidebarGroup>,
    #[prop(default = String::new())] active_id: String,
    #[prop(optional)] on_select: Option<Callback<(String, leptos::ev::MouseEvent)>>,
    #[prop(optional)] on_context_menu_item: Option<Callback<(String, leptos::ev::MouseEvent)>>,
    #[prop(optional)] on_pointer_down_item: Option<
        Callback<(String, String, leptos::ev::PointerEvent)>,
    >,
) -> impl IntoView {
    view! {
        <>
            {groups
                .into_iter()
                .map(|group| {
                    let body = if group.items.is_empty() {
                        group
                            .empty_text
                            .clone()
                            .map(|text| {
                                view! { <InlineEmptyText>{text}</InlineEmptyText> }.into_any()
                            })
                    } else {
                        Some(
                            view! {
                                <>
                                    {group
                                        .items
                                        .iter()
                                        .map(|item| {
                                            let active = !active_id.is_empty()
                                                && active_id == item.id;
                                            let select_id = item.id.clone();
                                            let context_id = item.id.clone();
                                            let drag_id = item.id.clone();
                                            let drag_label = item.label.clone();
                                            view! {
                                                <button
                                                    type="button"
                                                    class=if active {
                                                        "cmp-side-row cmp-side-active"
                                                    } else {
                                                        "cmp-side-row"
                                                    }
                                                    aria-current=active.then_some("page")
                                                    on:click=move |ev| {
                                                        if let Some(cb) = on_select {
                                                            cb.run((select_id.clone(), ev));
                                                        }
                                                    }
                                                    on:contextmenu=move |ev| {
                                                        if let Some(cb) = on_context_menu_item {
                                                            cb.run((context_id.clone(), ev));
                                                        }
                                                    }
                                                    on:pointerdown=move |ev| {
                                                        if let Some(cb) = on_pointer_down_item {
                                                            cb.run((
                                                                drag_id.clone(),
                                                                drag_label.clone(),
                                                                ev,
                                                            ));
                                                        }
                                                    }
                                                >
                                                    {item
                                                        .icon
                                                        .map(|icon| {
                                                            view! {
                                                                <span class="cmp-side-tile" data-icon=icon>
                                                                    <Icon name=icon size=14 />
                                                                </span>
                                                            }
                                                        })}
                                                    <span class="cmp-side-label">
                                                        {item.label.clone()}
                                                    </span>
                                                    {item
                                                        .badge
                                                        .filter(|b| *b > 0)
                                                        .map(|b| {
                                                            view! {
                                                                <span class=if item.badge_count_tone {
                                                                    "cmp-side-badge cmp-side-badge-count"
                                                                } else {
                                                                    "cmp-side-badge"
                                                                }>{b}</span>
                                                            }
                                                        })}
                                                </button>
                                            }
                                        })
                                        .collect::<Vec<_>>()}
                                </>
                            }
                            .into_any(),
                        )
                    };
                    view! {
                        <div class="cmp-side-group">
                            {group
                                .title
                                .clone()
                                .map(|title| {
                                    view! { <div class="cmp-side-group-title">{title}</div> }
                                })}
                            {body}
                        </div>
                    }
                })
                .collect::<Vec<_>>()}
        </>
    }
}

#[component]
pub fn PaneSidebar(
    title: String,
    #[prop(optional)] create_label: Option<String>,
    groups: Vec<SidebarGroup>,
    #[prop(optional)] active_id: Option<String>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <div class="cmp-pane-sidebar">
            <div class="cmp-pane-head-row">
                <span class="cmp-pane-title">
                    {title}
                    <Icon name="chevron-down" size=14 />
                </span>
                {create_label.map(|label| {
                    view! { <CreateAffordance variant="split" label=label /> }
                })}
            </div>
            <SidebarGroups groups=groups active_id=active_id.unwrap_or_default() />
            {children.map(|c| c())}
        </div>
    }
}

#[component]
pub fn SettingsSidebar(
    groups: Vec<SidebarGroup>,
    #[prop(optional)] active_id: Option<String>,
) -> impl IntoView {
    view! {
        <div class="cmp-pane-sidebar cmp-settings-sidebar">
            <SidebarGroups groups=groups active_id=active_id.unwrap_or_default() />
        </div>
    }
}

/* --------------------------------------------- top bar */

#[component]
pub fn TopBar(
    #[prop(optional)] icon: Option<&'static str>,
    title: String,
    #[prop(optional)] create_label: Option<String>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <div class="cmp-topbar">
            <span class="cmp-topbar-title">
                {icon.map(|icon| view! { <Icon name=icon size=17 /> })}
                {title}
            </span>
            <span class="cmp-topbar-actions">
                {children.map(|c| c())}
                {create_label.map(|label| view! { <PrimaryButton icon="plus">{label}</PrimaryButton> })}
            </span>
        </div>
    }
}

/* ----------------------------------------- breadcrumb */

#[derive(Clone)]
pub struct Crumb {
    pub label: String,
}

#[component]
pub fn BreadcrumbTrail(
    segments: Vec<Crumb>,
    #[prop(optional)] counter: Option<(u32, u32)>,
) -> impl IntoView {
    let total = segments.len();
    view! {
        <nav class="cmp-crumbs" aria-label="Breadcrumb">
            {segments
                .into_iter()
                .enumerate()
                .map(|(i, seg)| {
                    let last = i + 1 == total;
                    view! {
                        <span class="cmp-crumb-wrap">
                            {(i > 0).then(|| view! { <span class="cmp-crumb-sep">"/"</span> })}
                            {if last {
                                view! {
                                    <span class="cmp-crumb cmp-crumb-current" aria-current="page">
                                        {seg.label.clone()}
                                        {counter.map(|(index, total)| {
                                            view! {
                                                <span class="cmp-crumb-counter">
                                                    {format!("({index}/{total})")}
                                                </span>
                                            }
                                        })}
                                    </span>
                                }
                                .into_any()
                            } else {
                                view! {
                                    <button type="button" class="cmp-crumb">
                                        {seg.label.clone()}
                                    </button>
                                }
                                .into_any()
                            }}
                        </span>
                    }
                })
                .collect::<Vec<_>>()}
        </nav>
    }
}

/* ---------------------------------------- record tabs */

#[derive(Clone)]
pub struct RecordTab {
    pub id: String,
    pub label: String,
}

#[component]
pub fn RecordTabBar(
    tabs: Vec<RecordTab>,
    active: Signal<String>,
    #[prop(optional)] on_select: Option<Callback<String>>,
) -> impl IntoView {
    view! {
        <div class="cmp-tabbar" role="tablist">
            {tabs
                .into_iter()
                .map(|tab| {
                    let tab_id = tab.id.clone();
                    let is_active =
                        Signal::derive(move || active.get() == tab_id);
                    let click_id = tab.id.clone();
                    view! {
                        <button
                            type="button"
                            role="tab"
                            aria-selected=move || is_active.get().to_string()
                            class=move || {
                                if is_active.get() { "cmp-tab cmp-tab-active" } else { "cmp-tab" }
                            }
                            on:click=move |_| {
                                if let Some(cb) = on_select {
                                    cb.run(click_id.clone());
                                }
                            }
                        >
                            {tab.label.clone()}
                        </button>
                    }
                })
                .collect::<Vec<_>>()}
        </div>
    }
}

/* ------------------------------------- create menu modal */

#[derive(Clone)]
pub struct CreateType {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: &'static str,
}

#[component]
pub fn CreateMenuModal(
    open: ReadSignal<bool>,
    types: Vec<CreateType>,
    on_close: Callback<()>,
    on_pick: Callback<(CreateType, &'static str)>,
) -> impl IntoView {
    let (query, set_query) = signal(String::new());
    let (order, set_order) = signal(types.clone());
    let (selected_id, set_selected_id) =
        signal(types.first().map(|t| t.id.clone()).unwrap_or_default());
    let input_ref = NodeRef::<leptos::html::Input>::new();

    // On open: reset the search, the recency order and the
    // selection, then focus the search field.
    Effect::new(move |_| {
        if open.get() {
            set_query.set(String::new());
            set_order.set(types.clone());
            set_selected_id.set(types.first().map(|t| t.id.clone()).unwrap_or_default());
            let cb = Closure::once_into_js(move || {
                if let Some(input) = input_ref.get_untracked() {
                    let _ = input.focus();
                }
            });
            let window = web_sys::window().expect("browser window");
            let _ = window
                .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 30);
        }
    });

    // The helpers are shared between the reactive view closure
    // and several event handlers, so they live behind Rcs.
    use std::sync::Arc;
    let visible: Arc<dyn Fn() -> Vec<CreateType> + Send + Sync> = Arc::new(move || {
        let q = query.get().to_lowercase();
        order
            .get()
            .into_iter()
            .filter(|t| t.name.to_lowercase().contains(&q))
            .collect::<Vec<CreateType>>()
    });
    let selected: Arc<dyn Fn() -> Option<CreateType> + Send + Sync> = {
        let visible = visible.clone();
        Arc::new(move || {
            let vis = visible();
            vis.iter()
                .find(|t| t.id == selected_id.get())
                .cloned()
                .or_else(|| vis.first().cloned())
        })
    };
    let bump_recency: Arc<dyn Fn(&CreateType) + Send + Sync> = Arc::new(move |picked: &CreateType| {
        let picked = picked.clone();
        set_order.update(|prev| {
            let mut next = vec![picked.clone()];
            next.extend(prev.iter().filter(|t| t.id != picked.id).cloned());
            *prev = next;
        });
    });
    let move_selection: Arc<dyn Fn(i32) + Send + Sync> = {
        let visible = visible.clone();
        let selected = selected.clone();
        Arc::new(move |delta: i32| {
            let vis = visible();
            if vis.is_empty() {
                return;
            }
            let sel = match selected() {
                Some(s) => s,
                None => return,
            };
            let idx = vis.iter().position(|t| t.id == sel.id).unwrap_or(0) as i32;
            let len = vis.len() as i32;
            let next = vis[(((idx + delta) % len) + len) as usize % vis.len()].clone();
            set_selected_id.set(next.id);
        })
    };

    view! {
        {move || {
            if !open.get() {
                return None;
            }
            let visible = visible.clone();
            let selected = selected.clone();
            let bump_recency = bump_recency.clone();
            // One clone per event-handler consumer.
            let kd_selected = selected.clone();
            let kd_bump = bump_recency.clone();
            let kd_move = move_selection.clone();
            let cf_selected = selected.clone();
            let cf_bump = bump_recency.clone();
            let vis = visible();
            let sel = selected();
            Some(
                view! {
                    <div
                        class="cmp-modal-scrim"
                        on:mousedown=move |ev: leptos::ev::MouseEvent| {
                            let same = match (ev.target(), ev.current_target()) {
                                (Some(t), Some(c)) => {
                                    match (
                                        t.dyn_into::<web_sys::Node>(),
                                        c.dyn_into::<web_sys::Node>(),
                                    ) {
                                        (Ok(tn), Ok(cn)) => tn.is_same_node(Some(&cn)),
                                        _ => false,
                                    }
                                }
                                _ => false,
                            };
                            if same {
                                on_close.run(());
                            }
                        }
                    >
                        <div
                            class="cmp-modal"
                            role="dialog"
                            aria-modal="true"
                            aria-label="Create"
                            on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                                match ev.key().as_str() {
                                    "Escape" => on_close.run(()),
                                    "ArrowDown" => {
                                        ev.prevent_default();
                                        kd_move(1);
                                    }
                                    "ArrowUp" => {
                                        ev.prevent_default();
                                        kd_move(-1);
                                    }
                                    "Enter" => {
                                        if let Some(sel) = kd_selected() {
                                            kd_bump(&sel);
                                            on_pick.run((sel, "confirm"));
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        >
                            <div class="cmp-modal-search">
                                <Icon name="search" size=16 />
                                <input
                                    node_ref=input_ref
                                    prop:value=move || query.get()
                                    on:input=move |ev| {
                                        let value = event_target_value(&ev);
                                        set_query.set(value.clone());
                                        let q = value.to_lowercase();
                                        let first = order
                                            .get_untracked()
                                            .into_iter()
                                            .find(|t| t.name.to_lowercase().contains(&q));
                                        if let Some(first) = first {
                                            set_selected_id.set(first.id);
                                        }
                                    }
                                    placeholder="Search create options"
                                    aria-label="Search create options"
                                />
                            </div>
                            <div class="cmp-modal-body">
                                <ul class="cmp-modal-list" role="listbox" aria-label="Create types">
                                    {vis
                                        .iter()
                                        .map(|t| {
                                            let t = t.clone();
                                            let is_sel = sel.as_ref().map(|s| s.id.clone())
                                                == Some(t.id.clone());
                                            let hover_t = t.clone();
                                            let click_t = t.clone();
                                            let bump = bump_recency.clone();
                                            view! {
                                                <li>
                                                    <button
                                                        type="button"
                                                        role="option"
                                                        aria-selected=is_sel.to_string()
                                                        class=if is_sel {
                                                            "cmp-modal-row cmp-modal-selected"
                                                        } else {
                                                            "cmp-modal-row"
                                                        }
                                                        on:mouseenter=move |_| {
                                                            set_selected_id.set(hover_t.id.clone())
                                                        }
                                                        on:click=move |_| {
                                                            bump(&click_t);
                                                            on_pick.run((click_t.clone(), "click"));
                                                        }
                                                    >
                                                        <Icon name=t.icon size=16 />
                                                        {t.name.clone()}
                                                    </button>
                                                </li>
                                            }
                                        })
                                        .collect::<Vec<_>>()}
                                    {vis
                                        .is_empty()
                                        .then(|| {
                                            view! {
                                                <li>
                                                    <InlineEmptyText>
                                                        "No types match your search"
                                                    </InlineEmptyText>
                                                </li>
                                            }
                                        })}
                                </ul>
                                <div class="cmp-modal-preview">
                                    {sel
                                        .as_ref()
                                        .map(|sel| {
                                            view! {
                                                <>
                                                    <span class="cmp-modal-preview-icon">
                                                        <Icon name=sel.icon size=22 />
                                                    </span>
                                                    <p class="cmp-modal-preview-name">
                                                        {sel.name.clone()}
                                                    </p>
                                                    <p class="cmp-modal-preview-desc">
                                                        {sel.description.clone()}
                                                    </p>
                                                </>
                                            }
                                            .into_any()
                                        })
                                        .unwrap_or_else(|| {
                                            view! {
                                                <>
                                                    <InlineEmptyText>"Nothing selected"</InlineEmptyText>
                                                </>
                                            }
                                            .into_any()
                                        })}
                                </div>
                            </div>
                            <div class="cmp-modal-foot">
                                <span class="cmp-modal-hints">
                                    <kbd>"↑↓"</kbd>" navigate · "<kbd>"Enter"</kbd>" create · "
                                    <kbd>"Esc"</kbd>" close"
                                </span>
                                <PrimaryButton
                                    disabled=sel.is_none()
                                    on_click=Callback::new(move |_| {
                                        if let Some(sel) = cf_selected() {
                                            cf_bump(&sel);
                                            on_pick.run((sel, "confirm"));
                                        }
                                    })
                                >
                                    {sel
                                        .as_ref()
                                        .map(|s| format!("Create {}", s.name))
                                        .unwrap_or_else(|| "Create".to_string())}
                                </PrimaryButton>
                            </div>
                        </div>
                    </div>
                },
            )
        }}
    }
}
