# Laporan Audit Menyeluruh — DropDock v1.3.0

- **Repositori:** `zypherianastrid/dropdock` (commit `02d403cb24e6c71660851a4e9c028139fa50d93d`)
- **Tanggal Audit:** 13 Desember 2026
- **Cakupan:** Arsitektur, UI & Aksesibilitas, UX & Alur Pengguna, Performa & Memori, Keamanan (Backend Rust, Tauri IPC, SQLite, Ekstensi Browser, NSIS), Kualitas Kode & Pengujian
- **Total Ukuran Kode Terukur:** 11.970 baris Rust (`crates/engine`) + 6.069 baris Rust (`src-tauri`) + 26.865 baris TypeScript/CSS/i18n (`src/`) + 1.387 baris Ekstensi (`extension/src/`)

## 1. Ringkasan Eksekutif & Skor Kesehatan

DropDock v1.3.0 memiliki fondasi arsitektur yang sangat matang dan rapi untuk aplikasi desktop download manager modern berbasis Tauri v2 + Rust + React 19. Pemisahan pure-Rust engine (`crates/engine`), penggunaan React Aria Components dengan guard primitif UI (0 pelanggaran), paritas i18n penuh (733/733 key `en-US` & `id-ID`), validasi Zip-Slip, dan autentikasi Named Pipe dengan token `constant_time_eq` merupakan nilai plus yang kuat.

Namun, audit menemukan **22 temuan terverifikasi** (1 Kritis, 5 Tinggi, 10 Sedang, 6 Rendah) yang perlu ditangani sebelum rilis produksi penuh—terutama **cacat kritis hilangnya Cookie/Referer/User-Agent pada alur konfirmasi default Mini Window (`AskEachTime`)**, **kerentanan Zip Bomb**, serta **penyimpanan plaintext password proxy dan Cookie sesi di SQLite & file ekspor JSON**.

| Dimensi Audit | Skor | Status | Catatan Utama |
| :--- | :---: | :--- | :--- |
| **UI & Aksesibilitas** | **8.4 / 10** | Baik | Desain Notion-style bersih, 163 `aria-label`, 0 pelanggaran raw HTML; perlu perbaikan truncation tabel, wrapping Save Path, dan headroom SpeedChart. |
| **UX & Alur Kerja** | **7.2 / 10** | Perlu Perbaikan | Alur kerja lengkap, namun bug kritis `CRIT-01` mematahkan unduhan browser terautentikasi pada pengaturan bawaan `AskEachTime`. |
| **Performa & Memori** | **7.4 / 10** | Cukup Baik | Virtualizer >50 baris & Zustand `useShallow` baik; namun ada bottleneck `oneshot` per-chunk di `PositionalWriter`, memory leak `downloadSpeedHistory`, bundle `ipc.ts` 2.349 baris, dan polling 2 detik Registry browser. |
| **Keamanan** | **6.5 / 10** | Perlu Hardening | CSP & capability least-privilege bagus, Named Pipe ber-token; namun ada celah Zip Bomb, plaintext proxy password & cookie di DB/ekspor, redirect header leak, dan MOTW gagal di long-path >240 char. |
| **Kualitas Kode & Build** | **8.0 / 10** | Baik | 55/55 unit test engine lulus, 0 error JSON/syntax; namun `trash` crate mematahkan build Linux, test integrasi 2 GB timeout di debug, dan ada 2 warning Clippy non-Windows. |

**Distribusi Temuan:** `CRITICAL: 1` | `HIGH: 5` | `MEDIUM: 10` | `LOW: 6` (**Total: 22 temuan**)

## 2. Hasil Pengujian Aktual & Batasan Lingkungan Sandbox

Pengujian berikut telah dijalankan secara langsung pada repositori ini di lingkungan sandbox:

| Jenis Pengujian | Hasil | Rincian Terverifikasi |
| :--- | :--- | :--- |
| `cargo test -p engine` (repo asli di Linux) | **GAGAL KOMPILASI** | Gagal pada crate `trash v5.4.0` (`E0433`/`E0599`) karena `crates/engine/Cargo.toml:26` mematikan `default-features` dan hanya menyalakan fitur Windows. |
| `cargo test -p engine` (salinan uji dengan fitur Linux `trash`) | **55/55 Unit PASS, 8/9 Integrasi PASS, 1 TIMEOUT** | Seluruh 55 unit test lulus dalam 3,79 detik; 8 test integrasi lulus; `large_2gb_transfer_pause_reopen_resume_produces_identical_stream_hash` timeout >590 detik (terkait bottleneck `MED-03`). |
| `cargo clippy -p engine --all-targets -- -D warnings` | **2 WARNING (FAIL `-D warnings`)** | `crates/engine/src/motw.rs:3` (`unused_imports`) dan `crates/engine/src/writer.rs:35` (`clippy::needless_bool`) pada target non-Windows. |
| Guard Primitif UI (ekuivalen `check-ui-primitives.mjs`) | **PASS (0 pelanggaran)** | Tidak ada tag mentah `<button>`, `<input>`, `<select>`, `<dialog>`, `<table>`, dll. di luar `src/ui/`. |
| Paritas i18n (`en-US.json` vs `id-ID.json`) | **PASS (733/733 key)** | Seluruh 733 key sinkron 100% di kedua bahasa; ditemukan 1 bug pluralisasi (`1 pages`) di Link Grabber. |
| Validasi Sintaks Python (`tests/verify_*.py`) | **PASS (11/11 file)** | Seluruh 11 skrip Playwright valid secara sintaks Python, namun semuanya meng-hardcode `pnpm.cmd` (khusus Windows). |
| Validasi JSON Manifest/Konfigurasi/Capabilities | **PASS (13/13 file)** | Seluruh file JSON valid. |
| Audit Visual Screenshot (`docs/screenshots/`) | **SELESAI** | Diperiksa secara visual pada `active-transfers-light.png`, `mini-window-detected.png`, `detail-files-dark.png`, dan `link-grabber-dark.png`. |
| Playwright E2E, Vitest, & Build Installer `.exe` 64-bit NSIS | **TIDAK DAPAT DIJALANKAN DI SANDBOX** | Sandbox berjalan di Linux x86_64 dengan Node.js v18.20.4 (tanpa `pnpm`, Playwright, atau Windows MSVC SDK/`xwin`), sedangkan `vite 8.4.1` mensyaratkan Node 20.19+ dan build installer Windows NSIS Tauri v2 membutuhkan target Windows MSVC/WebView2. Gunakan **`test.bat`** di paket ZIP ini pada PC Windows x64 Anda untuk menjalankan seluruh 9 gate uji (Cargo, Vitest, Biome, TypeScript, Knip, Playwright) sekaligus membangun installer `.exe` 64-bit secara otomatis. |

## 3. Daftar Temuan Lengkap (Terverifikasi di Kode Sumber)

### 3.1 Temuan Kritis (CRITICAL)

#### [CRIT-01] Cookie, Referer, dan User-Agent dari ekstensi browser hilang total pada mode konfirmasi default (AskEachTime)
- **Kategori:** Fungsional / UX | **Severity:** `CRITICAL`
- **Lokasi:** `src-tauri/src/native_messaging.rs:1310-1337; src-tauri/src/ipc.rs:333-377`
- **Akar Masalah:** AppSettings::default() menetapkan default_download_behavior = AskEachTime (crates/engine/src/settings.rs:120). Pada native_messaging.rs:1310-1337, saat AskEachTime atau ask_where_to_save aktif, fungsi memanggil open_mini_window_for_url_with_hint(app_handle, valid_url, filename, mime_type, file_size, &source) tanpa meneruskan parameter cookies, referer, maupun user_agent. Akibatnya, ketika pengguna menekan Start Download di Mini Window, accept_detected_download (ipc.rs:361-365) menjalankan start_download tanpa header sesi browser.
- **Dampak:** Semua unduhan browser yang membutuhkan autentikasi/sesi (Google Drive, GitHub private, Cloudflare-gated, forum/LMS, dan file host dengan cek Referer) akan gagal HTTP 401/403 atau mengunduh halaman HTML login pada pengaturan bawaan.
- **Rekomendasi Perbaikan:** Simpan pending_detected_headers (cookies, referer, user_agent) di AppState backend (jangan kirim Cookie ke WebView frontend), lalu gabungkan dan bersihkan secara atomik saat accept_detected_download memanggil manager.start_download_with_headers().

### 3.2 Temuan Tinggi (HIGH)

#### [HIGH-01] Kerentanan Zip Bomb (Decompression Bomb) dan penimpaan file diam-diam pada auto-extract ZIP
- **Kategori:** Keamanan | **Severity:** `HIGH`
- **Lokasi:** `crates/engine/src/post_actions.rs:148-236`
- **Akar Masalah:** extract_zip_safely sudah memvalidasi Zip-Slip (enclosed_name + validate_safe_relative_entry_path), tetapi tidak membatasi total ukuran hasil ekstraksi (uncompressed bytes), jumlah entri maksimum, maupun rasio kompresi. std::io::copy(&mut src, &mut out) di baris 226 mengekstrak tanpa batas, dan dest_dir = parent.join(stem) di baris 169 menimpa file eksisting tanpa deduplikasi.
- **Dampak:** Arsip ZIP berbahaya berukuran kecil (<1 MB) dapat memenuhi seluruh kapasitas disk pengguna (DoS storage) atau menimpa file penting pada folder tujuan saat fitur Auto-Extract Archives aktif.
- **Rekomendasi Perbaikan:** Terapkan batas keras (mis. max 10.000 entri, max 10 GB atau rasio kompresi <= 100x menggunakan Read::take), tolak symlink entry, dan gunakan deduplicate_path untuk folder tujuan jika sudah ada.

#### [HIGH-02] Password proxy disimpan dan diekspor dalam bentuk plaintext tanpa enkripsi
- **Kategori:** Keamanan | **Severity:** `HIGH`
- **Lokasi:** `crates/engine/src/settings.rs:90-91, 274-282`
- **Akar Masalah:** AppSettings menyimpan proxy_password: Option<String> sebagai teks biasa di SQLite (dropdock.db). Lebih parah lagi, export_settings_json (baris 274-282) menserialisasi settings.clone() langsung ke file JSON ekspor tanpa menghapus atau menyensor proxyPassword.
- **Dampak:** Kebocoran kredensial proxy secara langsung apabila pengguna mengekspor/membagikan konfigurasi atau jika database lokal dibaca proses lain pada akun Windows.
- **Rekomendasi Perbaikan:** Simpan proxy_password menggunakan Windows Credential Manager / DPAPI (CryptProtectData), dan selalu kosongkan/redact proxyPassword serta proxyUsername sensitif saat export_settings_json.

#### [HIGH-03] Cookie sesi browser dan Basic Auth password tersimpan permanen dalam plaintext di SQLite (headers_json)
- **Kategori:** Keamanan | **Severity:** `HIGH`
- **Lokasi:** `crates/engine/src/manager.rs:620-626; crates/engine/src/db/migrations.rs:40`
- **Akar Masalah:** StoredHeadersPayload menyimpan basic_auth_password dan custom_headers (termasuk header Cookie dari browser) dalam kolom downloads.headers_json sebagai JSON plaintext, dan tidak pernah dibersihkan setelah transfer selesai (Completed) atau dibatalkan.
- **Dampak:** Database dropdock.db menjadi repositori permanen token sesi/cookie dan kata sandi HTTP pengguna yang rentan terhadap pencurian kredensial (session hijacking) oleh malware pencuri info (infostealer).
- **Rekomendasi Perbaikan:** Enkripsi kolom headers_json dengan DPAPI Windows saat disimpan, dan wajib hapus/kosongkan Cookie serta basic_auth_password segera setelah status unduhan berubah menjadi Completed atau Canceled.

#### [HIGH-04] Potensi kebocoran custom auth header dan downgrade HTTPS->HTTP pada redirect lintas origin
- **Kategori:** Keamanan | **Severity:** `HIGH`
- **Lokasi:** `crates/engine/src/probe.rs:96, 133-179`
- **Akar Masalah:** Client::builder().redirect(redirect::Policy::limited(10)) mengikuti redirect hingga 10 hop tanpa kebijakan khusus untuk memblokir downgrade skema HTTPS ke HTTP atau menghapus header autentikasi kustom (X-API-Key, X-Auth-Token, Proxy-Authorization) saat host/origin berubah.
- **Dampak:** Jika URL sumber mengarahkan (302/307) ke domain pihak ketiga atau ke endpoint HTTP tidak terenkripsi, header sensitif dapat terkirim dalam teks jelas atau bocor ke server pihak ketiga.
- **Rekomendasi Perbaikan:** Gunakan redirect::Policy::custom untuk menolak downgrade https:// -> http:// saat kredensial/Cookie terpasang, dan strip header sensitif pada redirect lintas origin.

#### [HIGH-05] Crate engine gagal kompilasi di Linux/CI karena konfigurasi fitur crate trash hanya mengaktifkan fitur Windows
- **Kategori:** Build / Kualitas Kode | **Severity:** `HIGH`
- **Lokasi:** `crates/engine/Cargo.toml:26`
- **Akar Masalah:** Baris 26 menulis trash = { version = "5.4", default-features = false, features = ["coinit_apartmentthreaded"] }. Pada Linux, menonaktifkan default-features mematikan backend freedesktop sehingga kompilasi gagal dengan 3 error E0433/E0599 (cannot find module or crate platform).
- **Dampak:** Terbukti langsung saat pengujian cargo test -p engine di sandbox Linux: build gagal total sebelum satu pun test dapat dijalankan, memutus kompatibilitas CI Linux (GitHub Actions ubuntu-latest).
- **Rekomendasi Perbaikan:** Aktifkan default-features atau pisahkan dependensi trash per target: [target.'cfg(windows)'.dependencies] untuk coinit_apartmentthreaded dan fitur freedesktop untuk cfg(unix).

### 3.3 Temuan Sedang (MEDIUM)

#### [MED-01] Mark-of-the-Web (Zone.Identifier ADS) diam-diam gagal ditulis pada path Windows > 240 karakter
- **Kategori:** Keamanan | **Severity:** `MEDIUM`
- **Lokasi:** `crates/engine/src/motw.rs:45`
- **Akar Masalah:** write_zone_identifier membangun ads_path langsung dari final_path.to_string_lossy() tanpa memanggil to_windows_long_path(final_path), dan hanya mencatat warn! saat std::fs::write gagal.
- **Dampak:** File eksekusi (.exe/.msi/.bat) yang disimpan pada direktori bersarang panjang tidak mendapat penandaan SmartScreen (Mark-of-the-Web), menurunkan proteksi keamanan Windows.
- **Rekomendasi Perbaikan:** Terapkan to_windows_long_path(final_path) sebelum menambahkan suffix :Zone.Identifier.

#### [MED-02] Link Grabber memuat seluruh body HTTP ke RAM sebelum memotong ke MAX_HTML_BYTES (4 MB) dan tanpa timeout total
- **Kategori:** Keamanan / Performa | **Severity:** `MEDIUM`
- **Lokasi:** `crates/engine/src/grabber.rs:323-334, 294`
- **Akar Masalah:** Baris 323 memanggil resp.bytes().await secara utuh terlebih dahulu, baru memotong &bytes[..MAX_HTML_BYTES] di baris 330. Selain itu, baris 294 tidak menyertakan header User-Agent dan tidak menetapkan batas waktu total per permintaan.
- **Dampak:** Server yang mengirim respons text/html atau text/plain sangat besar (ratusan MB/GB) dapat memicu lonjakan memori / OOM crash; banyak situs juga menolak request tanpa User-Agent (HTTP 403).
- **Rekomendasi Perbaikan:** Baca body secara streaming (resp.chunk().await) dan hentikan segera setelah mencapai 4 MB; tambahkan User-Agent standar serta .timeout(Duration::from_secs(20)) per halaman.

#### [MED-03] PositionalWriter menunggu ACK oneshot pada setiap chunk write sehingga meniadakan pipelining disk I/O
- **Kategori:** Performa | **Severity:** `MEDIUM`
- **Lokasi:** `crates/engine/src/writer.rs:190-203`
- **Akar Masalah:** Meskipun kanal mpsc berkapasitas 128 dirancang untuk backpressure, PositionalWriter::write_at mengalokasikan oneshot::channel() baru dan melakukan ack_rx.await untuk setiap potongan data. Setiap worker segmen berhenti membaca socket sampai disk selesai menulis.
- **Dampak:** Menurunkan throughput puncak pada koneksi Gigabit/multi-segmen dan menyebabkan test integrasi 2 GB (large_2gb_transfer_pause_reopen_resume_produces_identical_stream_hash) timeout (>590 detik) di mode debug.
- **Rekomendasi Perbaikan:** Gunakan fire-and-forget pada Bounded mpsc::Sender untuk write reguler (ack: None), simpan fatal_error dalam AtomicBool/Arc<Mutex>, dan sinkronisasi hasil akhir melalui flush()/close().

#### [MED-04] Kebocoran memori tak terbatas pada downloadSpeedHistory dan re-render berlebih tiap snapshot
- **Kategori:** Performa | **Severity:** `MEDIUM`
- **Lokasi:** `src/stores/appStore.ts:569-586`
- **Akar Masalah:** applySnapshot menyalin ...prev.downloadSpeedHistory pada setiap snapshot (3x/detik saat aktif) dan tidak pernah menghapus entri untuk unduhan yang sudah dihapus/selesai. Referensi objek baru juga selalu dibuat meski tidak ada unduhan bergerak.
- **Dampak:** Penggunaan RAM frontend meningkat terus pada sesi background 24/7 (tray mode) dan memicu re-render komponen subscriber useDownloadsData() secara tidak perlu.
- **Rekomendasi Perbaikan:** Prune entri downloadSpeedHistory yang ID-nya sudah tidak ada di snapshot.downloads, dan kembalikan referensi prev.downloadSpeedHistory apa adanya jika tidak ada item yang diperbarui.

#### [MED-05] Bundle produksi memuat seluruh halaman secara eager dan menyertakan ~1.800 baris mock browser preview
- **Kategori:** Performa | **Severity:** `MEDIUM`
- **Lokasi:** `src/app/App.tsx:12-18; src/lib/ipc.ts:1-2349`
- **Akar Masalah:** Semua halaman utama (SettingsPage, GrabberPage, DetailFilesPage, DownloadDetailPage, DownloadsPage, MiniWindowPage) diimpor secara statis tanpa React.lazy. Selain itu, src/lib/ipc.ts (2.349 baris) menggabungkan IPC Tauri dengan mesin simulasi localStorage via pemeriksaan runtime isTauriRuntime() sehingga tidak ter-tree-shake pada build produksi.
- **Dampak:** Memperlambat waktu cold-start WebView2 — terutama terasa pada Mini Window popup yang seharusnya muncul seketika (<100ms) saat browser mendeteksi unduhan.
- **Rekomendasi Perbaikan:** Gunakan React.lazy untuk route selain /active dan /mini, serta pisahkan modul browser-preview mock di balik dynamic import berkondisi import.meta.env.DEV.

#### [MED-06] Polling deteksi 7 browser ke Windows Registry dan filesystem berjalan terus setiap 2 detik
- **Kategori:** Performa | **Severity:** `MEDIUM`
- **Lokasi:** `src/features/settings/ExtensionsSettingsTab.tsx:102-113`
- **Akar Masalah:** needsLivePoll bernilai true selama ada satu saja browser terpasang yang belum terhubung ekstensi (sangat umum karena Edge selalu terpasang di Windows). setInterval memanggil ipcDetectInstalledBrowsers() setiap 2.000 ms tanpa batas waktu atau cek visibilitas.
- **Dampak:** Menghasilkan ribuan pembacaan Registry HKCU/HKLM dan pemindaian direktori profil browser berulang kali selama tab Extensions dibuka.
- **Rekomendasi Perbaikan:** Hentikan polling saat tab tidak terlihat (document.hidden), gunakan backoff (2s -> 5s -> 15s), atau aktifkan polling hanya selama 60 detik setelah pengguna menekan tombol Install.

#### [MED-07] Potensi kebocoran Tauri event listener saat unmount cepat & polling detail tanpa in-flight guard
- **Kategori:** Performa / Bug | **Severity:** `MEDIUM`
- **Lokasi:** `src/app/App.tsx:70-107; src/features/downloads/DownloadDetailPage.tsx:200-206`
- **Akar Masalah:** Di App.tsx:70-99, flag disposed hanya diperiksa sebelum listen() pertama, bukan setelah setiap await listen(). Di DownloadDetailPage.tsx:200-206, setInterval(..., 450) memanggil loadDetail() terus-menerus tanpa in-flight guard dan tetap berjalan meski jendela diminimalkan ke tray.
- **Dampak:** Listener ganda pada React StrictMode/remount dan antrean panggilan IPC/SQLite tumpang tindih saat sistem sedang sibuk.
- **Rekomendasi Perbaikan:** Cek if (disposed) { unlisten(); return; } setelah setiap await listen(), dan tambahkan ref inFlight + cek !document.hidden pada polling DownloadDetailPage.

#### [MED-08] Verifikasi CRC ZIP (verify_zip_archive) tidak memiliki batas ukuran dekompresi atau pembatalan
- **Kategori:** Keamanan / Performa | **Severity:** `MEDIUM`
- **Lokasi:** `crates/engine/src/integrity.rs:197`
- **Akar Masalah:** Baris 197 menjalankan std::io::copy(&mut entry, &mut std::io::sink()) pada blocking thread untuk seluruh entri ZIP tanpa batas total byte atau cancellation token.
- **Dampak:** Arsip Zip Bomb dapat mengunci thread pool blocking pada 100% CPU selama beberapa menit saat pengguna mengklik Verify Archive.
- **Rekomendasi Perbaikan:** Batasi total byte yang didekompresi per verifikasi (atau rasio kompresi maksimum) dan dukung pembatalan via AtomicBool.

#### [MED-09] Pembacaan clipboard Win32 tanpa GlobalSize bound dan kueri SQLite sinkron di dalam wnd_proc
- **Kategori:** Performa / Keamanan | **Severity:** `MEDIUM`
- **Lokasi:** `src-tauri/src/clipboard_monitor.rs:66-72, 95-102`
- **Akar Masalah:** read_clipboard_unicode_text membaca hingga 16.384 u16 dari pointer GlobalLock tanpa mengecek GlobalSize(hglobal), dan wnd_proc memanggil state.db.get_settings() secara sinkron di thread pesan Win32 setiap kali URL file disalin.
- **Dampak:** Risiko pembacaan memori di luar batas jika aplikasi pihak ketiga menaruh buffer CF_UNICODETEXT tanpa null-terminator, serta potensi stall pada message loop clipboard saat SQLite sibuk.
- **Rekomendasi Perbaikan:** Batasi panjang baca dengan GlobalSize(hglobal) / 2, bungkus GlobalUnlock dengan RAII Drop guard, dan cache clipboard_monitoring sebagai AtomicBool di AppState.

#### [MED-10] Pemotongan teks (ellipsis), pemecahan kata path yang janggal, dan garis grafik menyentuh batas atas
- **Kategori:** UI / Visual | **Severity:** `MEDIUM`
- **Lokasi:** `src/features/downloads/DownloadQueueTable.tsx; src/features/downloads/DetailFilesPage.tsx; src/ui/SpeedChart.tsx:30-99`
- **Akar Masalah:** Terverifikasi langsung dari screenshot resmi: (1) pada active-transfers-light.png, sel Progress & Segments terpotong '66% · 168 MB / 256 MB ·...' pada lebar 1232px; (2) pada detail-files-dark.png, Save Path terpecah di tengah kata ('Administra/tor\Downloads\Compr/essed') dalam grid 4 kolom; (3) di SpeedChart.tsx:77-99, maxVal = max(...values) membuat garis kecepatan puncak menempel tepat di tepi atas kontainer grafik.
- **Dampak:** Mengurangi keterbacaan informasi utama (jumlah segmen aktif, lokasi folder simpan, dan skala kecepatan) pada ukuran jendela standar.
- **Rekomendasi Perbaikan:** Tambahkan headroom 12-15% pada maxVal SpeedChart (maxVal * 1.15), buat sel Save Path col-span-2 dengan truncate + tombol copy, dan sesuaikan bobot lebar kolom tabel agar jumlah segmen tidak terpotong di 1232px.

### 3.4 Temuan Rendah (LOW)

#### [LOW-01] Parser header x-goog-hash tidak pernah cocok dengan format asli Google Cloud Storage
- **Kategori:** Bug / Fungsional | **Severity:** `LOW`
- **Lokasi:** `crates/engine/src/integrity.rs:78-85`
- **Akar Masalah:** Baris 78 memeriksa header x-goog-hash seolah berisi 64 karakter hex SHA-256, padahal format resmi GCS adalah 'crc32c=<base64>, md5=<base64>'.
- **Dampak:** Auto-verifikasi integritas dari header x-goog-hash tidak pernah berfungsi (dead code).
- **Rekomendasi Perbaikan:** Hapus x-goog-hash dari loop SHA-256 hex atau implementasikan parser khusus untuk komponen crc32c/md5 Base64.

#### [LOW-02] Fallback path hardcoded 'C:\Users\DropDock\Downloads' saat mengubah kategori di Mini Window
- **Kategori:** UX / Bug | **Severity:** `LOW`
- **Lokasi:** `src/features/mini/MiniWindowPage.tsx:425`
- **Akar Masalah:** handleCategoryChange menggunakan fallback string 'C:\Users\DropDock\Downloads' jika activeLibrary?.rootDir belum terisi.
- **Dampak:** Jika pengguna mengubah dropdown kategori sebelum snapshot awal selesai dimuat, tujuan simpan berubah ke folder yang tidak ada.
- **Rekomendasi Perbaikan:** Gunakan direktori awal dari pending detected payload (detected.defaultSaveDir) atau ipcGetDefaultDownloadsDir() sebagai fallback.

#### [LOW-03] Kesalahan pluralisasi '1 pages' di Link Grabber & tombol Schedule Mini Window hanya berupa ikon
- **Kategori:** UI / UX / i18n | **Severity:** `LOW`
- **Lokasi:** `src/features/grabber/GrabberPage.tsx:259-262; src/locales/en-US.json`
- **Akar Masalah:** Badge ringkasan Link Grabber menampilkan '3 links · 1 pages' (tanpa pluralisasi tunggal/jamak i18next). Pada Mini Window (mini-window-detected.png), tombol jadwal hanya berupa ikon jam tanpa teks — meski sudah memiliki Tooltip dan aria-label, pengguna baru mungkin tidak langsung mengenalinya tanpa hover.
- **Dampak:** Detail UX terasa kurang terpoles; discoverability fitur 'Download Later / Schedule' lebih rendah bagi pengguna baru.
- **Rekomendasi Perbaikan:** Gunakan pluralisasi i18next (_one / _other) untuk link/page di en-US.json, dan pertimbangkan label singkat atau hint visual pada tombol Schedule.

#### [LOW-04] Versi hardcoded usang ('DropDock/1.0' dan 'Host v1.1') sementara rilis proyek sudah v1.3.0
- **Kategori:** Kualitas Kode / Build | **Severity:** `LOW`
- **Lokasi:** `crates/engine/src/probe.rs:20; extension/src/popup.ts:160`
- **Akar Masalah:** probe.rs:20 menetapkan DEFAULT_USER_AGENT = "DropDock/1.0" dan popup.ts:160 menetapkan fallback "Host v1.1".
- **Dampak:** Ketidakkonsistenan identifikasi versi pada log server tujuan dan UI popup ekstensi.
- **Rekomendasi Perbaikan:** Gunakan concat!("DropDock/", env!("CARGO_PKG_VERSION")) di probe.rs dan ambil versi dari chrome.runtime.getManifest().version di popup.ts.

#### [LOW-05] Entry content.ts hilang di knip.json, skrip verify_*.py hardcode pnpm.cmd, dan 2 warning Clippy non-Windows
- **Kategori:** Kualitas Kode / Build | **Severity:** `LOW`
- **Lokasi:** `knip.json:3-8; tests/verify_*.py; crates/engine/src/motw.rs:3; crates/engine/src/writer.rs:35`
- **Akar Masalah:** (1) knip.json tidak mencantumkan extension/src/content.ts dalam daftar entry; (2) semua 11 skrip tests/verify_*.py menjalankan ['pnpm.cmd', ...] secara hardcoded (tidak portabel di luar Windows); (3) cargo clippy -D warnings di Linux melaporkan unused_imports di motw.rs:3 dan clippy::needless_bool di writer.rs:35.
- **Dampak:** Potensi false-positive saat menjalankan pnpm knip, kegagalan CI lint/test lintas platform, dan friction saat pengujian otomatis.
- **Rekomendasi Perbaikan:** Tambahkan 'extension/src/content.ts' ke knip.json, gunakan shutil.which('pnpm') di verify_*.py, serta tambahkan #[cfg(windows)] pada import tracing::warn di motw.rs dan rapikan return bool di writer.rs.

#### [LOW-06] Screenshot link-grabber-dark.png menampilkan tema Light Mode, bukan Dark Mode
- **Kategori:** Dokumentasi / Aset | **Severity:** `LOW`
- **Lokasi:** `docs/screenshots/link-grabber-dark.png`
- **Akar Masalah:** Terverifikasi secara visual: file docs/screenshots/link-grabber-dark.png direkam dalam tampilan tema terang.
- **Dampak:** Ketidaksesuaian nama aset dokumentasi pada repositori GitHub.
- **Rekomendasi Perbaikan:** Rekam ulang screenshot Link Grabber dalam Dark Mode atau ganti nama file menjadi link-grabber-light.png.

## 4. Peta Jalan Perbaikan Prioritas

1. **Prioritas P0 (Wajib sebelum rilis berikutnya):**
   - Perbaiki `CRIT-01` (simpan `pending_detected_headers` di `AppState` backend agar Cookie/Referer/User-Agent tidak hilang saat mode `AskEachTime`).
   - Perbaiki `HIGH-01` (proteksi Zip Bomb + deduplikasi folder ekstraksi di `post_actions.rs`).
   - Perbaiki `HIGH-02` & `HIGH-03` (enkripsi DPAPI/Credential Manager untuk `proxy_password` & `headers_json`, redact saat export JSON, dan bersihkan Cookie/Basic Auth setelah download selesai).
2. **Prioritas P1 (Keamanan & Performa Inti):**
   - Perbaiki `HIGH-04` (kebijakan redirect custom cegah HTTPS->HTTP downgrade & leak custom header) dan `MED-01` (long-path MOTW ADS).
   - Perbaiki `MED-03` (hapus per-chunk `oneshot` await di `PositionalWriter`), `MED-02` (streaming limit 4 MB di `grabber.rs`), dan `MED-04` (prune `downloadSpeedHistory` di `appStore.ts`).
   - Perbaiki `MED-05` (React.lazy + split preview mock di `ipc.ts`) dan `MED-06` (hentikan polling Registry 2 detik di `ExtensionsSettingsTab.tsx`).
3. **Prioritas P2 (Polesan UI/UX & Stabilitas):**
   - Perbaiki `MED-07`, `MED-08`, `MED-09`, `MED-10` (layout truncation tabel, Save Path col-span, headroom 15% SpeedChart, listener cleanup, dan GlobalSize bound di clipboard monitor).
   - Selesaikan temuan `LOW-01` s/d `LOW-06` (pluralisasi Link Grabber, fallback path Mini Window, versi User-Agent dinamis, `knip.json`, `verify_*.py` portabel, dan screenshot dark mode).

## 5. Cara Menggunakan `test.bat` di Windows x64

1. Salin file `test.bat` dari dalam arsip ZIP ini ke folder root repositori `DropDock` Anda (sejajar dengan `package.json` dan `Cargo.toml`).
2. **Double-klik `test.bat`** — skrip akan menjalankan 9 gate pengujian penuh secara berurutan (Toolchain, TypeScript, Biome + UI Guard, Knip, Vitest, Extension & Frontend Build, Cargo Clippy, Cargo Test Workspace, dan seluruh 11 skrip Python Playwright `tests/verify_*.py`).
3. Seluruh output otomatis tersimpan di `test-results\full_test_YYYYMMDD_HHMMSS.log`.
4. Jika seluruh gate lulus, `test.bat` menawarkan opsi langsung (tekan `Y`) untuk menjalankan `scripts\build-installer.bat` guna membangun installer Windows 64-bit `.exe` (NSIS) secara otomatis.
