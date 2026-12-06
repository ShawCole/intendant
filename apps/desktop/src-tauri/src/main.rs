//! Desktop shell entry point.
//!
//! The shell is a platform bridge only: it opens the window on
//! the shared UI and carries no domain logic and no domain state.
//! Layout, preferences, and all product state live behind the
//! product's own surfaces, exactly as in the web deployment.

// Prevents an additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running the desktop shell");
}
