# Perbandingan Lengkap: Prism Download Manager vs FluxDown vs DropDock

> **Tanggal analisis:** 2 Januari 2027  
> **Sumber data (terverifikasi langsung dari repositori & kode sumber):**
> - **Prism Download Manager** (`FortoGraphy/prism-download-manager`) — rilis `v1.4.6` (31 Des 2026), `README.md`, `ARCHITECTURE.md`, `docs/benchmarks.md`, `docs/guide/agents-and-command-line.md`, struktur crate `crates/*`, dan catatan rilis `v1.4.6`.
> - **FluxDown** (`zerx-lab/FluxDown`) — rilis `v0.6.14` (11 Des 2026), `README.md`, struktur `native/*`, `assets/i18n/*`, dan catatan rilis `v0.6.14`.
> - **DropDock** (`zypherianastrid/DropDock`) — versi lokal `v1.5.6`, audit langsung pada `crates/engine/src/*`, `crates/cli/src/*`, `src-tauri/src/*`, `src-tauri/tauri.conf.json`, `src/features/*`, `src/locales/*`, dan `extension/*`.

---

## 1. Ringkasan Eksekutif

Ketiga aplikasi sama-sama menggunakan **Rust** sebagai inti *download engine* dan menargetkan posisi sebagai alternatif *open-source* gratis pengganti Internet Download Manager (IDM). Namun ketiganya mengambil arah produk yang cukup berbeda:

| Aspek | **Prism (`v1.4.6`)** | **FluxDown (`v0.6.14`)** | **DropDock (`v1.5.6`)** |
| :--- | :--- | :--- | :--- |
| **Repositori** | [FortoGraphy/prism-download-manager](https://github.com/FortoGraphy/prism-download-manager) | [zerx-lab/FluxDown](https://github.com/zerx-lab/FluxDown) | [zypherianastrid/DropDock](https://github.com/zypherianastrid/DropDock) |
| **Lisensi** | MIT | AGPL-3.0 | MIT |
| **Popularitas (GitHub)** | ~8.869 stars · 466 forks | ~7.373 stars · 393 forks | Proyek independen skala awal |
| **Fokus Utama** | Alternatif IDM lintas platform, UX *liquid-glass*, video/YouTube + *SponsorBlock*, Hugging Face, LAN *LocalSend*, mobile beta | Platform unduhan multi-protokol & *self-hosted* (Desktop GPUI + Mobile native + NAS/Docker/OpenWrt + API lengkap + plugin JS) | Alternatif IDM *local-first* khusus **Windows x64** dengan UI minimalis modern, kustomisasi aksen tinggi, keamanan Defender/MOTW, & *signed updater* |
| **UI Desktop** | Tauri 2.12 + React 19 + CSS tokens + `@tanstack/react-virtual` | **Rust + GPUI** (native) + React Web UI terpisah | Tauri 2 + React 19 + Tailwind CSS v4 + React Aria Components |
| **Target Platform** | Windows (x64 NSIS/MSI/portable), macOS (Intel & Apple Silicon), Linux (x64 & ARM64: deb/rpm/AppImage), **Android & iOS (beta)** | Windows (x64/ARM64 + portable), macOS (Intel/Apple Silicon), Linux (AppImage/deb/Arch/tar), **Android native (Kotlin)**, **iOS native (SwiftUI)**, **NAS/Server (Docker, Synology, QNAP, fnOS, OpenWrt, Unraid, CasaOS/ZimaOS)** | **Windows 10/11 x64** (NSIS installer saja) |
| **Telemetri & Privasi** | **Nol telemetri**, tanpa akun, tanpa iklan | **Ada telemetri default & jaringan *crowd CDN*** (bisa dimatikan): `analytics_enabled` & `cdn_crowd_enabled` (berbagi domain, IP node CDN, dan kecepatan) | **Nol telemetri**, tanpa akun, tanpa iklan |
| **Tanda Tangan Installer** | Tidak *code-signed* (mengandalkan `SHA256SUMS.txt` dari GitHub Actions) | Release desktop & Android bersertifikat sendiri (iOS sideload *unsigned* / TestFlight tanpa P2P) | Updater bertanda tangan **Ed25519** (`latest.json` + `.sig`); binary NSIS tanpa EV code-signing Windows |
| **Ekstensi di Store Resmi** | Tersedia di **Chrome Web Store** (Chromium + Firefox) | Tersedia di **Chrome Web Store**, **Edge Add-ons**, **Firefox Add-ons**, + userscript Tampermonkey | Belum terbit di Chrome Web Store / Edge Add-ons / Firefox AMO (masih *Load unpacked* / paket ZIP & XPI lokal) |
| **Bahasa Antarmuka** | **20 bahasa** (termasuk EN, ID, JA, ZH, AR, FA, UK, DE, FR, ES, dll.) | **18 bahasa** (termasuk EN, ID, JA, KO, ZH, RU, UK, DE, FR, ES, TH, VI, dll.) | **2 bahasa** (`en-US`, `id-ID`) |

---

## 2. Perbandingan Arsitektur & Engine Teknis

| Komponen Engine | **Prism (`prism-engine` + `prism-core`)** | **FluxDown (`fluxdown_engine` + `agent` + `daemon`)** | **DropDock (`crates/engine`)** |
| :--- | :--- | :--- | :--- |
| **Arsitektur Proses** | 1 proses aplikasi (`prism-core` + Tauri) + helper `prism-native-host` (stdio + CLI + MCP) | Multi-proses terpisah: `fluxdown-desktop` → `fluxdown-agent` (gateway WS `/rpc`) → `fluxdownd` (core) + `fluxdown_nmh` + `fluxdown_mobile` (UniFFI) | 1 proses aplikasi (`engine` + Tauri) + `dropdock-cli` terpisah (belum dibundel sebagai `externalBin`/`resources` di `tauri.conf.json`) |
| **TLS Stack** | `rustls` | `native-tls` / konfigurasi `tls.rs` kustom | `native-tls` (reqwest 0.13) |
| **Segmentasi Dinamis** | **Ya** (*work-stealing*, split titik tengah, `min_split` 512 KiB, 4 KiB *aligned*, `AtomicU64`) | **Ya** (*adaptive segmentation* & *slow-segment rescue* via `segment_coordinator`) | **Ya** (`steal_segment_range` di `segment.rs`, `MIN_SEGMENT_SIZE` 1 MiB, 4 KiB *aligned*) |
| **Koneksi per Worker** | `reqwest::Client` terpisah per worker (HTTP/1.1 default, HTTP/2 opsional per download, **HTTP/3 eksperimental**) | `client_cache.rs`, `conn_policy.rs`, `route_health.rs`, **`multi_nic.rs`**, `egress_router.rs` | `reqwest::Client` dengan dukungan HTTP/2 & SOCKS (tanpa HTTP/3, tanpa pemilihan NIC) |
| **Belajar Batas Koneksi per Host** | **Ya** (`HostLimits` otomatis menurunkan koneksi saat `429`/`503`/reset dan memulihkannya setelah *dropout*) | **Ya** (`conn_policy.rs` & `route_health.rs`) | **Tidak ada** (`HostLimits` belum ada) |
| **Disk I/O & Resume** | Sparse NTFS / `fallocate` Linux, `seek_write` / `write_all_at`, buffer 1 MiB/worker, *fsync* sebelum checkpoint, `If-Range` | `bt_sparse.rs`, `exclusive_rename.rs`, `write_leases.rs`, `mem_budget.rs`, `http_resume.rs` | Sparse NTFS (`FSCTL_SET_SPARSE`), `seek_write`, `sync_data`/`sync_all`, `.dropdock.part`, `If-Range` |
| **Deteksi Respons Palsu / Korup** | Validator ukuran/ETag/Last-Modified + perlindungan *error body* di awal segmen (`v1.4.6` #570) | `http_exchange.rs`, `net_failure.rs`, `mark_of_the_web.rs` | Deteksi *disguised webpage* (`looks_like_html_body`, `probe_has_webpage_warning`) + retry `Kind::Decode` (`v1.5.5`) + MOTW (`Zone.Identifier`) |
| **Autentikasi HTTP** | Basic, **Digest (`digest_auth`)**, **NTLM (`ntlmclient`)** | `auth.rs`, `site_auth.rs`, `credential_scope.rs` | Basic & header kustom/cookie browser (belum ada **Digest** / **NTLM**) |
| **Proxy & Routing Jaringan** | None / System / HTTP(S) / SOCKS5(h), global & per-download | Global, per-protokol (`protocol_proxy.rs`), **`auto_proxy.rs`**, **skrip PAC JS (`pac.rs`, `pac_js.rs`)**, **GeoIP (`geoip.rs`)**, **Multi-NIC (`multi_nic.rs`)** | None / System / HTTP(S) / SOCKS5, global, per-download, & aturan per-situs (`SiteNetworkRule`) |
| **Database** | SQLite (WAL, `synchronous=NORMAL`) | SQLite (WAL) **atau PostgreSQL** (mode server) | SQLite (WAL + `rusqlite_migration`) |
| **Performa Daftar Besar (UI)** | Virtualized list (`@tanstack/react-virtual`) — ribuan item ringan | Native GPUI + React Web | **Pagination adaptif** (tidak memakai virtual scrolling) |
| **Pengujian / QA & Benchmark** | **`prism-testserver`**, **`fuzz/`**, benchmark publik vs `curl`/`aria2c`, CI tests badge | Suite test Rust + Bun + `fixtures/` + Clippy ketat | Test unit/integrasi Rust (`engine`) + Vitest + verifikasi Playwright (belum ada *fuzzing*, *testserver* benchmark publik) |
| **Fallback Rendering Grafis** | **Ya** (`--software-rendering` & pemulihan otomatis saat WebView crash, `v1.4.6`) | Native GPUI (tanpa WebView) | **Tidak ada** (`--software-rendering` / auto-recovery WebView belum tersedia) |

---

## 3. Matriks Perbandingan Fitur Lengkap

Keterangan: **Ya** (lengkap/terintegrasi) · **Parsial** (ada di engine atau cakupan lebih sempit) · **Tidak** (belum ada).

### A. Protokol & Akselerasi Transfer

| Fitur | **Prism** | **FluxDown** | **DropDock** |
| :--- | :---: | :---: | :---: |
| HTTP / HTTPS multi-segmen (s.d. 32 koneksi) | Ya | Ya | Ya |
| Dynamic *work-stealing* & *slow-segment rescue* | Ya | Ya | Ya (`steal_segment_range`) |
| HTTP/3 (QUIC) | Parsial (eksperimental) | Tidak tercatat | Tidak |
| FTP / FTPS multi-koneksi (`REST` + `RETR`) | Ya (`suppaftp`) | Ya | Ya (`crates/engine/src/ftp.rs`) |
| **HLS (`.m3u8`) native engine + AES-128** | Ya (`m3u8-rs`, paralel, fMP4) | Ya (paralel, AES-decrypt) | Tidak (mengandalkan `yt-dlp`) |
| **DASH (`.mpd`) native engine** | Ya (`dash-mpd`, paralel) | Ya (`dash_downloader.rs`) | Tidak (mengandalkan `yt-dlp`) |
| **FLV / Live Stream Recording** | Tidak tercatat | Ya (`flv_downloader.rs`, `recording.rs`) | Tidak |
| **eD2K / eMule (`ed2k://`, Kad DHT, MD4)** | Tidak | Ya (`ed2k/`) | Tidak |
| **Thunder Links (`thunder://`)** | Tidak | Ya (`thunder.rs`) | Tidak |
| **Multi-NIC / Pemilihan Interface Jaringan** | Tidak | Ya (`multi_nic.rs`) | Tidak |
| **PAC Proxy Script (JavaScript)** | Tidak | Ya (`pac.rs`, `pac_js.rs`) | Tidak |
| **Crowd CDN Node Acceleration** | Tidak | Ya (`cdn/`, opt-out) | Tidak |
| Mirrors & *Refresh Download URL* | Ya | Ya | Ya |
| Autentikasi Digest & NTLM | Ya | Tidak tercatat eksplisit (ada `site_auth.rs`) | Tidak |
| Adaptif batas koneksi per-host (`HostLimits`) | Ya | Ya (`conn_policy.rs`) | Tidak |
| Pembatas kecepatan hierarkis (global / antrian / task) | Ya | Ya | Ya (plus *call throttling* saat mic aktif) |

### B. Integrasi Browser & Grabber

| Fitur | **Prism** | **FluxDown** | **DropDock** |
| :--- | :---: | :---: | :---: |
| Ekstensi MV3 Chromium + Firefox | Ya | Ya (+ Tampermonkey userscript) | Ya |
| Terbit di Chrome Web Store / Edge / Firefox AMO | Chrome Web Store | Chrome + Edge + Firefox | Belum terbit |
| Link Grabber / Site Crawler | Ya (`grabber.rs` + `robots.txt` + *depth* + login) | Ya (ekstensi 3-lapis + sniffing) | Ya (`grabber.rs` + halaman `GrabberPage`) |
| *Drag & drop* link / potongan halaman langsung ke app | Ya (`v1.4.6` #576) + *drop zone* | Ya (`drop_input.rs`) | Parsial (hanya area drop terbatas, tidak ada *floating drop zone*) |
| *Alt+Click* bypass & *one-click repair* | Ya | Ya | Ya (repair di Settings → Extensions) |
| Batch wildcard URL (`file[001-100].zip`, `[a-z]`) | Ya (`batch`) | Ya (batch + TXT export) | Ya |
| Ekspor daftar tugas/URL `.txt` | Ya (`v1.4.6` #510) | Ya (TSV `.txt` + proteksi formula spreadsheet) | Ya (ekspor riwayat di `history_export.rs`) |

### C. Video, Audio, Media & AI Models

| Fitur | **Prism** | **FluxDown** | **DropDock** |
| :--- | :---: | :---: | :---: |
| Integrasi terkelola `yt-dlp` + `FFmpeg` (auto-update & checksum) | Ya | Ya | Ya (`helpers.rs` + `media.rs`) |
| Unduh video YouTube & 1.800+ situs (hingga 8K/HDR / MP3) | Ya | Ya | Ya |
| **SponsorBlock & Chapter otomatis** | Ya (`sponsorblock.rs`, `prism-tube`) | Tidak | Tidak |
| **Browser/Feed YouTube built-in (`prism-tube`)** | Ya (`crates/prism-tube`) | Tidak | Tidak |
| **Alat Media Pasca-Unduh (Convert, Make Smaller / target size, ZIP)** | Ya (`prism-core::media`, `zipdir.rs`) | Tidak tercatat | Parsial (konversi audio & auto-extract ZIP, belum ada *Make Smaller* target ukuran video) |
| **Hugging Face Model Downloader (cari model, pilih GGUF, token, mirror `hf-mirror`, integrasi LM Studio)** | Ya (`huggingface.rs`) | Tidak | Tidak |
| **Image Gallery Downloader (`gallery-dl`)** | Tidak tercatat | Tidak tercatat | Ya (`image_gallery.rs`) |
| **Pengelompokan otomatis seri/episode (*Series title grouping*)** | Tidak | Ya (Desktop & Web, mis. `S01E100`, subtitle) | Tidak |
| **Plugin JavaScript kustom (+ NSH plugin view)** | Tidak | Ya (`plugin/` + runtime NSH) | Tidak |

### D. BitTorrent, P2P & Cloud/LAN

| Fitur | **Prism** | **FluxDown** | **DropDock** |
| :--- | :---: | :---: | :---: |
| BitTorrent & Magnet (`librqbit` / engine native) | Ya | Ya (DHT/UPnP) | Ya (`librqbit`) |
| **BitTorrent Web Seeds (BEP 19)** | Tidak | Ya (Desktop & Web) | Tidak |
| **Tracker Subscription & *Sequential Streaming*** | Parsial | Ya (`tracker_subscription.rs`) | Ya (tracker, blocklist, sequential streaming) |
| **RSS Subscriptions & Auto-Download** | Tidak tercatat | Ya (lengkap + `rss_*` via MCP + *Download all eligible*) | Ya (`rss.rs` + UI `preview_rss_feed` / `sync_rss_feeds`) |
| **Debrid Resolver (magnet → direct HTTPS)** | Tidak | Tidak tercatat | Ya (`debrid.rs`, terhubung ke UI) |
| **Transfer LAN langsung antar perangkat** | Ya (**Prism Send** beta, kompatibel **LocalSend**) | Ya (LAN pairing + direct) | Ya (`devices.rs`: discovery, pairing, URL & file handover — **belum kompatibel LocalSend**) |
| **Cloud Sync lintas perangkat** | Tidak | Ya (opsional **FluxCloud**) | Tidak |

### E. Otomasi, API, CLI, AI Agents & Server

| Fitur | **Prism** | **FluxDown** | **DropDock** |
| :--- | :---: | :---: | :---: |
| **MCP Server (Model Context Protocol)** | Ya (via `prism-native-host mcp`, 11+ tools, tombol copy config Claude Code) | Ya (Streamable HTTP `POST /mcp`, **15 tools**, Bearer token) | Parsial (**7 tools** stdio di `crates/engine/src/mcp.rs`, lewat `dropdock-cli mcp`, **belum dibundel di installer & belum ada toggle UI Settings**) |
| **CLI Terpaket & Siap Pakai** | Ya (`prism-native-host` ikut terpasang; `--json`, `--wait`, exit code terstruktur) | Ya (`fluxdown` terpaket di semua OS + mode `--local` *standalone*) | Parsial (`crates/cli` ada, **belum dibundel di `tauri.conf.json` / installer NSIS**) |
| **REST Management API & OpenAPI** | Hanya loopback internal IPC ekstensi (`127.0.0.1` + Bearer) | Ya (`/api/v1/*` + `/api/v1/openapi.json`) | Parsial (`remote_server.rs` ada, belum ada skema OpenAPI publik) |
| **aria2-compatible JSON-RPC (`/jsonrpc`)** | Tidak | Ya (HTTP & WebSocket) | Parsial (`rpc.rs` ada, tidak ada dokumentasi/validasi kompatibilitas penuh aria2) |
| **Webhooks event tugas** | Tidak | Ya (`webhook.rs`) | Tidak |
| **Mode Headless Server / NAS / Docker + Web UI** | Tidak | Ya (Docker, Synology, QNAP, fnOS, OpenWrt, Unraid, CasaOS/ZimaOS, PostgreSQL) | Parsial (`dropdock-cli serve`, tanpa image Docker, paket NAS, atau Web UI tersemat) |
| Antrian terjadwal & aksi daya (Sleep/Shutdown/Hibernate) | Ya (banyak antrian bernama + *command hook*) | Ya | Ya (ditambah guard mikrofon aktif / WASAPI) |
| Pemindaian Antivirus & Verifikasi Checksum | Ya (`MpCmdRun`, `clamscan`, custom command; MD5/SHA-1/SHA-256) | Ya (`download_verify` via MCP / hash) | Ya (Windows Defender, MD5/SHA-1/SHA-256/CRC32, verifikasi ZIP, MOTW) |

### F. Platform, UX & Distribusi

| Fitur | **Prism** | **FluxDown** | **DropDock** |
| :--- | :---: | :---: | :---: |
| Windows / macOS / Linux | Ya (x64 & Linux ARM64, + MSI & portable ZIP) | Ya (x64 & ARM64, + portable & Arch pkg) | **Hanya Windows x64 NSIS** |
| Android & iOS | Ya (beta: APK, F-Droid, IPA, AltStore/SideStore) | Ya (native Kotlin Android & SwiftUI iOS) | Tidak |
| Virtualized list (ratusan–ribuan baris) | Ya (`@tanstack/react-virtual`) | Ya (GPUI native) | Tidak (pagination adaptif) |
| Light / Dark / System theme | Ya | Ya (+ tema kustom) | Ya |
| **Kustomisasi Accent Color** | 6 warna aksen | Tema kustom | **40 palet WCAG AA + 40 ikon objek unik** |
| **Software rendering fallback (`--software-rendering`)** | Ya | Tidak relevan (bukan WebView) | Tidak |
| **Bahasa (i18n)** | 20 bahasa | 18 bahasa | 2 bahasa (`en-US`, `id-ID`) |
| **Live Demo Web & Dokumentasi Lengkap** | Ya (`prismdl.site/demo/`, panduan lengkap, Discord) | Ya (`fluxdown.com`, OpenAPI, changelog) | README dwi-bahasa (EN/ID) |
| **In-app Auto-Updater** | Ya (GitHub releases) | Ya | Ya (Ed25519 signed `latest.json` + `.sig`) |

---

## 4. Perbandingan Langsung: Prism vs FluxDown

| Kriteria | **Prism Unggul Di** | **FluxDown Unggul Di** |
| :--- | :--- | :--- |
| **Pengalaman Pengguna Desktop** | UI *liquid-glass* yang tenang, *one-click repair*, *drop zone*, *drag links from page*, dan onboarding ramah pengguna umum | UI **native GPUI** (tanpa overhead WebView) dengan *Series title grouping* yang sangat berguna bagi pengunduh anime/serial |
| **Media & Ekosistem AI** | **`prism-tube`**, **SponsorBlock**, alat **Convert / Make Smaller**, serta **Hugging Face model downloader** (GGUF/LM Studio) | **Plugin JavaScript** (runtime NSH) + **FLV/Live recording** |
| **Protokol & Jaringan** | Autentikasi **Digest & NTLM**, eksperimental **HTTP/3**, benchmark terbuka yang sangat rapi (`docs/benchmarks.md`) | **eD2K/eMule (Kad DHT)**, **`thunder://`**, **BitTorrent Web Seeds (BEP 19)**, **PAC proxy JS**, **Multi-NIC**, **GeoIP**, dan *crowd CDN* |
| **Otomasi, Server & Mobile** | **Prism Send** (kompatibel **LocalSend**), CLI & MCP ringkas terpasang otomatis | **Headless server / NAS** (Docker, Synology, QNAP, fnOS, OpenWrt, Unraid), **PostgreSQL**, **Web UI**, **REST/OpenAPI**, **aria2 JSON-RPC**, **Webhooks**, **MCP 15 tools**, serta aplikasi mobile native (Kotlin + SwiftUI) yang lebih matang |
| **Lisensi & Privasi** | **MIT** (permisif) & **0 telemetri** | **AGPL-3.0** (*copyleft* jaringan) & memiliki telemetri + *crowd CDN* default (bisa dimatikan) |

**Kesimpulan singkat Prism vs FluxDown:**
- **Prism** adalah tolok ukur terbaik untuk **pengalaman desktop IDM modern, unduhan video/YouTube + AI models, privasi nol telemetri, dan kemudahan penggunaan**.
- **FluxDown** adalah tolok ukur terbaik untuk **kedalaman protokol (eD2K/Thunder/FLV/BEP 19), otomasi server/NAS, ekosistem API (REST/OpenAPI/aria2/MCP/Webhook), dan plugin**.

---

## 5. Fitur yang Tidak Dimiliki DropDock (vs Prism & FluxDown)

### 5.1 Fitur yang Benar-Benar Belum Ada di DropDock
1. **Dukungan lintas platform (macOS, Linux x64/ARM64, Windows ARM64, Portable ZIP/MSI)** — ada di Prism & FluxDown.
2. **Aplikasi mobile (Android & iOS)** — ada di Prism (beta) & FluxDown (native Kotlin + SwiftUI).
3. **Mode NAS / Headless Server + Web UI + Docker + PostgreSQL** — ada di FluxDown.
4. **Engine HLS (`.m3u8`) & DASH (`.mpd`) *native*** (dekripsi AES-128 & segmen paralel langsung di Rust tanpa wajib bergantung pada `yt-dlp`) — ada di Prism & FluxDown.
5. **Protokol eD2K/eMule (Kad DHT, MD4) & tautan `thunder://`** — ada di FluxDown.
6. **BitTorrent Web Seeds (BEP 19)** — ada di FluxDown.
7. **FLV Downloader & perekaman *live stream*** — ada di FluxDown.
8. **Hugging Face Model Downloader** (pencarian model, pemilihan satu varian GGUF, token gated, mirror `hf-mirror.com`, folder LM Studio) — ada di Prism.
9. **SponsorBlock, Chapter embedding otomatis, & browser YouTube bawaan (`prism-tube`)** — ada di Prism.
10. **Alat Media Pasca-Unduh `Convert` video & `Make Smaller` (kompres ke target ukuran file)** — ada di Prism.
11. **Plugin JavaScript kustom** — ada di FluxDown.
12. **Webhooks event tugas & OpenAPI spec (`/api/v1/openapi.json`)** — ada di FluxDown.
13. **Multi-NIC (pemilihan *network interface*), skrip proxy PAC JS, & GeoIP routing** — ada di FluxDown.
14. **Autentikasi HTTP Digest & NTLM** — ada di Prism.
15. **HTTP/3 (QUIC) eksperimental** — ada di Prism.
16. **Adaptif batas koneksi per-host (`HostLimits`)** (otomatis turun saat `429`/`503` dan pulih setelah *dropout*) — ada di Prism & FluxDown.
17. **Kompatibilitas protokol LocalSend (transfer LAN lintas aplikasi)** — ada di Prism (`Prism Send`).
18. **Cloud Sync opsional lintas perangkat** — ada di FluxDown (`FluxCloud`).
19. **Pengelompokan otomatis seri/episode (*Series title grouping*) & subfolder otomatis berdasarkan judul seri** — ada di FluxDown.
20. **Drag & drop link/teks multi-URL langsung dari browser + *floating drop zone*** — ada di Prism & FluxDown.
21. **Virtualized scrolling (`@tanstack/react-virtual`)** untuk ribuan unduhan dalam satu layar — ada di Prism (dan native GPUI di FluxDown).
22. **Mode `--software-rendering` & pemulihan otomatis saat WebView2 crash** — ada di Prism.
23. **Ekstensi resmi di Chrome Web Store, Edge Add-ons, dan Firefox Add-ons** (plus userscript Tampermonkey di FluxDown).
24. **Fuzzing (`fuzz/`), *test server* deterministik, & benchmark publik reproducible** — ada di Prism.

### 5.2 Fitur yang Sudah Ada di Kode DropDock, tetapi Belum Setara / Belum Terpaket Rapi
- **MCP Server:** DropDock punya `crates/engine/src/mcp.rs` dengan **7 tools** lewat stdio (`add_download`, `pause_download`, `resume_download`, `list_downloads`, `get_download_status`, `grab_links`, `send_to_device`), tetapi:
  - Tidak ada `wait_for_download`, `remove_downloads`, `queue_*`, `rss_*`, `set_speed_limit`, `download_verify`, atau `show_app`.
  - Tidak ada endpoint Streamable HTTP `/mcp` seperti FluxDown.
  - Tidak ada halaman Settings **MCP & CLI** dengan tombol *toggle izin* dan *copy config* untuk Claude/Cursor/VS Code seperti Prism.
- **CLI (`crates/cli`):** Sudah memiliki subcommand `download`, `resume`, `pause`, `list`, `serve`, `mcp`, `discover`, `pair`, `send`, tetapi **belum dibundel di `src-tauri/tauri.conf.json` (`resources`/`externalBin`) atau NSIS installer**, sehingga pengguna akhir tidak langsung memilikinya setelah instalasi.
- **Site Grabber:** Sudah bisa mengekstrak link halaman, tetapi belum selengkap crawler penuh Prism (`robots.txt`, batas kedalaman rekursif, kredensial login, proyek persisten).
- **Ekspor daftar tugas:** Sudah memiliki `history_export.rs`, tetapi belum menyediakan opsi ekspor cepat satu klik *"TXT 1 URL per baris"* / TSV seragam di batch dialog seperti Prism `v1.4.6` & FluxDown `v0.6.14`.
- **Skala Antrian (Multiple Queues):** DropDock memiliki penjadwal dan urutan antrian, tetapi Prism/FluxDown sudah mendukung banyak antrian bernama (*named queues*) dengan batas konkurensi, limit kecepatan, jadwal, dan *post-queue action* terpisah per antrian.

---

## 6. Kekurangan DropDock Dibandingkan Prism & FluxDown

1. **Ketergantungan penuh pada Windows x64:** Pengguna macOS, Linux, Windows ARM64, dan mobile sama sekali tidak terlayani; bahkan pengguna Windows yang butuh versi *portable* `.zip` atau `.msi` (enterprise/all-users) belum disediakan.
2. **Distribusi ekstensi browser masih manual:** Karena belum terbit di Chrome Web Store / Edge Add-ons / Firefox AMO, pengguna harus mengaktifkan *Developer mode* dan *Load unpacked*, yang rentan membingungkan pemula dan tidak auto-update dari store.
3. **Resiliensi server *rate-limited* belum secerdas Prism:** Tanpa tabel `HostLimits` lintas unduhan, setiap download baru bisa terus memukul server yang membatasi koneksi (mis. maks 4 koneksi) dengan `429`/`503` sebelum akhirnya gagal/lambat.
4. **Tidak ada *native* HLS/DASH engine:** Streaming `.m3u8` / `.mpd` (terutama yang butuh AES-128 atau *resume* cepat) sepenuhnya bergantung pada `yt-dlp` eksternal; jika `yt-dlp` lambat atau gagal memparse header/cookie kompleks, tidak ada jalur *fallback* native di Rust.
5. **Pengalaman AI Agent & CLI belum *plug-and-play*:** Meskipun engine `mcp.rs` & `crates/cli` sudah ditulis, keduanya belum dikemas dalam installer dan belum punya UI pengaturan, sehingga kalah jauh secara DX (*developer experience*) dari Prism (`Settings → MCP & CLI`) dan FluxDown (`Settings → API Service`).
6. **Cakupan bahasa masih terbatas (2 bahasa):** DropDock baru mendukung Inggris & Indonesia, dibanding Prism (**20 bahasa**) dan FluxDown (**18 bahasa**), termasuk belum adanya dukungan RTL (Arab/Persia) atau CJK.
7. **Tidak ada perlindungan crash WebView / *software rendering*:** Pada PC Windows dengan driver GPU bermasalah atau VRAM ketat, pengguna WebView2 berisiko menemui jendela putih/berkedip tanpa tombol `--software-rendering` seperti Prism `v1.4.6`.
8. **Skalabilitas antarmuka & *monolith* `manager.rs`:** `crates/engine/src/manager.rs` berukuran **4.529 baris** dalam satu file dan UI daftar mengandalkan pagination (bukan virtual scrolling). Pada ratusan hingga ribuan riwayat unduhan atau pemeliharaan jangka panjang, kode akan lebih sulit di-audit/dipecah dibanding modularisasi `prism-engine` / `prism-core` atau `fluxdown_engine`.
9. **Belum ada verifikasi kualitas terbuka setara Prism:** Tidak ada `testserver` benchmark deterministik (terhadap `curl`/`aria2c`), belum ada suite *fuzzing* parser HTTP/nama file/torrent, serta belum ada *live web demo* atau komunitas terpusat (mis. Discord).
10. **Kurangnya dukungan autentikasi enterprise (Digest/NTLM) & proxy PAC:** Membuat DropDock kurang cocok untuk lingkungan intranet/kampus/kantor dibandingkan Prism (NTLM/Digest) dan FluxDown (PAC JS).
11. **Ekosistem integrasi lanjutan masih tipis:** Belum ada webhooks, OpenAPI, kompatibilitas penuh aria2 JSON-RPC, kompatibilitas LocalSend, maupun plugin pihak ketiga.

---

## 7. Kelebihan DropDock yang Sudah Kompetitif / Lebih Unggul

Agar perbandingan tetap objektif, berikut area di mana **DropDock v1.5.6** sudah sangat kuat bahkan melampaui salah satu atau kedua pesaing:

1. **Nol telemetri & *signed updater* Ed25519:** Berbeda dari FluxDown (telemetri + *crowd CDN* aktif default) dan Prism (installer belum *signed*), DropDock menggabungkan privasi penuh dengan pembaruan dalam aplikasi yang diverifikasi tanda tangan kriptografis Ed25519.
2. **Kustomisasi visual paling kaya:** **40 palet accent color WCAG AA** dengan **40 ikon objek unik** dan sinkronisasi penuh ke `DropDockMark` serta mini window (Prism hanya 6 warna aksen).
3. **Fitur unik untuk power-user Windows:**
   - **Image Gallery Downloader (`gallery-dl`)** terintegrasi.
   - **Debrid resolver** (magnet → tautan HTTPS cepat) terhubung ke UI.
   - **Guard mikrofon aktif (WASAPI)** & *call throttling* / **pause on battery power**.
   - **Perlindungan *disguised webpage*** universal (`looks_like_html_body`) & retry `Kind::Decode` *progress-aware* (`v1.5.5`).
   - **140+ aturan routing tipe file** dengan ikon warna konsisten tanpa border berat.
4. **Lisensi permisif MIT & ukuran binary ringkas** (~6,8 MB installer NSIS x64, `dropdock.exe` ~16,2 MB) dibanding kompleksitas multi-service & AGPL-3.0 milik FluxDown.
5. **Fokus bahasa Indonesia kelas satu:** Terjemahan `id-ID` terawat sejak awal hingga detail label palet warna.

---

## 8. Peta Jalan Rekomendasi Prioritas untuk DropDock

### Prioritas Tinggi (P0 — Dampak Terbesar, Usaha Efisien)
1. **Perkuat ketahanan HTTP engine (`crates/engine/src/manager.rs`, `probe.rs`):**
   - Tambahkan tabel **`HostLimits`** per host (belajar otomatis batas koneksi saat `429`/`503`/reset, pulih otomatis saat semua koneksi putus bersamaan).
   - Validasi body awal segmen agar respons pendek seperti `"too many connections"` yang salah dilabeli `206` tidak merusak file arsip.
2. **Bundel `dropdock-cli` ke installer & tambahkan tab Settings `MCP & CLI`:**
   - Masukkan binary CLI ke `src-tauri/tauri.conf.json` (`externalBin`/`resources`).
   - Tambahkan toggle izin + tombol salin konfigurasi MCP (Claude Desktop/Cursor/VS Code) dan lengkapi tool MCP (`wait_for_download`, `remove_downloads`, `set_speed_limit`, `list_queues`).
3. **Publikasikan ekstensi ke Chrome Web Store, Edge Add-ons & Firefox AMO:**
   - Hilangkan hambatan *Developer mode* / *Load unpacked* untuk pengguna baru.

### Prioritas Menengah (P1 — Menutup Kesenjangan Fitur Utama)
4. **Engine HLS (`.m3u8`) & DASH (`.mpd`) *native* di Rust:**
   - Kurangi ketergantungan pada `yt-dlp` untuk stream web langsung, dengan dukungan dekripsi AES-128 & segmen paralel.
5. **Dukungan `--software-rendering` & pemulihan WebView2 crash** di `src-tauri/src/main.rs` + opsi di Settings.
6. **Pecah `crates/engine/src/manager.rs` (4.529 baris)** menjadi modul fokus (`worker`, `retry`, `host_limits`, `queue`, `checkpoint`) serta tambah *testserver* benchmark deterministik (terhadap `curl` dan `aria2c`).
7. **Sediakan paket Windows Portable `.zip` & `.msi`** pada workflow rilis GitHub Actions.
8. **Tambahkan *drag & drop* multi-link + ekspor cepat `.txt` (1 URL per baris)** dan dukungan **multiple named queues**.

### Prioritas Strategis (P2 — Diferensiasi & Ekspansi)
9. **Integrasi Hugging Face Model Downloader** (pencarian model, varian GGUF, SHA-256, token gated, folder LM Studio).
10. **SponsorBlock + chapter embedding** di `media.rs` dan alat media pasca-unduh (**Convert** / **Make Smaller** target MB).
11. **Autentikasi HTTP Digest & NTLM** serta dukungan **BitTorrent Web Seeds (BEP 19)**.
12. **Kompatibilitas protokol LocalSend** di `devices.rs` agar bisa langsung bertukar file dengan ponsel Android/iOS tanpa app mobile DropDock dulu.

### Prioritas Jangka Panjang (P3 — Ekspansi Ekosistem)
13. **Port lintas platform (Linux & macOS)** pada lapisan OS (`power`, `motw`, `native_messaging`, `autostart`, `storage`).
14. **Perluasan lokalisasi (i18n)** ke bahasa populer lainnya (ES, DE, FR, JA, ZH, PT-BR, RU, AR/RTL).
15. **Webhooks, OpenAPI (`/api/v1/openapi.json`), & Docker headless image** jika DropDock ingin memasuki segmen server/NAS seperti FluxDown.
16. **Opsi *virtualized list*** bila pengguna membutuhkan satu halaman tanpa pagination untuk ribuan item.
