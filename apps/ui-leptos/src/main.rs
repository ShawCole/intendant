mod agents;
mod api;
mod app;
mod components;
mod crm;
mod crm2;
#[cfg(feature = "harness")]
mod harness;
#[cfg(feature = "harness")]
mod harness2;
mod icons;
mod keymap;
mod panes;
mod shell;

#[cfg(feature = "harness")]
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
    // The mount handle owns the app's reactive root: dropping it
    // disposes the app, so it is deliberately leaked for the
    // page's lifetime (the same arrangement mount_to_body uses).
    //
    // Phase 4 cutover (ledger 235): the application is the
    // shipped surface. The grading harness stays in the tree
    // behind the `harness` cargo feature — a harness build
    // serves it by default and reaches the application at
    // ?app, exactly as the port was exercised through
    // Phase 3; the shipped build does not contain it.
    #[cfg(feature = "harness")]
    {
        let app_mode = web_sys::window()
            .and_then(|w| w.location().search().ok())
            .map(|search| {
                web_sys::UrlSearchParams::new_with_str(&search)
                    .map(|params| params.has("app"))
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        if app_mode {
            std::mem::forget(leptos::mount::mount_to(root, app::App));
        } else {
            std::mem::forget(leptos::mount::mount_to(root, HarnessApp));
        }
    }
    #[cfg(not(feature = "harness"))]
    {
        std::mem::forget(leptos::mount::mount_to(root, app::App));
    }
}
