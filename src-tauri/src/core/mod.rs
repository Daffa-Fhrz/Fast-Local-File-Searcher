//! Core logic: file scanning, text extraction, and Tantivy indexing.
//!
//! Nothing in this module may depend on the `tauri` crate.

pub mod extractor;
pub mod indexer;
pub mod scanner;

pub use extractor::{extract_text, ExtractError};
pub use indexer::{IndexStats, SearchEngine, SearchResult};
pub use scanner::scan_directory;
