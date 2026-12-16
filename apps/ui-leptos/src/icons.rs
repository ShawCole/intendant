//! The icon set, ported from the React component library: the
//! same 41 names, the same path data, the same svg presentation
//! attributes. The path markup is static data, injected as the
//! svg's inner HTML so the table stays a table; the rendered
//! result is the same DOM the React version produces.

use leptos::prelude::*;

pub fn icon_path(name: &str) -> &'static str {
    match name {
        "search" => r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.8-3.8"/>"#,
        "home" => r#"<path d="M4 11l8-7 8 7v9a1 1 0 0 1-1 1h-5v-6h-4v6H5a1 1 0 0 1-1-1z"/>"#,
        "inbox" => r#"<path d="M3 13l2.5-8h13L21 13v6a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/><path d="M3 13h5l1.5 3h5L16 13h5"/>"#,
        "folder" => r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#,
        "tasks" => r#"<rect x="4" y="4" width="16" height="16" rx="3"/><path d="M8.5 12.5l2.5 2.5 4.5-5.5"/>"#,
        "document" => r#"<path d="M6 3h8l4 4v14a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z"/><path d="M14 3v4h4"/>"#,
        "chat" => r#"<path d="M4 5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H9l-5 4z"/>"#,
        "mail" => r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 7l9 6 9-6"/>"#,
        "calendar" => r#"<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/>"#,
        "building" => r#"<path d="M4 21V5a1 1 0 0 1 1-1h9a1 1 0 0 1 1 1v16"/><path d="M15 9h4a1 1 0 0 1 1 1v11"/><path d="M2 21h20"/><path d="M7.5 8h3M7.5 12h3M7.5 16h3"/>"#,
        "chart" => r#"<path d="M4 20V10h3v10zM10.5 20V4h3v16zM17 20v-7h3v7z"/>"#,
        "import" => r#"<path d="M12 3v10M8 9.5L12 13l4-3.5"/><path d="M3 17v2a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-2"/>"#,
        "export" => r#"<path d="M12 13V3M8 6.5L12 3l4 3.5"/><path d="M3 17v2a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-2"/>"#,
        "database" => r#"<ellipse cx="12" cy="5.5" rx="8" ry="2.8"/><path d="M4 5.5v13c0 1.6 3.6 2.9 8 2.9s8-1.3 8-2.9v-13"/><path d="M4 12c0 1.6 3.6 2.9 8 2.9s8-1.3 8-2.9"/>"#,
        "sliders" => r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2.2"/><circle cx="9" cy="17" r="2.2"/>"#,
        "help" => r#"<circle cx="12" cy="12" r="9"/><path d="M9.4 9.2A2.7 2.7 0 1 1 12 12.4c-.8.3-1.2.9-1.2 1.9"/><path d="M12 17.2h.01"/>"#,
        "terminal" => r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 9l3 3-3 3M12.5 15.5H17"/>"#,
        "download" => r#"<path d="M12 3v11M7.5 10.5L12 14l4.5-3.5"/><path d="M4 19h16"/>"#,
        "plus" => r#"<path d="M12 4v16M4 12h16"/>"#,
        "chevron-down" => r#"<path d="M5 9.5l7 7 7-7"/>"#,
        "chevron-right" => r#"<path d="M9.5 5l7 7-7 7"/>"#,
        "dots" => r#"<circle cx="5" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="19" cy="12" r="1.4" fill="currentColor" stroke="none"/>"#,
        "dots-vertical" => r#"<circle cx="12" cy="5" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none"/><circle cx="12" cy="19" r="1.4" fill="currentColor" stroke="none"/>"#,
        "x" => r#"<path d="M5 5l14 14M19 5L5 19"/>"#,
        "check" => r#"<path d="M4.5 12.5l5 5 10-11"/>"#,
        "spark" => r#"<path d="M12 3l1.8 5.7L19.5 10l-5.7 1.8L12 17.5l-1.8-5.7L4.5 10l5.7-1.7z"/>"#,
        "user" => r#"<circle cx="12" cy="8" r="3.6"/><path d="M5 20c1.4-3.6 4-5.2 7-5.2s5.6 1.6 7 5.2"/>"#,
        "bell" => r#"<path d="M6 16v-4.5a6 6 0 0 1 12 0V16l1.6 3.2H4.4z"/><path d="M10 21a2.2 2.2 0 0 0 4 0"/>"#,
        "card" => r#"<rect x="3" y="5.5" width="18" height="13" rx="2"/><path d="M3 10h18"/>"#,
        "code" => r#"<path d="M8.5 7L3.5 12l5 5M15.5 7l5 5-5 5"/>"#,
        "globe" => r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.7 2.6 4 5.6 4 9s-1.3 6.4-4 9c-2.7-2.6-4-5.6-4-9s1.3-6.4 4-9z"/>"#,
        "phone" => r#"<path d="M5 4h4l1.5 4.5L8 10a12 12 0 0 0 6 6l1.5-2.5L20 15v4a1.5 1.5 0 0 1-1.6 1.5C10.5 20 4 13.5 3.5 5.6A1.5 1.5 0 0 1 5 4z"/>"#,
        "mic" => r#"<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3"/>"#,
        "send" => r#"<path d="M20 4L10.5 13.5M20 4l-6.5 16-3-6.5L4 10.5z"/>"#,
        "heart" => r#"<path d="M12 20s-7.2-4.6-9.3-9A5.2 5.2 0 0 1 12 6.4 5.2 5.2 0 0 1 21.3 11c-2.1 4.4-9.3 9-9.3 9z"/>"#,
        "heart-filled" => r#"<path d="M12 20s-7.2-4.6-9.3-9A5.2 5.2 0 0 1 12 6.4 5.2 5.2 0 0 1 21.3 11c-2.1 4.4-9.3 9-9.3 9z" fill="currentColor"/>"#,
        "chevron-left" => r#"<path d="M14.5 5l-7 7 7 7"/>"#,
        "star" => r#"<path d="M12 4l2.3 4.9 5.3.6-3.9 3.6 1 5.2L12 15.7l-4.7 2.6 1-5.2-3.9-3.6 5.3-.6z"/>"#,
        "star-filled" => r#"<path d="M12 4l2.3 4.9 5.3.6-3.9 3.6 1 5.2L12 15.7l-4.7 2.6 1-5.2-3.9-3.6 5.3-.6z" fill="currentColor"/>"#,
        "type" => r#"<path d="M5 5.5V4h14v1.5M12 4v16M9 20h6"/>"#,
        "hash" => r#"<path d="M9.5 4L7 20M17 4l-2.5 16M4.5 9h16M3.5 15h16"/>"#,
        "clock" => r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>"#,
        "link" => r#"<path d="M10 14a4.5 4.5 0 0 0 6.4 0l3-3a4.5 4.5 0 0 0-6.4-6.4l-1.5 1.5"/><path d="M14 10a4.5 4.5 0 0 0-6.4 0l-3 3a4.5 4.5 0 0 0 6.4 6.4l1.5-1.5"/>"#,
        _ => "",
    }
}

#[component]
pub fn Icon(name: &'static str, #[prop(default = 20)] size: u32) -> impl IntoView {
    view! {
        <svg
            class="cmp-icon"
            width=size
            height=size
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
            inner_html=icon_path(name)
        ></svg>
    }
}
