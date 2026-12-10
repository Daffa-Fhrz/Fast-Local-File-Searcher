//! Tantivy-backed index and search engine.
//!
//! [`SearchEngine`] owns a Tantivy [`Index`] whose schema stores the document
//! title, full path, extension, and extracted body. Indexing replaces the
//! previous contents so re-indexing never produces duplicates.

use std::path::Path;
use std::time::Instant;

use anyhow::{anyhow, Context};
use rayon::prelude::*;
use serde::Serialize;
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, Occur, Query, QueryParser, TermQuery};
use tantivy::schema::document::Value;
use tantivy::schema::{Field, IndexRecordOption, Schema, STORED, STRING, TEXT};
use tantivy::snippet::SnippetGenerator;
use tantivy::{Index, TantivyDocument, Term};

use super::extractor::extract_text;
use super::scanner::scan_directory;

/// Memory budget handed to the Tantivy writer, split across its threads.
const WRITER_MEMORY_BUDGET: usize = 50_000_000;

/// Maximum number of characters in a snippet.
const SNIPPET_MAX_CHARS: usize = 200;

/// Summary of one indexing run, serialized for the frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IndexStats {
    /// Number of supported files found by the scanner.
    pub total_files: usize,
    /// Number of files that were extracted and added to the index.
    pub indexed_files: usize,
    /// Number of files skipped because extraction failed.
    pub skipped_files: usize,
    /// Wall-clock duration of the indexing run.
    pub duration_ms: u64,
}

/// One search hit, serialized for the frontend.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchResult {
    /// File name of the matching document.
    pub title: String,
    /// Full path of the matching document.
    pub path: String,
    /// Lowercased file extension.
    pub extension: String,
    /// HTML snippet with the matched terms wrapped in `<b>` tags.
    pub snippet: String,
    /// Tantivy BM25 relevance score.
    pub score: f32,
}

/// Search engine wrapping a Tantivy index and the fields of its schema.
#[derive(Clone)]
pub struct SearchEngine {
    index: Index,
    title: Field,
    path: Field,
    extension: Field,
    body: Field,
}

impl SearchEngine {
    /// Schema used by the index: title and body are tokenized, path and
    /// extension are stored verbatim, and every field is stored.
    pub fn schema() -> Schema {
        let mut builder = Schema::builder();
        builder.add_text_field("title", TEXT | STORED);
        builder.add_text_field("path", STRING | STORED);
        builder.add_text_field("extension", STRING | STORED);
        builder.add_text_field("body", TEXT | STORED);
        builder.build()
    }

    /// Wrap an existing [`Index`] after resolving the expected fields.
    pub fn new(index: Index) -> Result<Self, anyhow::Error> {
        let schema = index.schema();
        let field = |name: &str| {
            schema
                .get_field(name)
                .with_context(|| format!("index schema is missing the '{name}' field"))
        };

        Ok(Self {
            title: field("title")?,
            path: field("path")?,
            extension: field("extension")?,
            body: field("body")?,
            index,
        })
    }

    /// Open the index in `index_dir`, creating it (and the folder) if needed.
    pub fn open_or_create(index_dir: &Path) -> Result<Self, anyhow::Error> {
        std::fs::create_dir_all(index_dir).with_context(|| {
            format!("failed to create index directory '{}'", index_dir.display())
        })?;

        let index = if index_dir.join("meta.json").exists() {
            Index::open_in_dir(index_dir)
                .with_context(|| format!("failed to open index in '{}'", index_dir.display()))?
        } else {
            Index::create_in_dir(index_dir, Self::schema())
                .with_context(|| format!("failed to create index in '{}'", index_dir.display()))?
        };

        Self::new(index)
    }

    /// Create an ephemeral in-memory engine, mainly used by tests.
    pub fn in_memory() -> Result<Self, anyhow::Error> {
        Self::new(Index::create_in_ram(Self::schema()))
    }

    /// Extract every supported file below `dir` and replace the index content.
    ///
    /// Extraction runs in parallel with rayon. Files that fail to read or
    /// decode are counted in [`IndexStats::skipped_files`] instead of aborting
    /// the run. All documents from the previous run are deleted first, so
    /// re-indexing the same folder never yields duplicates.
    pub fn index_directory(&self, dir: &Path) -> Result<IndexStats, anyhow::Error> {
        if !dir.is_dir() {
            return Err(anyhow!("'{}' is not a readable directory", dir.display()));
        }

        let started = Instant::now();
        let paths = scan_directory(dir);
        let total_files = paths.len();

        let documents: Vec<TantivyDocument> = paths
            .par_iter()
            .filter_map(|path| match extract_text(path) {
                Ok(body) => Some(self.build_document(path, &body)),
                Err(_) => None,
            })
            .collect();

        let indexed_files = documents.len();
        let skipped_files = total_files - indexed_files;

        let mut writer = self
            .index
            .writer::<TantivyDocument>(WRITER_MEMORY_BUDGET)
            .context("failed to create the index writer")?;
        writer
            .delete_all_documents()
            .context("failed to clear the previous index content")?;
        for document in documents {
            writer
                .add_document(document)
                .context("failed to add a document to the index")?;
        }
        writer.commit().context("failed to commit the index")?;

        Ok(IndexStats {
            total_files,
            indexed_files,
            skipped_files,
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }

    /// Search `title` and `body`, optionally restricted to a set of extensions.
    ///
    /// `ext_filter` accepts a single extension or a comma-separated list
    /// (for example `"md,txt"`), which the UI uses for its file-type tabs.
    /// Results are ordered by relevance and capped at `limit`. Each hit gets
    /// an HTML snippet generated from the `body` field; a plain preview is
    /// used when the body has no matching term (for example a title-only hit).
    pub fn search(
        &self,
        query: &str,
        ext_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SearchResult>, anyhow::Error> {
        let trimmed = query.trim();
        if trimmed.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }

        let query_parser = QueryParser::for_index(&self.index, vec![self.title, self.body]);
        let parsed = query_parser
            .parse_query(trimmed)
            .with_context(|| format!("failed to parse the query '{trimmed}'"))?;

        let extension_filter: Vec<String> = ext_filter
            .map(|extensions| {
                extensions
                    .split(',')
                    .map(|extension| {
                        extension
                            .trim()
                            .trim_start_matches('.')
                            .to_ascii_lowercase()
                    })
                    .filter(|extension| !extension.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let query: Box<dyn Query> = if extension_filter.is_empty() {
            parsed
        } else {
            let extension_queries: Vec<(Occur, Box<dyn Query>)> = extension_filter
                .into_iter()
                .map(|extension| {
                    let term = Term::from_field_text(self.extension, &extension);
                    let extension_query: Box<dyn Query> =
                        Box::new(TermQuery::new(term, IndexRecordOption::Basic));
                    (Occur::Should, extension_query)
                })
                .collect();

            Box::new(BooleanQuery::new(vec![
                (Occur::Must, parsed),
                (Occur::Must, Box::new(BooleanQuery::new(extension_queries))),
            ]))
        };

        let reader = self
            .index
            .reader()
            .context("failed to open the index reader")?;
        let searcher = reader.searcher();
        let top_docs = searcher
            .search(query.as_ref(), &TopDocs::with_limit(limit).order_by_score())
            .context("failed to execute the search")?;

        let mut snippet_generator = SnippetGenerator::create(&searcher, query.as_ref(), self.body)
            .context("failed to create the snippet generator")?;
        snippet_generator.set_max_num_chars(SNIPPET_MAX_CHARS);

        let mut results = Vec::with_capacity(top_docs.len());
        for (score, address) in top_docs {
            let document: TantivyDocument = searcher
                .doc(address)
                .context("failed to read a matching document")?;

            let body = stored_text(&document, self.body);
            let mut snippet = snippet_generator.snippet_from_doc(&document).to_html();
            if snippet.is_empty() {
                snippet = body_preview(&body, SNIPPET_MAX_CHARS);
            }

            results.push(SearchResult {
                title: stored_text(&document, self.title),
                path: stored_text(&document, self.path),
                extension: stored_text(&document, self.extension),
                snippet,
                score,
            });
        }

        Ok(results)
    }

    /// Build the Tantivy document for one extracted file.
    fn build_document(&self, path: &Path, body: &str) -> TantivyDocument {
        let mut document = TantivyDocument::new();
        document.add_text(self.title, file_name(path));
        document.add_text(self.path, path.to_string_lossy().as_ref());
        document.add_text(self.extension, extension_of(path));
        document.add_text(self.body, body);
        document
    }
}

/// File name shown as the result title (falls back to the full path).
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Lowercased extension, or an empty string when the file has none.
fn extension_of(path: &Path) -> String {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

/// Read a stored string field, defaulting to an empty string.
fn stored_text(document: &TantivyDocument, field: Field) -> String {
    document
        .get_first(field)
        .and_then(|value| value.as_str())
        .map(str::to_owned)
        .unwrap_or_default()
}

/// First `max_chars` characters of `body`, with an ellipsis when truncated.
fn body_preview(body: &str, max_chars: usize) -> String {
    let mut preview: String = body.chars().take(max_chars).collect();
    if body.chars().count() > max_chars {
        preview.push('…');
    }
    preview
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Temporary directory removed when the test ends.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fast-file-searcher-indexer-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn write(&self, relative: &str, contents: &str) {
            self.write_bytes(relative, contents.as_bytes());
        }

        fn write_bytes(&self, relative: &str, contents: &[u8]) {
            let path = self.path.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create parent dirs");
            }
            fs::write(path, contents).expect("write fixture file");
        }

        fn full_path(&self, relative: &str) -> String {
            self.path.join(relative).to_string_lossy().into_owned()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn engine() -> SearchEngine {
        SearchEngine::in_memory().expect("create in-memory engine")
    }

    #[test]
    fn indexes_files_and_builds_highlighted_snippets() {
        let dir = TempDir::new();
        dir.write(
            "alpha.md",
            "The quick brown fox jumps over the lazy dog near the river.",
        );
        dir.write(
            "beta.txt",
            "Tantivy provides fast full-text search for local documents.",
        );
        dir.write("ignored.png", "unsupported extension");

        let engine = engine();
        let stats = engine
            .index_directory(dir.path())
            .expect("index the directory");

        assert_eq!(stats.total_files, 2);
        assert_eq!(stats.indexed_files, 2);
        assert_eq!(stats.skipped_files, 0);
        assert_eq!(stats.total_files, stats.indexed_files + stats.skipped_files);

        let results = engine.search("tantivy", None, 10).expect("search");
        assert_eq!(results.len(), 1);
        let hit = &results[0];
        assert_eq!(hit.title, "beta.txt");
        assert_eq!(hit.extension, "txt");
        assert_eq!(hit.path, dir.full_path("beta.txt"));
        assert!(hit.score > 0.0, "expected a positive score");
        assert!(
            hit.snippet.to_lowercase().contains("<b>tantivy</b>"),
            "snippet should highlight the term: {}",
            hit.snippet
        );

        let results = engine.search("fox", None, 10).expect("search");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "alpha.md");
        assert!(
            results[0].snippet.contains("<b>fox</b>"),
            "snippet should highlight the term: {}",
            results[0].snippet
        );
    }

    #[test]
    fn searches_the_title_field_too() {
        let dir = TempDir::new();
        dir.write("tantivy_guide.md", "Unrelated content lives in this file.");

        let engine = engine();
        engine
            .index_directory(dir.path())
            .expect("index the directory");

        let results = engine.search("tantivy", None, 10).expect("search");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "tantivy_guide.md");
    }

    #[test]
    fn filters_results_by_extension() {
        let dir = TempDir::new();
        dir.write("notes.md", "shared keyword in markdown");
        dir.write("notes.txt", "shared keyword in plain text");
        dir.write("code.rs", "shared keyword in rust code");

        let engine = engine();
        engine
            .index_directory(dir.path())
            .expect("index the directory");

        assert_eq!(engine.search("shared", None, 10).expect("search").len(), 3);

        let markdown = engine
            .search("shared", Some("md"), 10)
            .expect("search markdown");
        assert_eq!(markdown.len(), 1);
        assert_eq!(markdown[0].title, "notes.md");
        assert_eq!(markdown[0].extension, "md");

        let text = engine
            .search("shared", Some(".TXT"), 10)
            .expect("search text files");
        assert_eq!(text.len(), 1);
        assert_eq!(text[0].title, "notes.txt");
        assert_eq!(text[0].extension, "txt");

        assert!(engine
            .search("shared", Some("pdf"), 10)
            .expect("search pdfs")
            .is_empty());

        let grouped = engine
            .search("shared", Some("md,txt"), 10)
            .expect("search markdown and text");
        assert_eq!(grouped.len(), 2);
        let mut extensions: Vec<&str> = grouped
            .iter()
            .map(|result| result.extension.as_str())
            .collect();
        extensions.sort_unstable();
        assert_eq!(extensions, vec!["md", "txt"]);
    }

    #[test]
    fn reindexing_replaces_previous_documents() {
        let dir = TempDir::new();
        dir.write("one.md", "alpha shared content");
        dir.write("two.txt", "alpha shared content");

        let engine = engine();
        engine.index_directory(dir.path()).expect("first index");
        assert_eq!(engine.search("alpha", None, 10).expect("search").len(), 2);

        let stats = engine.index_directory(dir.path()).expect("second index");
        assert_eq!(stats.total_files, 2);
        assert_eq!(engine.search("alpha", None, 10).expect("search").len(), 2);

        fs::remove_file(dir.path().join("two.txt")).expect("remove fixture");
        let stats = engine.index_directory(dir.path()).expect("third index");
        assert_eq!(stats.total_files, 1);
        assert_eq!(stats.indexed_files, 1);

        let results = engine.search("alpha", None, 10).expect("search");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "one.md");
    }

    #[test]
    fn skips_files_that_fail_extraction() {
        let dir = TempDir::new();
        dir.write("good.txt", "searchable content lives here");
        dir.write_bytes("bad.txt", &[0xFF, 0xFE, 0x00, 0x80]);
        dir.write("image.png", "unsupported extension");

        let engine = engine();
        let stats = engine
            .index_directory(dir.path())
            .expect("index the directory");

        assert_eq!(stats.total_files, 2);
        assert_eq!(stats.indexed_files, 1);
        assert_eq!(stats.skipped_files, 1);

        let results = engine.search("searchable", None, 10).expect("search");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "good.txt");
    }

    #[test]
    fn respects_the_result_limit_and_ignores_empty_queries() {
        let dir = TempDir::new();
        for index in 0..3 {
            dir.write(
                &format!("note-{index}.md"),
                "keyword appears in every document",
            );
        }

        let engine = engine();
        engine
            .index_directory(dir.path())
            .expect("index the directory");

        assert!(engine.search("   ", None, 10).expect("search").is_empty());
        assert!(engine
            .search("keyword", None, 0)
            .expect("search")
            .is_empty());
        assert_eq!(engine.search("keyword", None, 2).expect("search").len(), 2);
        assert_eq!(engine.search("keyword", None, 10).expect("search").len(), 3);
    }

    #[test]
    fn rejects_a_path_that_is_not_a_directory() {
        let dir = TempDir::new();
        dir.write("file.txt", "not a directory");

        let engine = engine();
        let error = engine
            .index_directory(&dir.path().join("file.txt"))
            .expect_err("indexing a file must fail");
        assert!(error.to_string().contains("not a readable directory"));
    }
}
