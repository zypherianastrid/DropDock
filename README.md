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

## What is DropDock?

**DropDock** is an open-source, high-speed desktop download manager for 64-bit Windows (`x86_64`). Instead of relying on legacy Win32 toolkits, Electron memory bloat, or proprietary nagware, DropDock pairs a pure **Rust** asynchronous transfer engine (`tokio` + `reqwest` + `librqbit` + `rusqlite`) with a crisp **Tauri 2 + React 19** workspace modeled around utilitarian Swiss typography.

From single installers and 4K media streams to batch wildcard sequences, expired-link recovery, and multi-file BitTorrent magnets, DropDock captures, routes, verifies, and organizes every transfer automatically in one local-first SQLite WAL database.

---

## Why DropDock vs. Alternatives

| Capability | **DropDock** | Internet Download Manager (IDM) | Free Download Manager (FDM) | JDownloader 2 | Motrix |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **Native Rust + Tauri 2 (~8 MB Installer)** | ✅ Yes | ❌ Legacy MFC | ❌ C++ / Qt | ❌ Heavy JVM | ❌ Heavy Electron |
| **Multi-Segment HTTP (`1–32` threads + range stealing)** | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | ⚠️ Static aria2 |
| **Integrated BitTorrent / Magnet File Checklist** | ✅ Built-in (`librqbit`) | ❌ No Torrent Support | ✅ Yes | ❌ No | ✅ Via aria2 |
| **Call / Microphone Adaptive Throttling (WASAPI)** | ✅ Automatic | ❌ No | ❌ No | ❌ No | ❌ No |
| **Rule-Based Auto-Routing (`ext`, `domain`, `regex`, `MIME`, `size`)** | ✅ Priority Engine + JSON | ⚠️ Extension Only | ⚠️ Basic Folder | ⚠️ Packagizer | ❌ No |
| **Multi-Hash (`SHA-256/1`, `MD5`, `CRC32`) & Safe ZIP Test** | ✅ Built-in | ❌ No | ❌ No | ⚠️ CRC Basic | ❌ No |
| **Post-Download Auto-Extract (Zip-Slip Guard) & Defender Scan** | ✅ Built-in | ❌ No | ❌ No | ✅ Unpack Only | ❌ No |
| **NTFS `Zone.Identifier` (Mark-of-the-Web) & Expired URL Refresh** | ✅ Built-in | ✅ Yes | ⚠️ Partial | ❌ No | ❌ No |
| **Floating Mini Window with Live Scrollable 32-Segment Monitor** | ✅ Yes (Tray 2× Click) | ⚠️ Basic Window | ❌ No | ❌ No | ❌ No |
| **Licensing & Privacy** | ✅ 100% Free & Local-First | ❌ Paid License / Nags | ⚠️ Closed Core | ⚠️ Adware Installer | ✅ Open Source |

### Key Advantages Highlighted

1. **Zero-Overhead Rust Transfer Engine**: Up to `32` concurrent HTTP Range threads per file and `128` global connections using positional preallocated disk writes (`PositionalWriter`), `If-Range` / `ETag` safety guards, dynamic slow-segment stealing, and exponential backoff retries.
2. **Real BitTorrent + HTTP Unified Queue**: Probe magnet URIs or `.torrent` files, pick individual files before starting, throttle seeding speeds, and track live peer/seeder counts alongside standard HTTP transfers.
3. **Call-Friendly Adaptive Bandwidth**: Detects active Windows microphone usage (`WASAPI`) and automatically steps down transfer throughput during calls so voice quality never drops.
4. **Smart Mini Window & Tray Ergonomics**: Auto-surfaces centered during capture/transfer, tracks up to 32 live segments inside a compact 6-row scrollable inspector, plays an optional synthesized WAV chime upon completion, and reopens anytime via **double-click on the Windows system tray icon**.
5. **End-to-End File Hygiene**: Automatically enforces Windows `Zone.Identifier` tags, verifies checksums & ZIP CRC headers without extraction, optionally runs Microsoft Defender scans, and sorts files into rules-matched folders with clean 1-word categories.
6. **Zero Bloat, Native Privacy**: No accounts, no analytics telemetry, no bundleware installers, and cryptographically signed updates (`Ed25519`).

---

## Screenshots

### Active Transfers, Smooth Speed Graph & Live Connections (`32 / 32`)
![DropDock Active Transfers Light](docs/screenshots/active-transfers-light.png)

### Floating Mini Window with Scrollable Segment Connections
<p align="center">
  <img src="docs/screenshots/mini-window-segments.png" width="440" alt="DropDock Mini Window 6 Visible Segments" />
</p>

### Completed Library & Detail Files Inspector (Light & Dark Mode)
![DropDock Completed Queue Light](docs/screenshots/completed-queue-light.png)

![DropDock Detail Files Dark](docs/screenshots/detail-files-dark.png)

### Native BitTorrent Peer Telemetry & Selective File Checklist
![DropDock Torrent Checklist Dark](docs/screenshots/torrent-detail-dark.png)

### Settings, About DropDock, Language Switcher & Browser Extensions
![DropDock Settings General Light](docs/screenshots/settings-general-light.png)

![DropDock Settings About Light](docs/screenshots/settings-about-light.png)

![DropDock Browser Extensions Dark](docs/screenshots/settings-extensions-dark.png)

---

## Technology Stack Details

| Layer | Technologies Used |
| :--- | :--- |
| **Download Core (`crates/engine`)** | Rust, Tokio (`rt-multi-thread`), Reqwest (`native-tls`, `http2`, `socks`), `librqbit`, `rusqlite` (SQLite WAL), `zip`, `sha2`, `sha1`, `md-5`, `crc32fast`, Windows Win32 (`Power`, `WASAPI`, `Registry`, `MOTW`) |
| **Desktop Host (`src-tauri`)** | Tauri 2, `tauri-specta` (type-safe IPC), `tauri-plugin-updater` (Ed25519), `tauri-plugin-notification`, `tauri-plugin-autostart`, System Tray & Named Pipe `--native-messaging` host |
| **Frontend (`src`)** | React 19, TypeScript (strict), Tailwind CSS v4, React Aria Components, Zustand 5, Wouter, i18next (`en-US` default & `id-ID`), Vite 8, `Instrument Sans` & `Spline Sans Mono` |
| **Browser Companion (`extension`)** | Manifest V3 extension supporting Chrome, Microsoft Edge, Firefox, Brave, and Chromium browsers via Windows Native Messaging |

---

## Installation & Quick Start

### End Users (Windows 10/11 x64)
Download the latest installer (`DropDock_1.0.0_x64-setup.exe`) from **[GitHub Releases](https://github.com/zypherianastrid/DropDock/releases)**.

### Developers (Build from Source)

**Prerequisites:** Rust (`stable`), Node.js `20+`, `pnpm`, and Visual Studio C++ Build Tools.

```bat
pnpm install
scripts\dev.bat
```

Build the Windows x64 NSIS installer locally:

```bat
scripts\build-installer.bat
```

Output installer path: `target\release\bundle\nsis\DropDock_1.0.0_x64-setup.exe`.

See [docs/DEV-SETUP.md](docs/DEV-SETUP.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), and [docs/RELEASE.md](docs/RELEASE.md) for engineering details.
