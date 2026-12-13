# DropDock v1.3.0 — Audit Fixes & Verification Changelog

Semua 22 temuan audit (1 Critical, 5 High, 10 Medium, 6 Low) dari laporan `AUDIT_REPORT.md` telah diterapkan pada source code ini.

## Ringkasan Perbaikan per File

### Rust Engine (`crates/engine/`)
- **`crates/engine/Cargo.toml`** (`HIGH-05`): Memisahkan dependensi `trash = "5.4"` untuk target non-Windows dan fitur `coinit_apartmentthreaded` khusus `cfg(windows)` agar engine dapat dikompilasi dan diuji lintas OS.
- **`crates/engine/src/post_actions.rs`** (`HIGH-01`): Menambahkan proteksi Zip Bomb (`MAX_ZIP_ENTRIES = 10_000`, `MAX_ZIP_UNCOMPRESSED_BYTES = 10 GiB`, `MAX_ZIP_COMPRESSION_RATIO = 100`, penolakan symlink, streaming `Read::take` cap) serta deduplikasi folder tujuan (`(1)`, `(2)`, dst.) agar tidak menimpa file yang sudah ada.
- **`crates/engine/src/settings.rs`** (`HIGH-02`): Menghapus (`None`) `proxy_password` saat `export_settings_json` agar kredensial proxy tidak bocor ke file ekspor + unit test regresi.
- **`crates/engine/src/manager.rs`** (`HIGH-03`): Membersihkan `item.headers_json = "{}"` begitu unduhan mencapai status `Completed` agar header sensitif (`Cookie`, `Authorization`) tidak tersimpan permanen di SQLite.
- **`crates/engine/src/probe.rs`** (`HIGH-04`, `LOW-04`): Menambahkan `redirect::Policy` khusus yang memblokir downgrade protokol `HTTPS -> HTTP` serta mengganti `DEFAULT_USER_AGENT` menjadi dinamis menggunakan `env!("CARGO_PKG_VERSION")`.
- **`crates/engine/src/motw.rs`** (`MED-01`, `LOW-05`): Menggunakan `to_windows_long_path(final_path)` untuk penulisan NTFS ADS `:Zone.Identifier` (>260 karakter) dan meng-gate `tracing::warn` di bawah `#[cfg(windows)]`.
- **`crates/engine/src/grabber.rs`** (`MED-02`): Mengganti `resp.text()` tanpa batas menjadi streaming `resp.chunk().await` dengan batas 4 MiB (`MAX_HTML_BYTES`), `User-Agent`, dan timeout 20 detik.
- **`crates/engine/src/writer.rs`** (`MED-03`, `LOW-05`): Menghapus `oneshot` ACK per-chunk pada `PositionalWriter::write_at` (diganti bounded pipelined `mpsc` + `Arc<Mutex<Option<String>>>` fatal error) dan menyederhanakan `is_disk_full_error` (`clippy::needless_bool`).
- **`crates/engine/src/integrity.rs`** (`MED-08`, `LOW-01`): Menambahkan batas baca 20 GiB (`Read::take`) pada `verify_zip_archive` dan menghapus header `"x-goog-hash"` dari loop hex 64-karakter SHA-256.

### Tauri Backend (`src-tauri/src/`)
- **`src-tauri/src/ipc.rs`, `lib.rs`, `native_messaging.rs`, `mini_window.rs`** (`CRIT-01`): Menambahkan `PendingDetectedHeaders` pada `AppState` agar header autentikasi (`Cookie`/`Referer`/`User-Agent`) dari ekstensi browser tetap diteruskan saat mode `AskEachTime` dikonfirmasi di Mini Window, dan otomatis dibersihkan saat ditutup atau berasal dari clipboard/CLI.
- **`src-tauri/src/clipboard_monitor.rs`, `lib.rs`, `ipc.rs`** (`MED-09`): Menambahkan `clipboard_monitoring: AtomicBool` yang disinkronkan saat startup/update/import/reset untuk menghilangkan polling SQLite setiap 750ms, serta menambahkan batas `GlobalSize` + RAII guard `GlobalUnlock` pada pembacaan Win32 clipboard.

### Frontend React & TypeScript (`src/`)
- **`src/stores/appStore.ts`** (`MED-04`): Membersihkan ID unduhan yang sudah dihapus dari `downloadSpeedHistory` agar tidak terjadi kebocoran memori dan menjaga stabilitas referensi objek.
- **`src/app/App.tsx`** (`MED-05`, `MED-07`): Menerapkan `React.lazy` + `Suspense` untuk halaman sekunder (`CategoryPage`, `DetailFilesPage`, `DownloadDetailPage`, `GrabberPage`, `SettingsPage`) dan menambahkan guard `disposed` pada seluruh `await listen(...)` agar listener Tauri tidak bocor saat unmount.
- **`src/features/settings/ExtensionsSettingsTab.tsx`** (`MED-06`): Membatasi polling deteksi browser (maksimal 20 siklus, interval 3 detik) dengan guard `document.hidden` dan `inFlight`.
- **`src/features/downloads/DownloadDetailPage.tsx`** (`MED-07`, `MED-10`): Menambahkan guard `document.hidden` + `inFlight` pada polling detail 450ms serta memperlebar kolom `Save Path` menjadi `md:col-span-2` agar path panjang tidak terpotong sempit.
- **`src/ui/SpeedChart.tsx`** (`MED-10`): Menambahkan headroom vertikal 15% (`rawMax * 1.15`) agar puncak kurva kecepatan tidak terpotong.
- **`src/features/mini/MiniWindowPage.tsx`** (`LOW-02`): Menghapus seluruh 6 path hardcoded `C:\Users\DropDock\Downloads` dan menggantinya dengan fallback dinamis berbasis `activeLibrary?.rootDir` / `payload.saveDir`.
- **`src/locales/en-US.json`, `src/locales/id-ID.json`, `src/features/grabber/GrabberPage.tsx`** (`LOW-03`): Memperbaiki pluralisasi dinamis `link/links` dan `page/pages` pada `grabber.summaryBadge`.

### Ekstensi Browser, Konfigurasi & Pengujian
- **`extension/src/popup.ts`** (`LOW-04`): Memperbarui fallback versi host dari `"1.1"` menjadi `"1.3.0"`.
- **`knip.json`** (`LOW-05`): Menambahkan `extension/src/content.ts` ke daftar `entry`.
- **`tests/verify_*.py`** (`LOW-05`): Mengganti `"pnpm.cmd"` menjadi `(shutil.which("pnpm") or "pnpm.cmd")` di seluruh 11 skrip Playwright agar portabel lintas OS.
- **`test.bat`**: Runner double-click Windows x64 dengan 9 gerbang pengujian (Cargo, Vitest, TypeScript, Biome, Knip, Playwright) serta opsi build installer NSIS 64-bit.

## Cara Build Installer 64-Bit (`.exe`) di Windows x64

Karena lingkungan sandbox audit berjalan di Linux tanpa Windows MSVC SDK / WebView2 / `pnpm`, kompilasi binary native Windows `.exe` dilakukan langsung di mesin Windows x64 Anda:

1. Ekstrak seluruh isi ZIP ini ke folder lokal (misalnya `C:\Projects\DropDock`).
2. Pastikan **Node.js 20.19+**, **pnpm**, **Rust (`x86_64-pc-windows-msvc`)**, dan **Python 3 + Playwright** sudah terpasang.
3. **Double-click `test.bat`** untuk menjalankan seluruh 9 gerbang pengujian penuh secara otomatis.
4. Untuk membuat installer 64-bit NSIS (`.exe`), jalankan `scripts\build-installer.bat` atau `pnpm tauri build` — hasil installer akan berada di:
   `src-tauri\target\release\bundle\nsis\DropDock_1.3.0_x64-setup.exe`
