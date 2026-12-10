import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

/**
 * Mirrors the `IndexStats` struct in `src-tauri/src/core/indexer.rs`
 * (serialized field names are snake_case).
 */
interface IndexStats {
  total_files: number;
  indexed_files: number;
  skipped_files: number;
  duration_ms: number;
}

/**
 * Mirrors the `SearchResult` struct in `src-tauri/src/core/indexer.rs`.
 */
interface SearchResult {
  title: string;
  path: string;
  extension: string;
  snippet: string;
  score: number;
}

type FilterKey = "all" | "pdf" | "text" | "code";

interface FilterOption {
  key: FilterKey;
  label: string;
  extensions: readonly string[] | null;
}

const FILTERS: readonly FilterOption[] = [
  { key: "all", label: "Semua", extensions: null },
  { key: "pdf", label: "PDF", extensions: ["pdf"] },
  { key: "text", label: "Markdown/Text", extensions: ["md", "txt"] },
  {
    key: "code",
    label: "Kode",
    extensions: [
      "rs",
      "ts",
      "tsx",
      "js",
      "py",
      "json",
      "toml",
      "html",
      "css",
    ],
  },
];

const SEARCH_DEBOUNCE_MS = 200;

function extFilterFor(filter: FilterKey): string | null {
  const option = FILTERS.find((item) => item.key === filter);
  return option?.extensions ? option.extensions.join(",") : null;
}

function formatError(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  if (typeof error === "string") {
    return error;
  }
  return String(error);
}

function formatDuration(milliseconds: number): string {
  if (milliseconds >= 1000) {
    return `${(milliseconds / 1000).toFixed(2)} s`;
  }
  return `${milliseconds} ms`;
}

interface SnippetPart {
  text: string;
  highlighted: boolean;
}

/**
 * Split a Tantivy snippet into plain text and highlighted fragments.
 *
 * Only `<b>` / `</b>` are interpreted; everything else stays literal text and
 * is escaped by React, so document content can never inject markup.
 */
function parseSnippet(html: string): SnippetPart[] {
  const parts: SnippetPart[] = [];
  let highlighted = false;
  let cursor = 0;

  for (const match of html.matchAll(/<(\/?)b>/g)) {
    const start = match.index ?? cursor;
    if (start > cursor) {
      parts.push({ text: html.slice(cursor, start), highlighted });
    }
    highlighted = match[1] !== "/";
    cursor = start + match[0].length;
  }

  if (cursor < html.length) {
    parts.push({ text: html.slice(cursor), highlighted });
  }

  return parts.filter((part) => part.text.length > 0);
}

function HighlightedSnippet({ html }: { html: string }) {
  return (
    <span className="snippet">
      {parseSnippet(html).map((part, index) =>
        part.highlighted ? (
          <b key={index}>{part.text}</b>
        ) : (
          <span key={index}>{part.text}</span>
        )
      )}
    </span>
  );
}

export default function App() {
  const [folder, setFolder] = useState<string | null>(null);
  const [stats, setStats] = useState<IndexStats | null>(null);
  const [indexing, setIndexing] = useState(false);

  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<FilterKey>("all");
  const [results, setResults] = useState<SearchResult[]>([]);
  const [searching, setSearching] = useState(false);
  const [hasSearched, setHasSearched] = useState(false);

  const [error, setError] = useState<string | null>(null);

  const searchRequest = useRef(0);

  const handlePickFolder = useCallback(async () => {
    setError(null);

    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "Pilih folder untuk diindeks",
      });

      if (typeof selected !== "string") {
        return;
      }

      setFolder(selected);
      setIndexing(true);
      setStats(null);
      setQuery("");
      setResults([]);
      setHasSearched(false);

      const summary = await invoke<IndexStats>("index_directory", {
        path: selected,
      });
      setStats(summary);
    } catch (cause) {
      setError(formatError(cause));
    } finally {
      setIndexing(false);
    }
  }, []);

  const handleOpenFile = useCallback(async (path: string) => {
    try {
      await invoke("open_file", { path });
    } catch (cause) {
      setError(formatError(cause));
    }
  }, []);

  useEffect(() => {
    const trimmed = query.trim();

    if (!trimmed) {
      searchRequest.current += 1;
      setResults([]);
      setHasSearched(false);
      setSearching(false);
      return;
    }

    setSearching(true);

    const timer = window.setTimeout(() => {
      const requestId = ++searchRequest.current;

      void (async () => {
        try {
          const found = await invoke<SearchResult[]>("search_documents", {
            query: trimmed,
            extFilter: extFilterFor(filter),
          });

          if (requestId === searchRequest.current) {
            setResults(found);
            setHasSearched(true);
            setError(null);
          }
        } catch (cause) {
          if (requestId === searchRequest.current) {
            setResults([]);
            setHasSearched(true);
            setError(formatError(cause));
          }
        } finally {
          if (requestId === searchRequest.current) {
            setSearching(false);
          }
        }
      })();
    }, SEARCH_DEBOUNCE_MS);

    return () => window.clearTimeout(timer);
  }, [query, filter]);

  const trimmedQuery = query.trim();

  const resultsContent = (() => {
    if (indexing) {
      return null;
    }

    if (!trimmedQuery) {
      return (
        <div className="empty-state">
          <h2>{folder ? "Siap mencari" : "Belum ada folder terindeks"}</h2>
          <p>
            {folder
              ? "Ketik kata kunci di atas untuk mencari di seluruh dokumen dalam folder ini."
              : "Klik “Pilih Folder” untuk memindai dokumen lokal, lalu ketik kata kunci untuk mencarinya."}
          </p>
        </div>
      );
    }

    if (searching && results.length === 0) {
      return (
        <div className="empty-state" role="status">
          <span className="spinner" aria-hidden="true" />
          <p>Mencari “{trimmedQuery}”…</p>
        </div>
      );
    }

    if (hasSearched && results.length === 0 && !error) {
      return (
        <div className="empty-state">
          <h2>Tidak ada hasil</h2>
          <p>
            Tidak ada dokumen yang cocok dengan “{trimmedQuery}” pada filter
            ini.
          </p>
        </div>
      );
    }

    if (results.length === 0) {
      return null;
    }

    return (
      <>
        <div className="results-header">
          <span>
            {results.length} hasil untuk “{trimmedQuery}”
          </span>
        </div>
        <ul className="result-list">
          {results.map((result) => (
            <li key={result.path}>
              <button
                type="button"
                className="result-card"
                onClick={() => void handleOpenFile(result.path)}
                title="Buka file dengan aplikasi bawaan"
              >
                <span className="result-top">
                  <span className="result-title">{result.title}</span>
                  <span className="badge">{result.extension || "?"}</span>
                  <span className="score" title="Skor relevansi">
                    {result.score.toFixed(2)}
                  </span>
                </span>
                <span className="result-path" title={result.path}>
                  {result.path}
                </span>
                <HighlightedSnippet html={result.snippet} />
              </button>
            </li>
          ))}
        </ul>
      </>
    );
  })();

  return (
    <div className="app">
      <header className="app-header">
        <div className="app-title">
          <h1>Fast Local File Searcher</h1>
          <p>Indeks dan cari isi dokumen lokal secara instan.</p>
        </div>
        <button
          type="button"
          className="primary"
          onClick={() => void handlePickFolder()}
          disabled={indexing}
        >
          {indexing ? "Mengindeks…" : "Pilih Folder"}
        </button>
      </header>

      {folder && (
        <section className="folder-bar" aria-label="Folder terpilih">
          <span className="folder-label">Folder</span>
          <span className="folder-path" title={folder}>
            {folder}
          </span>
        </section>
      )}

      {indexing && (
        <section className="status-card" role="status">
          <span className="spinner" aria-hidden="true" />
          <div>
            <strong>Sedang mengindeks…</strong>
            <p>File dipindai dan teksnya diekstrak. Jendela ini tetap responsif.</p>
          </div>
        </section>
      )}

      {stats && !indexing && (
        <section className="status-card success" aria-label="Ringkasan indeks">
          <div className="stats-grid">
            <div className="stat">
              <span className="stat-value">{stats.indexed_files}</span>
              <span className="stat-label">file terindeks</span>
            </div>
            <div className="stat">
              <span className="stat-value">{stats.skipped_files}</span>
              <span className="stat-label">file dilewati</span>
            </div>
            <div className="stat">
              <span className="stat-value">{stats.total_files}</span>
              <span className="stat-label">total file</span>
            </div>
            <div className="stat">
              <span className="stat-value">
                {formatDuration(stats.duration_ms)}
              </span>
              <span className="stat-label">durasi</span>
            </div>
          </div>
        </section>
      )}

      {error && (
        <div className="error-banner" role="alert">
          <span>{error}</span>
          <button
            type="button"
            className="link-button"
            onClick={() => setError(null)}
          >
            Tutup
          </button>
        </div>
      )}

      <section className="search-panel">
        <div className="search-row">
          <input
            type="search"
            className="search-input"
            placeholder="Cari kata kunci di dokumen…"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            disabled={indexing}
            aria-label="Kata kunci pencarian"
          />
          {searching && (
            <span className="spinner small" aria-hidden="true" />
          )}
        </div>

        <div className="filters" role="tablist" aria-label="Filter tipe file">
          {FILTERS.map((option) => (
            <button
              key={option.key}
              type="button"
              role="tab"
              aria-selected={filter === option.key}
              className={filter === option.key ? "filter active" : "filter"}
              onClick={() => setFilter(option.key)}
            >
              {option.label}
            </button>
          ))}
        </div>
      </section>

      <section className="results" aria-live="polite">
        {resultsContent}
      </section>
    </div>
  );
}
