<div align="center">

<img src="docs/assets/dropdock-icon.png" width="96" height="96" alt="DropDock Logo" />

# DropDock

**A local-first, multi-segment HTTP & BitTorrent download manager for Windows x64 — engineered with Rust, Tauri 2, and React 19.**

<p>
  <img src="docs/assets/flag-us.svg" width="20" height="14" alt="English" /> <strong>English (Default)</strong>
  &nbsp;&nbsp;|&nbsp;&nbsp;
  <a href="README.id.md"><img src="docs/assets/flag-id.svg" width="20" height="14" alt="Bahasa Indonesia" /> Bahasa Indonesia</a>
</p>

### Built With Core Stack

[![Release](https://img.shields.io/badge/Release-v1.6.0-171717?style=for-the-badge&logo=github&logoColor=white)](https://github.com/zypherianastrid/DropDock/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-Engine-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri 2](https://img.shields.io/badge/Tauri_2-Desktop_Shell-24C8D8?style=for-the-badge&logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Tokio](https://img.shields.io/badge/Tokio-Async_Runtime-171717?style=for-the-badge&logo=rust&logoColor=white)](https://tokio.rs/)
[![SQLite](https://img.shields.io/badge/SQLite_WAL-Persistence-003B57?style=for-the-badge&logo=sqlite&logoColor=white)](https://sqlite.org/)
[![React 19](https://img.shields.io/badge/React_19-UI-20232A?style=for-the-badge&logo=react&logoColor=61DAFB)](https://react.dev/)
[![TypeScript](https://img.shields.io/badge/TypeScript-Strict-3178C6?style=for-the-badge&logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![Tailwind CSS v4](https://img.shields.io/badge/Tailwind_CSS_v4-Styling-06B6D4?style=for-the-badge&logo=tailwindcss&logoColor=white)](https://tailwindcss.com/)
[![Vite](https://img.shields.io/badge/Vite-Bundler-646CFF?style=for-the-badge&logo=vite&logoColor=white)](https://vite.dev/)
[![React Aria](https://img.shields.io/badge/React_Aria-Accessible_UI-E1251B?style=for-the-badge&logo=adobe&logoColor=white)](https://react-spectrum.adobe.com/react-aria/)
[![BitTorrent](https://img.shields.io/badge/librqbit-BitTorrent-3B6B91?style=for-the-badge&logo=bittorrent&logoColor=white)](https://github.com/ikatson/rqbit)
[![Browser Extensions](https://img.shields.io/badge/Chrome_%7C_Edge_%7C_Firefox-MV3_Integration-4285F4?style=for-the-badge&logo=googlechrome&logoColor=white)](extension/)
[![Windows 10/11](https://img.shields.io/badge/Windows_10_%2F_11-x64_NSIS-0078D6?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/zypherianastrid/DropDock/releases)

</div>

---

## Navigation & Table of Contents

<p align="center">
  <a href="#what-is-dropdock"><strong>What is DropDock</strong></a> &nbsp;·&nbsp;
  <a href="#why-dropdock-vs-alternatives"><strong>Comparison</strong></a> &nbsp;·&nbsp;
  <a href="#complete-feature-breakdown-with-screenshots"><strong>Features</strong></a> &nbsp;·&nbsp;
  <a href="#architecture--technology-stack"><strong>Architecture</strong></a> &nbsp;·&nbsp;
  <a href="#installation--quick-start"><strong>Quick Start</strong></a> &nbsp;·&nbsp;
  <a href="#keyboard-shortcuts"><strong>Shortcuts</strong></a>
</p>

<details open>
<summary><strong>Feature Directory (01–10)</strong></summary>

<table>
  <thead>
    <tr>
      <th width="50%">Core Engine &amp; Capture (01–05)</th>
      <th width="50%">Routing, Security &amp; Shell (06–10)</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td>
        <code>01</code> <a href="#1-multi-segment-http-transfer-engine"><strong>Multi-Segment HTTP Engine</strong></a><br />
        <sub>32 threads, positional I/O, segment stealing &amp; URL refresh</sub>
      </td>
      <td>
        <code>06</code> <a href="#6-rule-based-file-routing--140-file-types"><strong>Rule-Based Routing &amp; 140+ Types</strong></a><br />
        <sub>Priority rules, custom folders &amp; Remember this path</sub>
      </td>
    </tr>
    <tr>
      <td>
        <code>02</code> <a href="#2-native-bittorrent--magnet-support"><strong>Native BitTorrent &amp; Magnet</strong></a><br />
        <sub>Selective file checklist, swarm telemetry &amp; upload caps</sub>
      </td>
      <td>
        <code>07</code> <a href="#7-security-checksums--post-download-automation"><strong>Security, Checksums &amp; Post-Actions</strong></a><br />
        <sub>SHA-256/MD5, ZIP test, Defender scan &amp; NTFS MOTW</sub>
      </td>
    </tr>
    <tr>
      <td>
        <code>03</code> <a href="#3-idm-style-link-grabber-smart-url-input-batch-wildcards--libraries"><strong>Link Grabber, Wildcards &amp; Libraries</strong></a><br />
        <sub>Page crawler, batch ranges, confirmation &amp; workspaces</sub>
      </td>
      <td>
        <code>08</code> <a href="#8-floating-mini-window-tray--audio-chimes"><strong>Mini Window, Tray &amp; Chimes</strong></a><br />
        <sub>Detected / Progress / Completed dialogs &amp; tray restore</sub>
      </td>
    </tr>
    <tr>
      <td>
        <code>04</code> <a href="#4-bandwidth-control-call-throttling--proxies"><strong>Bandwidth, Call Throttling &amp; Proxies</strong></a><br />
        <sub>Live caps, WASAPI mic auto-throttle &amp; HTTP/SOCKS5</sub>
      </td>
      <td>
        <code>09</code> <a href="#9-browser-companion-extensions-mv3"><strong>Browser Extensions (MV3)</strong></a><br />
        <sub>7 browsers auto-detected via Native Messaging host</sub>
      </td>
    </tr>
    <tr>
      <td>
        <code>05</code> <a href="#5-automated-scheduler-battery--power-actions"><strong>Scheduler, Battery &amp; Power</strong></a><br />
        <sub>Off-peak windows, AC/battery guard &amp; shutdown timer</sub>
      </td>
      <td>
        <code>10</code> <a href="#10-desktop-interface-detail-views--shortcuts"><strong>Desktop UI, Inspector &amp; Updates</strong></a><br />
        <sub>Speed chart, 5k+ virtualization &amp; Ed25519 auto-updater</sub>
      </td>
    </tr>
  </tbody>
</table>

</details>

---

## What is DropDock?

**DropDock** is an open-source, high-speed desktop download manager engineered specifically for **64-bit Windows (`x86_64`)**. Rather than relying on legacy Win32 MFC dialogs, bloated Chromium-based Electron runtimes, JVM memory footprints, or proprietary trialware nags, DropDock pairs a pure **Rust** asynchronous transfer core (`tokio` + `reqwest` + `librqbit` + `rusqlite`) with a crisp **Tauri 2 + React 19** interface styled cleanly around utilitarian Swiss typography.

Whether grabbing a single installer, splitting large multi-gigabyte archives across 32 concurrent HTTP Range streams, expanding wildcard mirror lists in batches, refreshing expired CDN links without losing progress, or selecting individual files inside multi-file BitTorrent magnets, DropDock captures, schedules, routes, verifies, and organizes every transfer in one local-first SQLite WAL database.

---

## Why DropDock vs. Alternatives

| Capability | **DropDock** | Internet Download Manager (IDM) | Free Download Manager (FDM) | JDownloader 2 | Motrix |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Native Rust + Tauri 2 (~7.85 MB Installer)** | ✅ Yes | ❌ Legacy Win32 MFC | ❌ C++ / Qt | ❌ Heavy JVM | ❌ Heavy Electron |
| **Multi-Segment HTTP (`1–32` threads + dynamic stealing)** | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | ⚠️ Static `aria2` |
| **Native BitTorrent / Magnet + Selective File Checklist** | ✅ Built-in (`librqbit`) | ❌ No Torrent Support | ✅ Yes | ❌ No | ✅ Via `aria2` |
| **Call / Microphone Adaptive Throttling (`WASAPI`)** | ✅ Automatic | ❌ No | ❌ No | ❌ No | ❌ No |
| **Priority Routing Rules (`ext`, `domain`, `regex`, `MIME`, `size`)** | ✅ 14 Built-in + JSON | ⚠️ Extension Only | ⚠️ Basic Folder | ⚠️ Packagizer | ❌ No |
| **Multi-Hash (`SHA-256/1`, `MD5`, `CRC32`) & Safe ZIP Test** | ✅ Built-in | ❌ No | ❌ No | ⚠️ CRC Basic | ❌ No |
| **Auto-Extract (`Zip-Slip` Guard) & Defender Scan** | ✅ Built-in | ❌ No | ❌ No | ✅ Unpack Only | ❌ No |
| **NTFS `Zone.Identifier` & Expired URL Refresh** | ✅ Built-in | ✅ Yes | ⚠️ Partial | ❌ No | ❌ No |
| **Floating Mini Window with Live Scrollable 32-Segment Inspector** | ✅ Yes (Tray 2× Click) | ⚠️ Classic Dialog | ❌ No | ❌ No | ❌ No |
| **Licensing & Privacy** | ✅ 100% Free & Local-First | ❌ Paid / Trial Nag | ⚠️ Closed Core | ⚠️ Bundleware | ✅ Open Source |

---

## Complete Feature Breakdown (with Screenshots)

### 1. Multi-Segment HTTP Transfer Engine

![DropDock Active Transfers, 32/32 Connections & Smooth Speed Graph](docs/screenshots/active-transfers-light.png)

- **Up to 32 Concurrent Threads per File & 128 Global Connections:** Splits range-capable HTTP/HTTPS transfers across `1–32` parallel connections while supporting `1–20` simultaneous downloads and `1–128` global HTTP sockets (`AppSettings`), accurately reflected in real time on **Active Connections** (`32 / 32`).
- **Preallocated Positional Async Disk I/O (`PositionalWriter`):** Preallocates target temporary files and writes chunks directly to their exact byte offsets out of order — eliminating post-download file concatenation pauses and disk fragmentation.
- **Dynamic Slow-Segment Stealing (`steal_segment_range`):** Automatically halves the largest remaining active byte range when fast worker threads finish early so the tail never bottleneck-stalls at 99%.
- **Resumability & Validator Safety (`If-Range`, `ETag`, `Last-Modified`):** Verifies server validators on resume and safely restarts from byte zero only when upstream artifacts actually change.
- **Expired URL Refresh (`Refresh Download Address`):** Replace dead/expired CDN download tokens on paused or failed transfers while preserving every byte segment already written to disk.
- **Smart Preflight Probe & Webpage Redirect Guard:** Probes `HEAD` and fallback `GET Range: bytes=0-0` headers using `native-tls` (Windows Schannel), extracts RFC 6266 / RFC 5987 filenames, infers extensions from MIME types when omitted, and blocks HTML captive/error pages from silently overwriting binary archives (`.zip`, `.7z`, `.exe`).
- **Automatic Segment Retries & Crash Recovery:** Exponential backoff retries for transient network drops, plus SQLite WAL crash recovery on startup moving interrupted transfers safely to `Paused` without losing segment maps.

---

### 2. Native BitTorrent & Magnet Support

![DropDock Native BitTorrent Peer Telemetry & Selective File Checklist](docs/screenshots/torrent-detail-dark.png)

- **Unified HTTP + BitTorrent Queue (`librqbit`):** Paste `magnet:?` links, select local `.torrent` files via file picker, or pass `.torrent` HTTP URLs into the same queue, libraries, categories, and history system as HTTP transfers.
- **Selective File Checklist:** Probe torrent metadata beforehand or toggle individual files on and off anytime from the Download Detail page (`Apply File Selection`).
- **Live Swarm Telemetry & Seeding Controls:** Real-time display of connected peers (`peersConnected`), active seeders (`seeders`), upload throughput (`KB/s`), uploaded bytes, toggleable **Seed after torrent completes**, and configurable **Torrent Upload Speed Cap (KB/s)**.

---

### 3. IDM-Style Link Grabber, Smart URL Input, Batch Wildcards & Libraries

![DropDock Link Grabber Workspace](docs/screenshots/link-grabber-dark.png)

![DropDock Batch URL Wildcard Expander](docs/screenshots/add-batch-wildcard-light.png)

- **Built-In IDM-Style Link Grabber (`/grabber`):** Scan any webpage (single page or same-origin depth 2 crawl) to extract downloadable installers, archives, videos, documents, and embedded media — complete with category filter pills, direct-file toggle, live text filter, `Select all` indeterminate checkbox, custom destination picker, and one-click **Download Selected** or **Schedule Selected**.
- **Single & Advanced Transfer Options:** Override filename, choose save directory/category, attach custom HTTP `Referer`, `User-Agent`, HTTP `Basic Auth` credentials, pre-supply expected `SHA-256` checksum, pick queue priority (`High`, `Normal`, `Low`), or schedule/add paused.
- **Sequence Wildcard Batch Downloader:** Paste multi-line URLs or compact sequence expressions supporting zero-padded ranges (`[01..20]`), stepped numeric sequences (`[1..10:2]`), and alphabetic ranges (`[a..z]`) with live expanded link preview before queuing.
- **Confirmation-First Capture & Drag-and-Drop:** Captured browser and clipboard links open the Confirmation Mini Window first (`Ask each time` default) so you can inspect metadata, pick a path, or schedule before downloading starts.
- **Multi-Library Workspaces:** Create, rename, relocate, and delete independent **Download Libraries** (each with its own root directory, counts, and instant switching from the sidebar).

---

### 4. Bandwidth Control, Call Throttling & Proxies

![DropDock Speed, Concurrency, Call Throttling & Proxy Settings](docs/screenshots/settings-speed-proxy-light.png)

- **Hierarchical Token-Bucket Rate Limiter (`SpeedLimitCoordinator`):** Apply or lift global KB/s caps from the header quick-menu (`Uncapped`, `512 KB/s`, `1 MB/s`, `5 MB/s`, or custom value in Settings) AND set per-download speed limits live without restarting workers.
- **Voice Call / Microphone Adaptive Throttling (`WASAPI`):** Automatically monitors Windows audio capture sessions; when your microphone goes active in a call or meeting, DropDock smoothly throttles transfer bandwidth to a configurable percentage (`10–90%`) and restores full speed once the call ends.
- **Proxy Modes:** Full support for **System Proxy**, **Custom HTTP Proxy**, **SOCKS5 Proxy** (with optional username/password authentication), or **Direct** connection bypass.

---

### 5. Automated Scheduler, Battery & Power Actions

![DropDock Off-Peak Scheduler & Power Automation](docs/screenshots/settings-schedule-dark.png)

- **Recurring Off-Peak Time Windows:** Configure start/stop clock windows (`HH:MM`), overnight wrap handling (e.g. `00:00–06:00`), individual weekday toggles (`Mon`–`Sun`), DST/sleep wall-clock resilience, and one-click `Start Queue Now` override.
- **Battery Power Protection (`Pause on Battery Power`):** Detects laptop AC/DC status via Win32 Power APIs and automatically pauses active transfers when unplugged.
- **Post-Queue Power Automation:** Optionally trigger `Sleep`, `Hibernate`, `Shut Down`, or `Close DropDock` once all active/queued items complete, guarded by a cancelable countdown dialog (`PowerCountdownDialog`).

---

### 6. Rule-Based File Routing & 140+ File Types

![DropDock Automated File Routing Rules](docs/screenshots/settings-routing-light.png)

![DropDock Completed Downloads with File Icons, Duration & Categories](docs/screenshots/completed-queue-light.png)

- **Priority Routing Engine (`crates/engine/src/routing.rs`):** Evaluates enabled rules top-to-bottom by priority across **5 condition types**:
  1. `Extension` (e.g., `.iso,.img,.vhd` or `.mp4,.mkv`)
  2. `Domain` (e.g., `github.com`, `releases.ubuntu.com`)
  3. `UrlRegex` (full Rust regex matching)
  4. `MimeType` (e.g., `video/*`, `application/x-bittorrent`)
  5. `SizeRange` (min/max byte bounds)
- **14 Built-in Production Rule Presets:** Preloaded rules covering Disk Images & ISOs, Windows Installers, Mobile Packages, Archives, Documents, Videos, Audio, Images & Design, Fonts & Subtitles, GitHub Releases, Driver Mirrors, Git Tarballs, Media Streams, and Large Files (`> 100 MB`), with reordering, custom folder targets, `Restore Built-in`, and JSON **Export / Import Rules**.
- **140+ Recognized File Extensions & 5 Clean 1-Word Categories:** Maps over 140 extensions into `Documents`, `Video`, `Applications`, `Compressed`, and `Others` with dedicated per-extension icons, human type labels (`Matroska Video (.mkv)`, `7-Zip Archive (.7z)`, `Android Package (.apk)`, etc.), and recorded download durations.
- **Remember This Path Checkbox:** One click inside the Detected Mini Window saves a persistent high-priority extension rule (with Domain fallback for extensionless URLs) in SQLite.

---

### 7. Security, Checksums & Post-Download Automation

![DropDock Integrity Verification, Post-Download Automation & Temp Cache](docs/screenshots/settings-advanced-security-dark.png)

- **NTFS Mark-of-the-Web (`Zone.Identifier`):** Writes sanitized NTFS Alternate Data Streams (`ZoneId=3`, `ReferrerUrl`, `HostUrl`) onto downloaded files so Windows Explorer and SmartScreen preserve provenance safety.
- **Automatic & Manual Integrity Verification:** Validates HTTP `Digest` / RFC 9530 `Content-Digest` SHA-256 headers automatically after completion, plus on-demand **Checksum Verification** (`SHA-256`, `SHA-1`, `MD5`, `CRC32`) and **Non-Extracting ZIP Archive Integrity Testing**.
- **Safe Auto-Extraction & Windows Defender Scan:** Optionally extracts `.zip` archives into clean sibling folders with strict **Zip-Slip path-traversal protection**, and/or runs `MpCmdRun.exe` **Microsoft Defender** malware scans automatically upon completion.
- **History Export & Safe Cache Purge:** Export completed history to **RFC 4180 CSV** or **JSON**, delete safely to Windows Recycle Bin (`trash`), and inspect/purge temporary cache while active `.part` files stay locked and protected.

---

### 8. Floating Mini Window, Tray & Audio Chimes

<div align="center">
  <img src="docs/screenshots/mini-window-detected.png" width="31%" alt="DropDock Mini Window Detected" />
  <img src="docs/screenshots/mini-window-segments.png" width="31%" alt="DropDock Mini Window Progress with 6 Visible Scrollable Segments" />
  <img src="docs/screenshots/mini-window-completed.png" width="31%" alt="DropDock Mini Window Completed Dialog" />
</div>

- **3-Mode On-Demand Mini Window (`Detected`, `Progress`, `Completed`):** Spawns centered on the primary monitor work area with synchronized native Windows and CSS compositor (`cubic-bezier(0.22, 1, 0.36, 1)`) open, close, and mode-resize transitions, persistent open state across outside clicks and taskbar switches (minimizes cleanly without auto-closing), full-header drag across the DropDock logo and title, and Windows reduced-motion support:
  - **File Detected:** Shows filename, category, probed file size, Resumable / Single Stream status, inline editable save path, `Remember this path` checkbox, quick **Schedule Clock** icon, and `Start Download` (`384px` compact height).
  - **Live Progress (6 Visible Scrollable Segments):** Displays aggregate speed, ETA, live active connections (`32 / 32`), an inline **Save to · Browse · Category** destination bar directly beneath the speed monitor, `SegmentBar` + **6-row scrollable `Segment Connections` inspector** (`#01..#32`), and a footer featuring `Cancel`, Speed Cap, the quick **Schedule Clock** icon, the **Enter (`Show DropDock`)** jump button, and `Pause`/`Resume`.
  - **Completed Dialog & Synthesized WAV Chime:** Compact `264px` dialog displaying file metadata, download duration, verified badge (`SHA-256 Verified`), the **Enter (`Show DropDock`)** jump button beside `Open Folder` (`explorer.exe /select,"..."`) and `Open File` — both automatically closing the Mini Window smoothly once opened — plus an in-memory PCM completion chime via `PlaySoundW`. When DropDock's main window is actively focused/fullscreen, Mini Window popups stay suppressed so only the completion sound plays.
- **Windows System Tray & Taskbar Integration:** Displays live aggregate speed on hover tooltip, mirrors active/paused/error progress onto the Windows taskbar button, automatically opens the **Mini Window** when clicked from the tray while downloads are active after closing Main Window (and restores the live window cleanly when minimized). Supports silent `--minimized` autostart on Windows sign-in.

---

### 9. Browser Companion Extensions (MV3)

![DropDock Automatic Browser Extension Installer](docs/screenshots/settings-extensions-dark.png)

- **Single-Binary Native Messaging Host (`dropdock.exe --native-messaging`):** Runs headless over per-user Windows Named Pipes (`reject_remote_clients(true)` + cryptographic pipe token) without initializing WebView2.
- **Supports 7 Browsers in `Settings -> Extensions`:** Auto-scans registry & install paths for **Google Chrome**, **Mozilla Firefox**, **Microsoft Edge**, **Brave Browser**, **Chromium**, **Vivaldi**, and **Opera** with single-color vector browser logos, HKCU native host registration status, `Re-register`, `Open Folder`, and `Open Browser & Copy Path`.
- **Extension Capabilities (`extension/`):** Intercepts browser downloads above configurable KB thresholds cleanly (`onDeterminingFilename`), bypasses cleanly on `Alt`-click fallback, manages excluded domains from the companion popup, and adds `"Download with DropDock"` context menus on links and selected URLs.

---

### 10. Desktop Interface, Detail Views & Shortcuts

![DropDock Detail Files Split Inspector](docs/screenshots/detail-files-dark.png)

![DropDock General Settings & Language Flag Selector](docs/screenshots/settings-general-light.png)

![DropDock Application Updates & About Card](docs/screenshots/settings-about-light.png)

- **Utilitarian Light, Dark & System Themes:** Clean monochrome graphite & paper surface hierarchy (`src/index.css`) paired with `Instrument Sans` UI typography and tabular `Spline Sans Mono` numbers; custom **React Aria** primitive library enforced by `scripts/check-ui-primitives.mjs`.
- **Smooth Transfer Speed Graph (`SpeedChart`):** Flush-left aligned chart rendered via `ResizeObserver` at 1:1 CSS pixels with Fritsch–Carlson monotone cubic Hermite splines where historical points remain rock-solid and only the live trailing round endpoint (`<circle>`) animates smoothly.
- **Dedicated Views & 5,000+ Row Virtualization:** Includes `All Downloads`, `Active`, `Paused`, `Completed`, `Scheduled`, **Detail Files** (split-pane inspector with filter pills, pagination, and full technical telemetry), and category views — with smooth virtualized row rendering and unified non-flickering row + sticky Actions hover transitions.
- **Full Localization & Config Portability:** Bilingual `English (Default)` and `Bahasa Indonesia` interface with flag icons in Settings, **Settings JSON Export / Import / Reset**, **Ed25519 Signed Auto-Updater**, **About Application** branding card, and rolling size-capped diagnostic logs.

---

### 11. FTP/FTPS, Multi-Source Mirrors, Proxy & Site-Specific Network Rules

![DropDock Site-Specific Network Rules & Browser-Like Mode](docs/screenshots/01-settings-network-rules.png)

![DropDock FTPS, Multi-Source Mirrors & Per-Download Proxy](docs/screenshots/02-add-url-ftp-mirrors-proxy.png)

- **FTP & FTPS Transfers:** Direct passive/EPSV transfers with TLS encryption (`ftps://`), `SIZE`/`MDTM` probing, and `REST` byte-range resumption.
- **Multi-Source Mirroring & Per-Download Proxy:** Pull segments concurrently across multiple mirror URLs and assign custom HTTP/SOCKS5 proxies per transfer.
- **Site-Specific Network Rules & Browser-Like Mode:** Configure per-domain concurrency, proxy overrides, and realistic browser request headers, plus strict file-identity validation before resuming expired links.

---

### 12. Video, Playlist, Audio Conversion & Image Gallery (`yt-dlp` + `FFmpeg` + `gallery-dl`)

![DropDock Video, Playlist, Subtitles & Audio Conversion](docs/screenshots/03-add-url-video-playlist.png)

![DropDock Progressive Media Preview](docs/screenshots/04-detail-progressive-preview.png)

![DropDock Image Gallery Downloader & Filters](docs/screenshots/05-image-gallery-scanned.png)

![DropDock Image Gallery Size & Type Filters](docs/screenshots/06-image-gallery-filtered.png)

- **MDM-Style Auto-Managed Helpers:** Installer stays slim (~6.8 MiB) while DropDock automatically provisions and SHA-256 verifies `yt-dlp`, `ffmpeg`, and `gallery-dl` into `%LOCALAPPDATA%\DropDock\tools\` in the background.
- **Video, Playlists, Channels & Subtitles:** Quality selection, YouTube playlists/channels, subtitle download & embedding, browser-cookie authenticated videos, progressive playback preview, and **MP3 / Opus / FLAC** audio conversion.
- **Image Gallery Downloader:** Supports **Flickr**, **Imgur**, **DeviantArt**, and 300+ gallery sites with high-resolution `srcset` extraction and size/type filters.

---

### 13. Torrent RSS Feeds, Sequential Streaming, Trackers, Blocklist & Debrid

![DropDock Torrent Ratio, Sequential, Trackers & IP Blocklist](docs/screenshots/07-settings-torrent-advanced.png)

![DropDock Torrent RSS Feeds & Regex Filtering](docs/screenshots/08-settings-torrent-rss.png)

![DropDock Magnet Sequential & Debrid Offloading](docs/screenshots/09-add-url-magnet-debrid.png)

- **RSS Automation & Filtering:** Subscribe to torrent RSS feeds with regex include/exclude/size rules and automatic torrent queuing.
- **Swarm & Power Controls:** Sequential downloading (watch-while-downloading), custom & public tracker lists, IP blocklists, automatic seed ratio stop, metered-connection auto-pause, and **Debrid service** offloading.

---

### 14. Source Crawlers, Package Grouping, 12-Item Pagination, Dedicated CLI, MCP & Remote Devices

![DropDock Link Grabber Package Grouping & SHA-256 Manifest](docs/screenshots/10-grabber-packages-sha256.png)

![DropDock Google Drive Direct Download Resolver](docs/screenshots/11-add-url-gdrive-resolved.png)

![DropDock Link Grabber 12-Item Pagination](docs/screenshots/14-grabber-pagination-12.png)

![DropDock Extensions Open Folder & Copy Path](docs/screenshots/13-settings-extensions-copypath.png)

![DropDock Automation API, CLI, MCP, Phone-to-PC & LAN Devices](docs/screenshots/12-settings-remote-mcp-devices.png)

- **Smart Source Crawlers & Resolvers:** Recursive **FTP** & **HTTP `Index of`** directory crawlers preserving source folder structure, **Google Drive** direct download resolver, **GitHub Release** asset grabber, **Hugging Face** model & dataset downloader, `SHA256SUMS` / `lfs.oid` digest verification, multi-format archive auto-extraction (`.zip`, `.tar`, `.tar.gz`, `.7z`, `.rar`), package-based link grouping, and **12-item pagination**.
- **Dedicated CLI (`dropdock-cli`) & Headless Mode:** Standalone `download`, `resume`, `pause`, `list`, `serve`, `mcp`, `discover`, `pair`, `send`, and `handover` commands.
- **MCP Server, aria2 JSON-RPC & Multi-Device Remote:** Stdio & HTTP **MCP Server** for AI assistants, **aria2-compatible HTTP & WebSocket JSON-RPC**, HTTPS remote control, **Phone-to-PC** mobile `/remote` web UI, 6-digit **Device Pairing**, UDP **LAN Discovery**, URL push, and SHA-256 verified **File Handover**.

---

### 15. Multi-Segment YouTube Downloader, Resolution Selector & Content-Fitted Mini Window (`v1.4.1`)

![DropDock Mini Window Multi-Segment YouTube Progress](docs/screenshots/15-mini-progress-8seg.png)

![DropDock Video Quality & Format Selector](docs/screenshots/16-mini-detected-video-quality.png)

- **True Multi-Segment YouTube & Media Downloads:** Resolves direct HTTP video/audio streams via `yt-dlp -j`, probes `206 Partial Content` byte ranges, downloads segments concurrently through DropDock's multi-segment engine (`8 / 8` active segments), and muxes into `.mp4` or converts to `.mp3` via PyPI-provisioned `FFmpeg` (with automatic `yt-dlp` fallback for HLS/non-range streams).
- **Live Quality, Size, Icon & Category Switching:** Choose **Best**, **1080p**, **720p**, **480p**, **360p**, or **Audio Only (MP3)** right in `File Detected` — file size, icon (`Video` / `Audio`), extension (`.mp4` / `.mp3`), and save location update live as you switch.
- **Refined Mini Window & Video Overlay Button:** Content-fitted auto-height (`ResizeObserver`), natural non-always-on-top window stacking, full-width destination rail, and a non-sticky **Download** button anchored cleanly to the top-right corner of HTML5 `<video>` players.

---

### 16. Universal Browser Cookie Forwarding & Disguised Webpage Protection (`v1.4.2`)

- **Authenticated Background Probing Across All Sites:** DropDock's mini window now probes intercepted browser downloads using the captured `Cookie`, `Referer`, and `User-Agent` headers instead of bare requests, preventing session-gated CDNs from redirecting to small HTML login/landing pages (`3 KB` instead of the real multi-GB file).
- **Same-Site Subdomain & Incognito Cookie Scoping:** Both the browser extension (`v1.4.2`) and Rust engine share cookies across sibling subdomains of the same registrable domain (including 2-part ccTLDs like `.co.uk`/`.co.id`) and read Incognito/private cookie stores while strictly isolating multi-tenant suffixes (`github.io`, `cloudfront.net`, `amazonaws.com`, etc.) and lookalike domains.
- **Universal HTML/Error-Page Rejection & Range-GET Fallback:** When `HEAD` returns a webpage warning or `400/401/403/405/406/415/501`, DropDock retries via `GET Range: bytes=0-0` (and handles `416 Content-Range`). Magic-byte HTML sniffing catches disguised HTML pages even when mislabeled as `application/octet-stream`, across an expanded binary extension list and during `RestartFromZero` re-probes.
- **Original URL & Size-Hint Preservation:** When a probe hits a webpage redirect or an extreme size drop (`>= 1 MB` browser hint vs `< 64 KB` redirected/text response), DropDock preserves the original download URL, size hint, and captured headers for `Start Download`.

---

### 17. Mini Window Tooltip Fix & More Reliable Browser Interception (`v1.4.3`)

- **No More Auto-Shown `"Close window"` Tooltip:** Tooltips now open on focus only for genuine keyboard navigation (`:focus-visible`), close immediately on window blur/hide, and the Mini Window clears stale focus on open/close so reopening never triggers a lingering header tooltip.
- **Reliable Browser Download Interception:** Replaced permanent integer-only download ID deduplication (which could silently skip reused Chromium download IDs after restarts/history clears) with a 30-second `${id}:${url}` TTL map, added an automatic 150 ms native-messaging retry on transient pipe busy errors, added a 1 s cookie-lookup timeout, and added HTTP fallback when `finalUrl` is non-HTTP (e.g. `blob:`).

---

### 18. Exact Mini Window Auto-Sizing & Context Menu Fix (`v1.4.4`)

- **No More Excess Blank Space in Mini Window:** Tracks measured DOM height per mode via a dedicated resize epoch, resolves completed downloads to `Completed` mode dimensions (`448 px`), measures layout `offsetHeight` (unaffected by CSS enter scale), and re-checks against `window.innerHeight` after transitions so `Download Complete` fits tightly with zero trailing blank space.
- **Clean Extension Startup:** Serializes `contextMenus.removeAll()` → `contextMenus.create()` and reads `runtime.lastError` in callbacks, eliminating `Cannot create item with duplicate id download-with-dropdock` errors on startup/reload.

---

### 19. Redesigned Shell, Accent System, Adaptive Pagination & YouTube Fix (`v1.5.0`)

- **Refined Shell & Accent Palette:** Soft tinted outer shell (`--dd-shell`) paired with a floating pure-white main sheet, 7 curated accent presets (`Indigo` default, `Cobalt`, `Emerald`, `Teal`, `Amber`, `Rose`, `Graphite`), solid accent active sidebar tabs, unified brand tray stroke (`var(--dd-primary)`), and `primary` `+ New URL` toolbar buttons across all queue/category/detail views.
- **Modern Settings & Full-Width Layout:** Added icons and pill-style active tabs across all 6 Settings tabs (`General`, `Speed & Connection`, `File Routing & Rules`, `Schedule`, `Advanced`, `Extensions`), expanded Settings panels to full width, and aligned concentric border radii on theme `SegmentedControl` buttons (`12 px` outer / `4 px` padding / `8 px` inner).
- **Viewport-Adaptive Pagination & Live Sidebar Speed Card:** Queue, category, detail, and Link Grabber views paginate dynamically to match screen height with square `32×32` transparent pagination buttons, cleaner `SearchField` (removed `Ctrl+K` hint), borderless color-coded file type icon tiles and category text badges, live `MiniSpeedChart` inside the sidebar `Speed & Storage` card, single-line timestamps, green `Completed` integrity pills, and consistent container padding.
- **YouTube Floating Download Button Fix:** Overlay-resilient `pointermove` hit-testing, `position: fixed` anchor with fullscreen support, blocked click propagation into YouTube's player, home feed card URL / `/embed/` normalization, and real native-messaging response checking with error/retry state.

---

### 20. Full Accent-Color Coverage Across Mini Window & All Views (`v1.5.1`)

- **Mini Window Accent Propagation & Live Sync:** Added an accent `Badge` variant (`bg-dd-primary/12 text-dd-primary`), updated the `Downloading` badge, `Save As` / `Save to` folder icons, active segment `Receiving` status label, and `Pause` button to follow `--dd-primary`, and synced theme/accent changes live across `main` and `mini` windows via `storage` events and Tauri IPC events.
- **Consistent Active Highlights Across All Views:** Switched `Downloading` queue badges (`DownloadQueueTable`), active segment `Receiving` badges (`DownloadDetailPage`), the `Pause Transfer` button, selected `Detail Files` list rows (soft accent tint + left indicator bar), and remaining folder icons (`GrabberPage`, `AddNewDownloadDialog`, `GalleryPage`) from hardcoded neutral tones to `--dd-primary`.
- **Refreshed Mini Window Screenshots:** Updated `mini-window-detected.png`, `mini-window-segments.png` (with 32 active segments), and `mini-window-completed.png` along with key main-window views to match v1.5.1.

---

### 21. Detail Files Selection & Scrollbar Spacing Polish (`v1.5.2`)

- **Cleaner Selected Row in `Detail Files`:** Removed the left accent stripe (`border-l-0`) and bottom hairline (`border-b-0`) on selected items so active rows display a clean soft accent tint with no heavy edge borders.
- **Padded Scrollbar Track:** Moved `scrollbar-width: thin` into a `@supports not selector(::-webkit-scrollbar)` fallback so WebView2/Chromium applies custom scrollbar padding (`14 px` track with `4 px` transparent thumb inset and `6 px` top/bottom track margin), keeping scrollbars comfortably clear of the rounded sheet edge.

---

### 22. Instant Completed Mini Window Height Sync (`v1.5.3`)

- **No More Delayed Height Resize on Completion:** Removed the premature retry lockout during rapid `Progress -> Completed` resize animations (`60 ms` / `210 ms` / `420 ms` settle passes + `50 ms` debounced resize with cap `8`), re-triggered height sync immediately on `opening` / visibility changes, and expanded `useEffect` dependencies (`filename`, `savePath`, `completedAt`, `integrityStatus`).
- **Live Main-Thread Size Verification & Single Opening Signal:** Moved `scale_factor()` / `inner_size()` checks inside `run_on_main_thread` in `resize_mini_window_to_content_height` so queued resizes never read stale IPC-thread dimensions, and suppressed the duplicate `"opening"` emit at the end of `spawn_resize_animation`.

---

### 23. 32 New Accessible Accent Color Palettes (`v1.5.4`)

- **39 Curated Accent Presets:** Added 32 new WCAG AA (`>= 4.5:1`) verified palettes alongside the original 7 (`Navy`, `Sapphire`, `Azure`, `Cerulean`, `Sky`, `Cyan`, `Lagoon`, `Jade`, `Mint`, `Pine`, `Forest`, `Sage`, `Olive`, `Moss`, `Ochre`, `Gold`, `Copper`, `Terracotta`, `Rust`, `Crimson`, `Ruby`, `Coral`, `Cherry`, `Magenta`, `Blush`, `Plum`, `Berry`, `Violet`, `Amethyst`, `Slate`, `Espresso`, and `Bronze`) with full Light and Dark mode tokens injected from a single source of truth in `src/app/theme.ts`.
- **Full-Width Responsive Palette Grid:** Replaced the wrapping swatch strip in **Settings → General** with a uniform responsive grid (`32 px` row height, aligned circular color dots, contrast-matched checkmarks, and a subtle active palette counter).
- **YouTube Extension Reliability & Error Diagnostics:** Fixed detached `<ytd-video-preview>` home-feed URL resolution with cached `activeTarget`, increased the message timeout to `12 s` for cold auto-launch / `yt-dlp` probing, forwarded `sender.tab.incognito` cookie stores and exact `sender.url` referers, protected accepted downloads from post-accept badge/storage failures, retried transient pipe errors, and surfaced real host errors / `"Reload tab"` guidance instead of a generic `"Failed"` label.

---

### 24. Resilient Mid-Stream Retry & Progress-Aware Resume (`v1.5.5`)

- **Fixed `io error: error decoding response body` Failures:** Updated `classify_reqwest_error` in `crates/engine/src/probe.rs` to treat `reqwest 0.13`'s `Kind::Decode` body-stream errors (premature EOF, TCP resets, HTTP/2 `RST_STREAM`, proxy disconnects, and `read_timeout`) as retryable while preserving the full `source()` error chain and keeping TLS certificate errors fatal.
- **Progress-Aware Segment Resume:** Replaced the fixed 5-total-retry limit per segment with a progress-aware retry loop in `crates/engine/src/manager.rs` that resets consecutive failure counts whenever bytes advance (up to `256` reconnects per segment with jittered backoff), allowing large multi-segment downloads to finish cleanly even when servers or proxies cut connections repeatedly.
- **Non-Resumable Safety & Version Test Fix:** Trigger `RestartFromZero` whenever a server responds `200 OK` at `current_offset > 0`, and replaced the hardcoded `"1.4.1"` assertion in `engine_info_reports_workspace_version` with `env!("CARGO_PKG_VERSION")`.

---

### 25. Accent-Synced DropDock Mark & 40 Object-Icon Accent Palettes (`v1.5.6`)

- **Accent-Synced DropDock Logo:** Updated `DropDockMark` in `src/ui/Logo.tsx` so the outer frame, downward chevron, and dock tray all use `var(--dd-primary)` across the title bar, mini window, About Application card, and empty/error states. Tinted the About Application logo badge with `bg-dd-accent-soft border-dd-accent-border`.
- **40th Accent Color (`Steel` / `Baja`):** Added a balanced WCAG AA palette (`#365975` light / `#84b3d6` dark) to `src/app/theme.ts` and locales, completing a symmetric **5 × 8** grid in Settings.
- **40 Unique Object-Matched Accent Icons:** Added `src/features/settings/accentIcons.ts` mapping each of the 40 accents to its own matching `material-symbols` icon tinted in that accent color (e.g., `Forest` → trees, `Pine` → conifer tree, `Sky` → cloud, `Emerald` → diamond, `Gold` → crown, `Espresso` → coffee cup, `Steel` → tool), keeping the left icon visible on the selected swatch with a subtle check mark on the right.

---

### 26. P0–P3 Engine, Streaming, AI Models, LocalSend v2, 10 Languages & Headless Docker (`v1.6.0`)

- **Resilient HTTP Engine (`P0`):** Added per-host `HostLimits` concurrency learning (`crates/engine/src/host_limits.rs`) and `detect_early_body_poison()` rejecting mislabeled `200`/`206` limit/HTML/error bodies before writing bytes.
- **Bundled CLI & 12-Tool MCP Server (`P0`):** Bundled `dropdock-cli.exe` into release installers, fixed DB path alignment (`dropdock.db`), expanded `crates/engine/src/mcp.rs` from 7 to **12 tools**, and added the dedicated **Settings -> MCP & CLI** tab.
- **Native Rust HLS/DASH, Named Queues, HTML Drop & Software Rendering (`P1`):** Added native `.m3u8` (AES-128-CBC + PKCS7) and `.mpd` downloader (`crates/engine/src/streaming.rs`), `--software-rendering` WebView2 fallback, modularized `manager.rs` (`retry`, `checkpoint`, `worker`, `queue`), SQLite v4 named queues, multi-link HTML drag-and-drop, `.txt` URL export, `bench_server`, and Windows portable `.zip` packaging.
- **Hugging Face, SponsorBlock, Convert/Make Smaller, Digest/NTLM, BEP 19 & LocalSend v2 (`P2`):** Added Hugging Face GGUF search/inspection/queueing (`crates/engine/src/huggingface.rs`, LM Studio auto-detect, mirror & gated token), SponsorBlock + chapter embedding + FFmpeg **Convert** & **Make Smaller** target-MB tools & dialogs, HTTP **Digest** & **NTLM** challenge-response auth (`crates/engine/src/http_auth.rs`), BitTorrent **BEP 19 Web Seeds**, and **LocalSend v2** discovery/upload/receive routes (`/api/localsend/v2/*`).
- **Cross-Platform OS Layer, Webhooks, OpenAPI 3.1, Docker, 10 Locales (incl. RTL) & Virtualized List (`P3`):** Added Linux/macOS power & POSIX cache key support, HMAC-SHA256 webhooks (`crates/engine/src/webhooks.rs`), `GET /api/v1/openapi.json` (`crates/engine/src/openapi.rs`), headless `Dockerfile` + `docker-compose.yml`, **10 UI languages** (EN, ID, ES, DE, FR, PT-BR, RU, JA, ZH-CN, and Arabic **RTL**), and a **Virtualized downloads list** toggle in Settings.
- **UI Refinements:** Replaced the 9-dot Applications icon with `install-desktop-outline`, removed the developer UI Gallery route/tab, and fixed single-line layout for the Remote & JSON-RPC Server row.

---

## Architecture & Technology Stack

| Layer | Technologies & Responsibility |
| :--- | :--- |
| **Core Engine (`crates/engine`)** | Rust 2024, Tokio (`rt-multi-thread`), Reqwest (`native-tls`, `http2`, `socks`), `librqbit` (BitTorrent), `rusqlite` (bundled SQLite WAL + `rusqlite_migration`), `backon`, `zip`, `sha2`, `sha1`, `md-5`, `crc32fast`, `regex`, `trash`, Win32 (`Power`, `WASAPI`, `Shutdown`, `Registry`, `Zone.Identifier`) |
| **Desktop Shell (`src-tauri`)** | Tauri 2 (`wry`, `tray-icon`, `image-png`), `tauri-specta` + `specta-typescript`, `tauri-plugin-updater` (Ed25519), `tauri-plugin-notification`, `tauri-plugin-autostart`, `tauri-plugin-dialog`, `tauri-plugin-single-instance`, `winreg`, `windows`, `tracing-appender` |
| **Frontend (`src/`)** | React 19, TypeScript (strict + `noUncheckedIndexedAccess`), Tailwind CSS v4, React Aria Components, Zustand 5, Wouter (`useHashLocation`), `@number-flow/react`, `i18next` + `react-i18next`, `fuse.js`, `motion` (`LazyMotion`), Vite 8, `Instrument Sans` & `Spline Sans Mono` |
| **Browser Companion (`extension/`)** | Manifest V3 TypeScript extension built via Vite/esbuild targeting Chromium (`dropdock-chromium.zip`, `dropdock-chrome-store.zip`) & Mozilla Firefox (`dropdock@dropdock.app.xpi`) |

---

## Installation & Quick Start

### End Users (Windows 10/11 x64)
1. Download **`DropDock_1.6.0_x64-setup.exe`** (or **`DropDock_1.6.0_windows-x64-portable.zip`**) from **[GitHub Releases](https://github.com/zypherianastrid/DropDock/releases)**.
2. Run the NSIS installer (automatically registers the local Native Messaging manifest entries).
3. Launch **DropDock**, open **Settings -> Extensions** to connect Chrome, Edge, or Firefox in seconds.

### Developers (Build from Source)

**Prerequisites:** Rust (`stable`), Node.js `20+`, `pnpm`, and Visual Studio C++ Build Tools (MSVC).

```bat
pnpm install
scripts\dev.bat
```

Build browser extensions and local Windows x64 NSIS installer (`thin LTO`, fast iteration):

```bat
scripts\build-installer.bat
```

Build size-optimized production NSIS installer (`fat LTO`):

```bat
scripts\build-final.bat
```

Clean accumulated Rust/Tauri build artifacts (`target/`), caches, or global Cargo/pnpm stores interactively or via CLI flags:

```bat
clean.bat                 :: Interactive menu with disk usage report
clean.bat --standard      :: Remove target/, src-tauri/gen/, and build caches
clean.bat --quick         :: Remove incremental/Vite/test caches only
```

Run verification suites:

```bat
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
pnpm lint
pnpm typecheck
pnpm test
```

See [docs/DEV-SETUP.md](docs/DEV-SETUP.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), and [docs/RELEASE.md](docs/RELEASE.md) for engineering details.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + K` or `/` | Focus search bar |
| `Ctrl + N` | Open Add New Download dialog |
| `Ctrl + ,` | Open Settings |
| `Alt + 1` .. `Alt + 5` | Switch between All / Active / Paused / Completed / Scheduled views |
| `Space` | Pause or resume selected downloads |
| `Enter` | Open Download Detail view for focused row |
| `Delete` | Remove / recycle selected downloads |
| `Escape` | Clear search / close active dialog / clear selection |
