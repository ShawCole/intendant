mod api;
mod app;
mod components;
mod crm;
mod crm2;
mod harness;
mod harness2;
mod icons;
mod keymap;
mod panes;
mod shell;

use harness::HarnessApp;
use wasm_bindgen::JsCast;

fn main() {
    console_error_panic_hook::set_once();
    let root = web_sys::window()
        .expect("browser window")
        .document()
        .expect("browser document")
        .get_element_by_id("root")
        .expect("root element")
        .dyn_into::<web_sys::HtmlElement>()
        .expect("root is an html element");
    // Until the Phase 4 cutover, the harness stays the default
    // surface and the application shell is reached at ?app —
    // the two share the crate so the port is exercised against
    // the live server throughout Phase 3.
    let app_mode = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .map(|search| {
            web_sys::UrlSearchParams::new_with_str(&search)
                .map(|params| params.has("app"))
                .unwrap_or(false)
        })
        .unwrap_or(false);
    // The mount handle owns the app's reactive root: dropping it
    // disposes the app, so it is deliberately leaked for the
    // page's lifetime (the same arrangement mount_to_body uses).
    if app_mode {
        std::mem::forget(leptos::mount::mount_to(root, app::App));
    } else {
        std::mem::forget(leptos::mount::mount_to(root, HarnessApp));
    }
}
