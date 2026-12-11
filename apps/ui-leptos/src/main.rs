mod components;
mod crm;
mod crm2;
mod harness;
mod harness2;
mod icons;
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
    let handle = leptos::mount::mount_to(root, HarnessApp);
    // The mount handle owns the app's reactive root: dropping it
    // disposes the app, so it is deliberately leaked for the
    // page's lifetime (the same arrangement mount_to_body uses).
    std::mem::forget(handle);
}
