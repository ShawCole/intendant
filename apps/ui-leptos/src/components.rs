//! Stage 1 primitives, ported from the React component library
//! (cards 9–17): same class names, same DOM shape, same
//! behaviour, so the harness grades the port against the same
//! reference captures.

use crate::icons::Icon;
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/* --------------------------------------- shared helpers */

pub fn hue_index(seed: &str) -> u32 {
    let mut h: u32 = 0;
    for c in seed.chars() {
        h = h.wrapping_mul(31).wrapping_add(c as u32);
    }
    h % 6
}

pub fn initials_of(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    match parts.len() {
        0 => "?".to_string(),
        1 => parts[0].chars().take(1).collect::<String>().to_uppercase(),
        _ => {
            let first = parts[0].chars().next().unwrap_or('?');
            let last = parts[parts.len() - 1].chars().next().unwrap_or('?');
            format!("{first}{last}").to_uppercase()
        }
    }
}

/* --------------------------------------------- avatar */

#[component]
pub fn Avatar(
    name: String,
    #[prop(optional, into)] src: Option<String>,
    #[prop(default = "initial")] kind: &'static str,
    #[prop(default = "medium")] size: &'static str,
) -> impl IntoView {
    let cls = format!("cmp-avatar cmp-avatar-{size} cmp-hue-{}", hue_index(&name));
    if kind == "photo" {
        if let Some(src) = src {
            return view! {
                <img class=format!("{cls} cmp-avatar-photo") src=src alt=name />
            }
            .into_any();
        }
    }
    if kind == "logo" {
        let icon_size = if size == "inline" { 11 } else { 14 };
        return view! {
            <span class=format!("{cls} cmp-avatar-logo") role="img" aria-label=name>
                <Icon name="spark" size=icon_size />
            </span>
        }
        .into_any();
    }
    let initials = initials_of(&name);
    view! {
        <span class=cls role="img" aria-label=name>
            {initials}
        </span>
    }
    .into_any()
}

/* -------------------------------------------- buttons */

#[component]
pub fn PrimaryButton(
    #[prop(optional)] icon: Option<&'static str>,
    #[prop(default = false)] disabled: bool,
    #[prop(default = false)] full_width: bool,
    #[prop(optional)] on_click: Option<Callback<()>>,
    children: Children,
) -> impl IntoView {
    let cls = if full_width {
        "cmp-btn-primary cmp-btn-full"
    } else {
        "cmp-btn-primary"
    };
    view! {
        <button
            type="button"
            class=cls
            disabled=disabled
            on:click=move |_| {
                if let Some(cb) = on_click {
                    cb.run(());
                }
            }
        >
            {icon.map(|name| view! { <Icon name=name size=15 /> })}
            {children()}
        </button>
    }
}

#[component]
pub fn SecondaryButton(
    #[prop(optional)] icon: Option<&'static str>,
    #[prop(default = false)] disabled: bool,
    #[prop(default = false)] full_width: bool,
    #[prop(optional)] on_click: Option<Callback<()>>,
    children: Children,
) -> impl IntoView {
    let cls = if full_width {
        "cmp-btn-secondary cmp-btn-full"
    } else {
        "cmp-btn-secondary"
    };
    view! {
        <button
            type="button"
            class=cls
            disabled=disabled
            on:click=move |_| {
                if let Some(cb) = on_click {
                    cb.run(());
                }
            }
        >
            {icon.map(|name| view! { <Icon name=name size=15 /> })}
            {children()}
        </button>
    }
}

#[component]
pub fn KebabButton(
    #[prop(default = "horizontal")] orientation: &'static str,
    #[prop(default = "More actions")] label: &'static str,
    #[prop(optional)] children: Option<ChildrenFn>,
) -> impl IntoView {
    let (open, set_open) = signal(false);
    let wrap_ref = NodeRef::<leptos::html::Span>::new();
    let has_menu = children.is_some();

    // Outside mousedown closes the menu, as in the React
    // version: one document listener for the component's life,
    // acting only while the menu is open.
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
            if let (Some(span), Some(target)) = (wrap_ref.get_untracked(), ev.target()) {
                let span_node: &web_sys::Node = span.as_ref();
                if let Ok(target_node) = target.dyn_into::<web_sys::Node>() {
                    if span_node.contains(Some(&target_node)) {
                        return;
                    }
                }
            }
            set_open.set(false);
        }) as Box<dyn Fn(web_sys::MouseEvent)>);
        let _ = document.add_event_listener_with_callback(
            "mousedown",
            cb.as_ref().unchecked_ref(),
        );
        // The listener itself is forgotten (leaked) by
        // design, but it goes inert on disposal: firing on
        // disposed signals after unmount traps the app.
        let alive_cleanup = alive.clone();
        on_cleanup(move || {
            alive_cleanup.store(false, std::sync::atomic::Ordering::Relaxed);
        });
        cb.forget();
    });

    let icon = if orientation == "horizontal" {
        "dots"
    } else {
        "dots-vertical"
    };
    view! {
        <span class="cmp-kebab-wrap" node_ref=wrap_ref>
            <button
                type="button"
                class="cmp-kebab"
                aria-label=label
                aria-haspopup=has_menu.then_some("menu")
                aria-expanded=move || has_menu.then_some(open.get().to_string())
                on:click=move |_| set_open.update(|v| *v = !*v)
            >
                <Icon name=icon size=16 />
            </button>
            {move || {
                if open.get() {
                    children.as_ref().map(|render_menu| {
                        view! {
                            <div
                                class="cmp-kebab-menu"
                                role="menu"
                                on:click=move |_| set_open.set(false)
                            >
                                {render_menu()}
                            </div>
                        }
                    })
                } else {
                    None
                }
            }}
        </span>
    }
}

#[component]
pub fn CreateAffordance(
    variant: &'static str,
    #[prop(optional, into)] label: Option<String>,
    #[prop(optional)] on_create: Option<Callback<()>>,
) -> impl IntoView {
    let label = label.unwrap_or_else(|| "New".to_string());
    if variant == "row" {
        return view! {
            <button
                type="button"
                class="cmp-add-row"
                on:click=move |_| {
                    if let Some(cb) = on_create {
                        cb.run(());
                    }
                }
            >
                <Icon name="plus" size=14 />
                {format!(" Add {label}")}
            </button>
        }
        .into_any();
    }
    view! {
        <span class="cmp-split">
            <button
                type="button"
                class="cmp-split-main"
                on:click=move |_| {
                    if let Some(cb) = on_create {
                        cb.run(());
                    }
                }
            >
                <Icon name="plus" size=14 />
                {label.clone()}
            </button>
            <button
                type="button"
                class="cmp-split-chevron"
                aria-label=format!("More {label} options")
            >
                <Icon name="chevron-down" size=14 />
            </button>
        </span>
    }
    .into_any()
}

/* -------------------------------------- pills & chips */

#[component]
pub fn StagePill(label: String, #[prop(into)] tone_class: String) -> impl IntoView {
    view! {
        <span class=format!("cmp-pill cmp-pill-{tone_class}")>
            <span class="cmp-pill-dot"></span>
            {label}
        </span>
    }
}

#[component]
pub fn RecordChip(
    name: String,
    #[prop(optional, into)] logo_src: Option<String>,
    #[prop(optional)] on_click: Option<Callback<()>>,
) -> impl IntoView {
    let tile = match &logo_src {
        Some(src) => view! { <img class="cmp-chip-logo" src=src.clone() alt="" /> }.into_any(),
        None => {
            let first = initials_of(&name).chars().take(1).collect::<String>();
            view! {
                <span class=format!("cmp-chip-tile cmp-hue-{}", hue_index(&name))>{first}</span>
            }
            .into_any()
        }
    };
    view! {
        <button
            type="button"
            class="cmp-chip"
            on:click=move |_| {
                if let Some(cb) = on_click {
                    cb.run(());
                }
            }
        >
            {tile}
            <span class="cmp-chip-name">{name}</span>
        </button>
    }
}

/* ----------------------------------------- empty text */

#[component]
pub fn InlineEmptyText(children: Children) -> impl IntoView {
    view! { <p class="cmp-empty-inline">{children()}</p> }
}

#[component]
pub fn EmptyStateFull(
    headline: String,
    copy: String,
    #[prop(optional, into)] cta_label: Option<String>,
) -> impl IntoView {
    view! {
        <div class="cmp-empty-full">
            // Original line illustration drawn for this product:
            // an open tray with a rising marker.
            <svg
                class="cmp-empty-art"
                width="120"
                height="84"
                viewBox="0 0 120 84"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
            >
                <rect x="30" y="10" width="60" height="46" rx="8" />
                <circle cx="60" cy="33" r="11" />
                <path d="M60 27.5v11M54.5 33h11" />
                <path d="M42 68h36" />
            </svg>
            <h3 class="cmp-empty-headline">{headline}</h3>
            <p class="cmp-empty-copy">{copy}</p>
            {cta_label.map(|label| view! { <PrimaryButton>{label}</PrimaryButton> })}
        </div>
    }
}
