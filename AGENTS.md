# AGENTS.md — Fast Local File & Document Searcher

Dokumen ini berisi aturan wajib bagi AI coding agent (OpenCode) saat mengembangkan aplikasi ini. Selalu baca `SPEC.md` sebelum memulai tugas baru.

## 1. Arsitektur & Batasan Modul

* **Pisahkan logika inti dari Tauri:** Semua logika pemindaian file, ekstraksi teks, dan indexing/pencarian `tantivy` **WAJIB** berada di dalam `src-tauri/src/core/`. Modul di `core/` tidak boleh bergantung pada crate `tauri`.
* **Lapisan tipis di `commands.rs`:** File `src-tauri/src/commands.rs` hanya bertugas menerima input dari frontend, memanggil fungsi di `core/`, dan mengembalikan `Result<T, String>`.
* **Jangan blokir Main Thread:** Proses indexing (`index_directory`) dan pencarian (`search_documents`) bersifat CPU/IO-bound. Bungkus eksekusinya dengan `tauri::async_runtime::spawn_blocking` di dalam Tauri command agar UI tidak *freeze*.

## 2. Aturan Coding Rust

* **Dilarang `.unwrap()` dan `.expect()`** di luar kode test (`#[cfg(test)]`). Gunakan propagasi error (`?`), `thiserror` untuk error terstruktur di `core/`, atau `anyhow::Result`.
* **Toleransi File Rusak:** Saat mengekstrak file (terutama `.pdf`), jika satu file gagal dibaca atau rusak, catat jumlahnya di `skipped_files` dan **lanjutkan** proses indexing. Jangan hentikan seluruh proses hanya karena satu file error.
* **Sederhanakan Ownership:** Jika menghadapi konflik *borrow checker* yang rumit pada tipe data kecil (seperti `PathBuf` atau `String` path file), lebih baik lakukan `.clone()` daripada membuat *lifetime annotation* yang kompleks.
* **Jangan tambah crate sembarangan:** Gunakan crate yang sudah terpasang di `src-tauri/Cargo.toml`. Jika benar-benar butuh crate baru, minta persetujuan pengguna terlebih dahulu.

## 3. Aturan Khusus Tauri v2

* Proyek ini menggunakan **Tauri v2**, BUKAN Tauri v1.
* Untuk dialog pemilihan folder, gunakan plugin resmi Tauri v2 (`tauri-plugin-dialog`) dan pastikan izin (*permissions*) terdaftar di `src-tauri/capabilities/default.json`.
* Untuk membuka file dengan aplikasi bawaan OS (`open_file`), gunakan crate `open` (`open::that`) di sisi Rust.

## 4. Aturan Frontend (React + TypeScript)

* **Strict TypeScript:** Hindari penggunaan tipe `any`. Buat `interface` TypeScript (`IndexStats`, `SearchResult`) yang nama field dan tipe datanya persis sama dengan struct Rust di `commands.rs`.
* **API Tauri v2:** Impor `invoke` dari `@tauri-apps/api/core` dan `open` dari `@tauri-apps/plugin-dialog`. Jangan gunakan import Tauri v1 (`@tauri-apps/api/tauri`).
* **Styling:** Gunakan CSS standar di `src/styles.css`. Jangan menginstal library UI tambahan (seperti Tailwind, MUI, atau Bootstrap) tanpa diminta.
* **Keamanan Render Snippet:** Saat merender tag highlight `<b>` dari snippet `tantivy`, lakukan parsing atau sanitasi secara aman agar tidak membuka celah XSS.

## 5. Perintah Verifikasi Wajib

Setiap kali selesai mengubah kode, **WAJIB** jalankan perintah berikut dari direktori yang sesuai dan pastikan tidak ada error sebelum melaporkan selesai:

* **Backend Rust (di dalam folder `src-tauri/`):**
  ```bash
  cargo check
  cargo test
  cargo clippy -- -D warnings
  ```

* **Frontend React + TypeScript (di root proyek, jika mengubah UI):**
  ```bash
  npx tsc --noEmit
  npm run build
  ```

## 6. Alur Kerja Agent

1. Kerjakan **hanya satu langkah** sesuai permintaan pengguna atau urutan di `SPEC.md`.
2. Tulis *unit test* untuk setiap fungsi baru di `src-tauri/src/core/` (gunakan folder sementara seperti `std::env::temp_dir()` untuk test file).
3. Jangan melakukan refactoring besar-besaran pada file yang tidak terkait dengan tugas saat ini.
4. Jika muncul error kompilasi Rust yang sama lebih dari 2 kali berturut-turut, berhenti sejenak, jelaskan akar masalahnya ke pengguna, dan tawarkan pendekatan alternatif.