//! Backend for the Fast Local File & Document Searcher.
//!
//! All scanning, text extraction, and indexing logic lives in [`core`],
//! which is independent from Tauri so it can be unit tested in isolation.
//! [`commands`] is the thin layer that exposes it to the frontend.

pub mod commands;
pub mod core;

use std::io::Error as IoError;

use tauri::Manager;

use crate::core::SearchEngine;

/// Shared application state injected into every Tauri command.
pub struct AppState {
    /// Search engine backed by the persistent on-disk Tantivy index.
    pub engine: SearchEngine,
}

/// Start the Tauri application.
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let index_dir = app.path().app_data_dir()?.join("index");
            let engine = SearchEngine::open_or_create(&index_dir).map_err(|error| {
                IoError::other(format!(
                    "failed to open the search index at '{}': {error}",
                    index_dir.display()
                ))
            })?;

            app.manage(AppState { engine });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::index_directory,
            commands::search_documents,
            commands::open_file
        ]);

    if let Err(error) = builder.run(tauri::generate_context!()) {
        eprintln!("failed to run the Tauri application: {error}");
    }
}
