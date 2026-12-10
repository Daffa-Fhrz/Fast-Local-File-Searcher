//! Text extraction for the supported document types.
//!
//! Plain text and source code files are read directly as UTF-8, while PDFs
//! are handled by [`pdf_extract`]. Every failure mode is reported through
//! [`ExtractError`] instead of panicking, so the indexer can skip broken
//! files and keep going.

use std::fs;
use std::path::{Path, PathBuf};

use thiserror::Error;

/// File extensions that are read directly as UTF-8 text.
pub const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "rs", "ts", "tsx", "js", "py", "json", "toml", "html", "css",
];

/// Extension handled by the PDF extractor.
pub const PDF_EXTENSION: &str = "pdf";

/// Errors returned while extracting text from a file.
#[derive(Debug, Error)]
pub enum ExtractError {
    /// The path has no extension, so its type cannot be determined.
    #[error("file has no extension: {path}")]
    MissingExtension {
        /// Path that was inspected.
        path: PathBuf,
    },

    /// The extension is not one of the supported types.
    #[error("unsupported file extension '{extension}' for {path}")]
    UnsupportedExtension {
        /// Path that was inspected.
        path: PathBuf,
        /// Lowercased extension that is not supported.
        extension: String,
    },

    /// The file could not be read from disk.
    #[error("failed to read {path}: {source}")]
    Io {
        /// Path that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// The bytes of a text file are not valid UTF-8.
    #[error("{path} is not valid UTF-8 text")]
    InvalidUtf8 {
        /// Path of the offending file.
        path: PathBuf,
    },

    /// The PDF extractor failed (corrupted, encrypted, image-only, ...).
    #[error("failed to extract text from PDF {path}: {message}")]
    Pdf {
        /// Path of the offending PDF.
        path: PathBuf,
        /// Message reported by the PDF extractor.
        message: String,
    },
}

/// Return the lowercased extension of `path`, if it has one.
fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
}

/// Whether `path` is a file type this extractor can handle.
///
/// Intended for the scanner in a later step, so both modules agree on the
/// supported extensions.
pub fn is_supported(path: &Path) -> bool {
    match extension_of(path) {
        Some(extension) => {
            extension == PDF_EXTENSION || TEXT_EXTENSIONS.contains(&extension.as_str())
        }
        None => false,
    }
}

/// Extract the plain text content of `path`.
///
/// # Errors
///
/// Returns [`ExtractError`] when the file has no/unsupported extension, cannot
/// be read, is not valid UTF-8 (text files), or cannot be parsed as a PDF.
pub fn extract_text(path: &Path) -> Result<String, ExtractError> {
    let extension = extension_of(path).ok_or_else(|| ExtractError::MissingExtension {
        path: path.to_path_buf(),
    })?;

    if extension == PDF_EXTENSION {
        return extract_pdf(path);
    }

    if TEXT_EXTENSIONS.contains(&extension.as_str()) {
        return extract_plain_text(path);
    }

    Err(ExtractError::UnsupportedExtension {
        path: path.to_path_buf(),
        extension,
    })
}

/// Read the raw bytes of `path`, mapping I/O failures to [`ExtractError::Io`].
fn read_bytes(path: &Path) -> Result<Vec<u8>, ExtractError> {
    fs::read(path).map_err(|source| ExtractError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Read a text/code file and validate that it is UTF-8.
fn extract_plain_text(path: &Path) -> Result<String, ExtractError> {
    let bytes = read_bytes(path)?;
    String::from_utf8(bytes).map_err(|_| ExtractError::InvalidUtf8 {
        path: path.to_path_buf(),
    })
}

/// Delegate PDF parsing to `pdf-extract`.
fn extract_pdf(path: &Path) -> Result<String, ExtractError> {
    pdf_extract::extract_text(path).map_err(|error| ExtractError::Pdf {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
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
                "fast-file-searcher-extractor-{}-{id}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    /// Build a tiny but valid single-page PDF containing `text`.
    fn build_simple_pdf(text: &str) -> Vec<u8> {
        let content = format!("BT /F1 24 Tf 72 720 Td ({text}) Tj ET");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
                .to_string(),
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        ];

        let mut pdf = String::from("%PDF-1.4\n");
        let mut offsets = Vec::with_capacity(objects.len());
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", index + 1, object));
        }

        let xref_offset = pdf.len();
        pdf.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
        pdf.push_str("0000000000 65535 f \n");
        for offset in offsets {
            pdf.push_str(&format!("{offset:010} 00000 n \n"));
        }
        pdf.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        ));

        pdf.into_bytes()
    }

    #[test]
    fn extracts_text_and_markdown_files() {
        let dir = TempDir::new();

        let txt = dir.path().join("notes.txt");
        std::fs::write(&txt, "search me instantly").expect("write txt");
        assert_eq!(
            extract_text(&txt).expect("extract txt"),
            "search me instantly"
        );

        let markdown = dir.path().join("readme.md");
        std::fs::write(&markdown, "# Title\n\nBody text.").expect("write md");
        assert_eq!(
            extract_text(&markdown).expect("extract md"),
            "# Title\n\nBody text."
        );
    }

    #[test]
    fn extracts_source_code_files() {
        let dir = TempDir::new();
        let cases = [
            ("main.rs", "fn main() { println!(\"hi\"); }"),
            ("app.tsx", "export const App = () => null;"),
            ("script.py", "print('hi')"),
            ("config.json", "{\"key\": \"value\"}"),
            ("index.html", "<p>hello</p>"),
        ];

        for (name, contents) in cases {
            let path = dir.path().join(name);
            std::fs::write(&path, contents).expect("write code file");
            assert_eq!(
                extract_text(&path).expect("extract code"),
                contents,
                "unexpected content for {name}"
            );
        }
    }

    #[test]
    fn extension_matching_is_case_insensitive() {
        let dir = TempDir::new();
        let path = dir.path().join("README.MD");
        std::fs::write(&path, "uppercase extension").expect("write file");

        assert_eq!(
            extract_text(&path).expect("extract uppercase extension"),
            "uppercase extension"
        );
    }

    #[test]
    fn rejects_unsupported_extension() {
        let dir = TempDir::new();
        let path = dir.path().join("photo.png");
        std::fs::write(&path, b"not really a png").expect("write file");

        let error = extract_text(&path).expect_err("unsupported extension must fail");
        match error {
            ExtractError::UnsupportedExtension { extension, .. } => {
                assert_eq!(extension, "png");
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn reports_missing_extension() {
        let dir = TempDir::new();
        let path = dir.path().join("README");
        std::fs::write(&path, "no extension here").expect("write file");

        let error = extract_text(&path).expect_err("missing extension must fail");
        assert!(matches!(error, ExtractError::MissingExtension { .. }));
    }

    #[test]
    fn reports_missing_file_as_io_error() {
        let dir = TempDir::new();
        let path = dir.path().join("does-not-exist.txt");

        let error = extract_text(&path).expect_err("missing file must fail");
        match error {
            ExtractError::Io { source, .. } => {
                assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn reports_invalid_utf8_without_panicking() {
        let dir = TempDir::new();
        let path = dir.path().join("binary.txt");
        std::fs::write(&path, [0xFF, 0xFE, 0x00, 0x80]).expect("write bytes");

        let error = extract_text(&path).expect_err("invalid UTF-8 must fail");
        assert!(matches!(error, ExtractError::InvalidUtf8 { .. }));
    }

    #[test]
    fn extracts_text_from_pdf() {
        let dir = TempDir::new();
        let path = dir.path().join("hello.pdf");
        std::fs::write(&path, build_simple_pdf("Hello PDF")).expect("write pdf");

        let text = extract_text(&path).expect("extract pdf text");
        assert!(text.contains("Hello"), "unexpected PDF text: {text:?}");
    }

    #[test]
    fn reports_corrupted_pdf_as_error() {
        let dir = TempDir::new();
        let path = dir.path().join("broken.pdf");
        std::fs::write(&path, b"this is definitely not a pdf").expect("write file");

        let error = extract_text(&path).expect_err("corrupted PDF must fail");
        assert!(matches!(error, ExtractError::Pdf { .. }));
    }

    #[test]
    fn is_supported_matches_known_extensions() {
        assert!(is_supported(Path::new("notes.txt")));
        assert!(is_supported(Path::new("paper.PDF")));
        assert!(is_supported(Path::new("main.rs")));
        assert!(!is_supported(Path::new("image.png")));
        assert!(!is_supported(Path::new("README")));
    }
}
