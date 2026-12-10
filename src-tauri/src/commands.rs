//! Thin Tauri command layer.
//!
//! Commands only receive frontend input, call the matching function in
//! [`crate::core`], and flatten errors into `String` for the frontend.

use std::path::Path;

use tauri::State;

use crate::core::{IndexStats, SearchResult};
use crate::AppState;

/// `SPEC.md` caps the number of returned hits at 50.
const SEARCH_RESULT_LIMIT: usize = 50;

/// Scan `path` recursively and rebuild the search index.
///
/// Indexing is CPU/IO-bound, so it runs on a blocking worker to keep the UI
/// responsive.
#[tauri::command]
pub async fn index_directory(
    path: String,
    state: State<'_, AppState>,
) -> Result<IndexStats, String> {
    let engine = state.engine.clone();

    tauri::async_runtime::spawn_blocking(move || {
        engine
            .index_directory(Path::new(&path))
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("indexing task failed: {error}"))?
}

/// Search the index, optionally filtered to a single file extension.
#[tauri::command]
pub async fn search_documents(
    query: String,
    ext_filter: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<SearchResult>, String> {
    let engine = state.engine.clone();

    tauri::async_runtime::spawn_blocking(move || {
        engine
            .search(&query, ext_filter.as_deref(), SEARCH_RESULT_LIMIT)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("search task failed: {error}"))?
}

/// Open `path` with the operating system's default application.
#[tauri::command]
pub fn open_file(path: String) -> Result<(), String> {
    open::that(Path::new(&path)).map_err(|error| format!("failed to open '{path}': {error}"))
}
