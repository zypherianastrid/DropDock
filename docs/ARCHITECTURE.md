# DropDock Architecture

## 1. Cargo Workspace Split

DropDock separates pure download/domain logic from desktop shell concerns for fast incremental builds and isolated testing:

```
crates/engine/          Pure Rust engine library (no Tauri dependency)
src-tauri/              Thin Tauri 2 host: typed IPC, tray, windows, native host
src/                    React 19 + TypeScript UI
extension/              Shared MV3 TypeScript extension (Chromium/Edge & Firefox)
```

## 2. Core Engine (`crates/engine`)

- **Database (`db.rs`)**: SQLite (`rusqlite` bundled, WAL mode) storing `libraries`, `downloads`, `segments`, `rules`, `settings`, and `history`. Crash recovery on startup moves interrupted active transfers safely back to `paused`.
- **Transfer Coordinator (`manager.rs`, `probe.rs`, `segment.rs`, `writer.rs`, `limiter.rs`)**:
  - `HEAD` / `GET Range: bytes=0-0` metadata probing with Windows `native-tls` (Schannel) and `Accept-Encoding: identity`.
  - Positional async file writer with preallocation and dynamic segment splitting when fast segments finish before slow ones.
  - Hierarchical token-bucket rate limiter supporting live global/per-download updates and microphone-triggered adaptive throttling.
- **Routing & Integrity (`routing.rs`, `integrity.rs`, `motw.rs`, `filename.rs`)**:
  - Priority rule engine resolving target category + directory, safe Windows filename sanitization (including reserved names like `CON`/`NUL`), `Zone.Identifier` ADS tagging, and streaming hash / ZIP CRC verification.
- **Scheduler & Power (`scheduler.rs`, `power.rs`, `storage.rs`)**:
  - Wall-clock scheduler checking windows across system sleep/DST, AC/battery power checks, safe `trash`/Recycle Bin deletion, and protected temp-cache cleanup.

## 3. Desktop Shell & IPC (`src-tauri`)

- **Typed Contract (`ipc.rs`, `src/lib/bindings.ts`)**: `tauri-specta` generates strict TypeScript types and IPC bindings from Rust commands. Progress updates stream at ~4 Hz via a Tauri `Channel` rather than per-chunk events.
- **Single-Binary Multi-Mode (`main.rs`, `lib.rs`, `native_messaging.rs`)**:
  - Normal GUI mode (or `--minimized` for Windows autostart / background wake).
  - `--native-messaging` (or browser-supplied extension origin arg) executes headless 4-byte LE stdio framing over a per-user Windows Named Pipe (`reject_remote_clients(true)` + random token) without initializing WebView2.
  - Secondary Mini Window (`#/mini`) is created on demand and destroyed upon dismissal to keep idle memory near zero.
- **System Integration (`tray.rs`, `sound.rs`, `updater.rs`, `logging.rs`)**:
  - Tray icon with dynamic menu, live speed tooltip, Windows taskbar progress bar, synthesized in-memory PCM WAV completion chime (`PlaySoundW`), toast notifications, rolling size-capped logs, and Ed25519 updater.

## 4. Frontend (`src/`)

- **UI Primitives (`src/ui/`)**: All interactive widgets are custom React Aria Components styled with Tailwind CSS v4 tokens (`src/index.css`) and `motion` (`LazyMotion`). Enforced cleanly by `scripts/check-ui-primitives.mjs`.
- **State & Views (`src/stores/appStore.ts`, `src/features/`)**: Narrow Zustand selectors subscribe to live engine snapshots, keeping Virtualized DataTables smooth past 5,000 rows.
