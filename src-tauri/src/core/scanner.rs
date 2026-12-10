//! Recursive folder scanner.
//!
//! Walks a directory tree, skips version-control/dependency/build folders and
//! hidden folders, and returns only files the extractor can handle.

use std::path::{Path, PathBuf};

use walkdir::{DirEntry, WalkDir};

use super::extractor::is_supported;

/// Directory names that are never traversed.
pub const IGNORED_DIRECTORIES: &[&str] = &[".git", "node_modules", "target"];

/// Recursively collect supported files below `root`.
///
/// Entries that cannot be read (permission errors, broken links, ...) are
/// skipped so a single bad file never stops the scan. Results are sorted to
/// keep the order stable; a missing or unreadable `root` yields an empty list.
pub fn scan_directory(root: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(should_visit)
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.into_path())
        .filter(|path| is_supported(path))
        .collect();

    paths.sort();
    paths
}

/// Decide whether walkdir should descend into `entry`.
///
/// The root itself is always visited so scanning a folder whose own name is
/// hidden (or even `target`) still works when the user picks it explicitly.
fn should_visit(entry: &DirEntry) -> bool {
    if entry.depth() == 0 || !entry.file_type().is_dir() {
        return true;
    }

    let name = entry.file_name().to_string_lossy();

    if name.starts_with('.') {
        return false;
    }

    !IGNORED_DIRECTORIES
        .iter()
        .any(|ignored| name.eq_ignore_ascii_case(ignored))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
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
                "fast-file-searcher-scanner-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        /// Create `relative` (and its parent folders) inside the temp dir.
        fn write(&self, relative: &str, contents: &str) {
            let path = self.path.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create parent dirs");
            }
            fs::write(path, contents).expect("write fixture file");
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn scans_supported_files_and_skips_ignored_folders() {
        let dir = TempDir::new();
        dir.write("notes.txt", "notes");
        dir.write("README.MD", "markdown");
        dir.write("src/main.rs", "fn main() {}");
        dir.write("data/paper.PDF", "%PDF-1.4");
        dir.write("image.png", "not supported");
        dir.write("no_extension", "not supported either");

        dir.write(".git/config.txt", "ignored");
        dir.write(".git/hooks/pre-commit.txt", "ignored");
        dir.write("node_modules/pkg/index.js", "ignored");
        dir.write("target/debug/output.txt", "ignored");
        dir.write(".hidden/secret.md", "ignored");
        dir.write("src/.cache/cached.txt", "ignored");

        let mut expected = vec![
            dir.path().join("README.MD"),
            dir.path().join("notes.txt"),
            dir.path().join("data/paper.PDF"),
            dir.path().join("src/main.rs"),
        ];
        expected.sort();

        assert_eq!(scan_directory(dir.path()), expected);
    }

    #[test]
    fn returns_empty_list_for_missing_root() {
        let dir = TempDir::new();
        let missing = dir.path().join("does-not-exist");

        assert!(scan_directory(&missing).is_empty());
    }

    #[test]
    fn returns_empty_list_for_empty_root() {
        let dir = TempDir::new();

        assert!(scan_directory(dir.path()).is_empty());
    }

    #[test]
    fn ignores_nested_target_and_node_modules_at_any_depth() {
        let dir = TempDir::new();
        dir.write("crates/app/src/lib.rs", "pub fn a() {}");
        dir.write("crates/app/target/debug/deps/dep.txt", "ignored");
        dir.write("packages/web/node_modules/react/index.js", "ignored");
        dir.write("packages/web/src/App.tsx", "export const App = () => null;");

        let mut expected = vec![
            dir.path().join("crates/app/src/lib.rs"),
            dir.path().join("packages/web/src/App.tsx"),
        ];
        expected.sort();

        assert_eq!(scan_directory(dir.path()), expected);
    }

    #[test]
    fn ignores_folders_whose_name_only_starts_with_a_dot() {
        let dir = TempDir::new();
        dir.write("visible/ok.md", "keep");
        dir.write(".not-allowed/inside.md", "ignore");
        dir.write("nested/.also-hidden/deep.txt", "ignore");

        assert_eq!(
            scan_directory(dir.path()),
            vec![dir.path().join("visible/ok.md")]
        );
    }
}
