# Fast Local File & Document Searcher

**Fast Local File & Document Searcher** adalah aplikasi desktop ringan untuk memindai, mengindeks, dan mencari isi dokumen lokal secara instan dan luring (*offline*). Aplikasi ini memadukan kecepatan pemrosesan paralel **Rust** dan mesin pencari *full-text* **Tantivy** dengan antarmuka desktop modern berbasis **Tauri v2**, **React**, dan **TypeScript**.

<<<<<<< HEAD
![Tampilan Aplikasi](./docs/screeenshot.jpeg)
=======
![Tampilan Aplikasi](docs/screenshot.jpeg)
>>>>>>> b70a9772bf0b1d9d0e429a2cf3ef42355f349b72

---

## Fitur Utama

- **Pencarian Teks Penuh (*Full-Text Search*):** Menggunakan pustaka **Tantivy** dengan algoritma pemeringkatan relevansi **Okapi BM25** serta penyorotan potongan teks (*snippet*) yang cocok.
- **Ekstraksi Paralel Berkecepatan Tinggi:** Memanfaatkan **Rayon** (`par_iter`) untuk membaca dan mengekstrak teks dari berkas `.txt`, `.md`, `.pdf`, dan kode sumber secara bersamaan di seluruh *core* CPU.
- **Antarmuka Responsif (*Non-Blocking UI*):** Proses pengindeksan dijalankan di *thread* terpisah (`spawn_blocking`) sehingga tampilan aplikasi tidak membeku saat memproses ratusan berkas.
- **Filter Kategori & Akses Cepat:** Menyaring hasil pencarian berdasarkan tipe dokumen (**Semua**, **PDF**, **Markdown/Text**, **Kode**) serta membuka berkas terpilih langsung melalui aplikasi bawaan sistem operasi.
- **Ringan & Sepenuhnya Lokal:** Memanfaatkan WebView bawaan sistem operasi (Tauri v2) tanpa ketergantungan pada koneksi internet atau layanan *cloud*.

---

## Arsitektur Sistem

Aplikasi memisahkan logika inti pencarian (`core/`) dari lapisan jembatan Tauri (`commands.rs`) dan antarmuka pengguna (`src/`).

<<<<<<< HEAD
![Diagram Arsitektur](./docs/architecture.jpeg)
=======
![Diagram Arsitektur](docs/architecture.jpeg)
>>>>>>> b70a9772bf0b1d9d0e429a2cf3ef42355f349b72

---

## Teknologi yang Digunakan

- **Backend & Core Engine:** Rust, Tauri v2, Tantivy (BM25 + Inverted Index), Rayon, WalkDir, `pdf-extract`, `open`
- **Frontend:** React, TypeScript, Vite, CSS

---

## Cara Instalasi & Menjalankan

### Opsi 1: Instalasi Menggunakan Installer (Windows — Disarankan)

Cara tercepat untuk langsung menggunakan aplikasi tanpa perlu memasang Rust atau Node.js:

1. Buka halaman [**GitHub Releases**](https://github.com/Daffa-Fhrz/Fast-Local-File-Searcher/releases/latest) pada repositori ini.
2. Pada bagian **Assets**, unduh berkas *installer* berekstensi `.exe` (contoh: `Fast Local File Searcher_0.1.0_x64-setup.exe`).
3. Klik dua kali berkas `.exe` yang sudah diunduh untuk memulai instalasi.
4. *(Jika muncul peringatan **Windows protected your PC** / SmartScreen)*: Klik **More info**, lalu pilih **Run anyway** (peringatan ini normal muncul karena aplikasi belum memiliki sertifikat *code signing* komersial).
5. Ikuti petunjuk instalasi hingga selesai, lalu buka **Fast Local File Searcher** dari Start Menu atau pintasan Desktop.

---

### Opsi 2: Membangun dari Kode Sumber (*Build from Source*)

#### Prasyarat
Sebelum menjalankan atau membangun aplikasi dari kode sumber, pastikan perangkatmu sudah terpasang:

1. **Rust & Cargo** (versi stabil terbaru via [rustup.rs](https://rustup.rs/))
2. **Node.js** (v18 atau lebih baru) & **npm**
3. **Prasyarat Sistem Tauri v2:**
   - **Windows:** Microsoft Visual Studio C++ Build Tools & WebView2 (biasanya sudah tersedia di Windows 10/11).
   - **Linux/macOS:** Lihat panduan resmi di [Tauri v2 Prerequisites](https://v2.tauri.app/start/prerequisites/).

#### Langkah-langkah
1. **Kloning repositori:**
   ```bash
   git clone https://github.com/Daffa-Fhrz/Fast-Local-File-Searcher.git
   cd Fast-Local-File-Searcher
   ```

2. **Pasang dependensi frontend:**
   ```bash
   npm install
   ```

3. **Jalankan dalam mode pengembangan (*development*):**
   ```bash
   npm run tauri dev
   ```

4. **Bangun aplikasi versi produksi (*release build*):**
   ```bash
   npm run tauri build
   ```
   Berkas eksekusi dan *installer* hasil kompilasi akan tersimpan di `src-tauri/target/release/bundle/`.

---

## Pengujian & Benchmark

### Menjalankan Unit Test
```bash
cd src-tauri
cargo test
```

### Menjalankan Benchmark (`--release`)
Pengujian performa dijalankan pada mode `--release` menggunakan integration test `src-tauri/tests/benchmark.rs`.

**Windows (PowerShell):**
```powershell
cd src-tauri
$env:BENCH_DIR = "C:\path\ke\folder_uji"
$env:BENCH_QUERIES = "kata1,kata2,kata3,kata4,kata5"
cargo test --release --test benchmark -- --ignored --nocapture
```

**Linux / macOS (Bash):**
```bash
cd src-tauri
BENCH_DIR="/path/ke/folder_uji" BENCH_QUERIES="kata1,kata2,kata3,kata4,kata5" cargo test --release --test benchmark -- --ignored --nocapture
```

### Ringkasan Hasil Benchmark

| Skenario Uji | Berkas Terindeks | Ukuran Total Direktori | Cold Run Indexing | Rata-rata Indexing (3 Run) | Rata-rata Waktu Pencarian |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Dokumen PDF Kecil | 2 berkas | 0,44 MB | 116 ms | 89 ms | 1,194 ms |
| Kumpulan Dokumen PDF/Teks | 17 berkas | 20,33 MB | 889 ms | 495 ms | 2,160 ms |
| Direktori Proyek Campuran | 48 berkas | 468,91 MB\* | 405 ms | 206 ms | 1,856 ms |

*\*Catatan: Pada skenario direktori proyek campuran, total ukuran mencakup berkas non-dokumen/biner yang otomatis diabaikan oleh scanner; hanya 48 berkas teks dan kode yang dibaca serta diindeks.*

---

## Struktur Direktori

```text
fast-doc-search/
├── package.json
├── src/
│   ├── main.tsx
│   ├── App.tsx
│   └── styles.css
└── src-tauri/
    ├── Cargo.toml
    ├── tests/
    │   └── benchmark.rs
    └── src/
        ├── main.rs
        ├── lib.rs
        ├── commands.rs
        └── core/
            ├── mod.rs
            ├── scanner.rs
            ├── extractor.rs
            └── indexer.rs
```