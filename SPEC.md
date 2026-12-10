# SPEC: Fast Local File & Document Searcher (MVP)

## 1. Tujuan & Tech Stack
Aplikasi desktop ringan menggunakan **Tauri v2 + Rust (Backend)** dan **React + TypeScript (Frontend)** untuk mengindeks folder lokal serta mencari isi dokumen (`.txt`, `.md`, `.pdf`, dan file kode) secara instan menggunakan `tantivy`.

## 2. Batasan Ruang Lingkup (MVP)
* **TIDAK** perlu real-time file watcher (`notify`) di versi ini; cukup tombol manual "Pilih Folder / Re-index".
* **TIDAK** perlu OCR untuk PDF hasil scan gambar; lewati file PDF yang gagal diekstrak tanpa menghentikan proses indexing.
* **TIDAK** perlu fitur edit dokumen; hanya pencarian, preview snippet hasil, dan tombol buka file di aplikasi bawaan OS.

## 3. Fitur Wajib
1. **Pilih & Indeks Folder:** Pengguna memilih satu folder lokal via dialog OS. Backend Rust memindai file secara rekursif (abaikan `.git`, `node_modules`, `target`, dan folder tersembunyi), mengekstrak teks secara paralel dengan `rayon`, lalu menyimpannya ke indeks `tantivy` lokal.
2. **Pencarian Instan:** Input query di UI (dengan *debounce* ~200ms) mengembalikan maksimal 50 hasil teratas beserta: nama file, path lengkap, ekstensi, skor relevansi, dan *snippet* teks yang cocok.
3. **Filter Ekstensi:** Pengguna dapat memfilter hasil berdasarkan tipe file (Semua, PDF, Markdown/Text, Kode).
4. **Buka File:** Klik item hasil pencarian untuk membuka file dengan aplikasi bawaan OS.

## 4. Kontrak Tauri Commands (`src-tauri/src/commands.rs`)
* `index_directory(path: String) -> Result<IndexStats, String>`
  * `IndexStats`: `{ total_files: usize, indexed_files: usize, skipped_files: usize, duration_ms: u64 }`
* `search_documents(query: String, ext_filter: Option<String>) -> Result<Vec<SearchResult>, String>`
  * `SearchResult`: `{ title: String, path: String, extension: String, snippet: String, score: f32 }`
* `open_file(path: String) -> Result<(), String>`

## 5. Urutan Implementasi
1. Buat `src-tauri/src/core/extractor.rs` + unit test untuk `.txt`, `.md`, file kode, dan `.pdf`.
2. Buat `src-tauri/src/core/scanner.rs` + unit test untuk filter folder/ekstensi.
3. Buat `src-tauri/src/core/indexer.rs` (schema Tantivy, fungsi index, fungsi search + snippet) + unit test.
4. Hubungkan ke `src-tauri/src/commands.rs` dan `src-tauri/src/lib.rs` (dengan `AppState` & `spawn_blocking`).
5. Bangun UI React + TypeScript di `src/App.tsx` dan `src/styles.css` (tombol pilih folder, indikator loading, search bar, filter ekstensi, daftar hasil).