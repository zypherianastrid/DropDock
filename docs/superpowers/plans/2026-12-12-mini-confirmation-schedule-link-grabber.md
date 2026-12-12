# Mini Confirmation Default, Schedule Clock, Remember Checkbox, & Link Grabber Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Ensure captured downloads show confirmation first (`AskEachTime` default + SQLite migration), replace the Mini Window Detected toggle with a `"Remember this path"` checkbox + compact Clock schedule button (`MiniDetectedView` & `MiniProgressView`), and build an IDM-style **Link Grabber** workspace in DropDock's main UI.

**Architecture:**
1. **Capture Confirmation & Schedule Semantics (`crates/engine`, `src-tauri`):**
   - Set `DefaultDownloadBehavior::AskEachTime` as the default in `AppSettings::default()`, frontend `INITIAL_SETTINGS`, and `PREVIEW_DEFAULT_SETTINGS`, plus a one-shot SQLite settings migration (`settings_ask_confirm_migrated_v1`) updating untouched existing `startImmediately` rows without overriding future user changes.
   - Add `schedule_download(id)` on `DownloadManager` + `scheduler::next_window_start_ms` so clicking the Clock button in either `Detected` or `Progress` mode places the download cleanly into `DownloadStatus::Scheduled` (computing next window start if clicked inside an active schedule window so it stays in `/scheduled`).
   - Support `"Remember this path"` cleanly for both extensioned and extensionless files (`remember_path_rule`: `.ext` rule when extension exists, domain host rule otherwise).
2. **HTML Link Grabber (`crates/engine/src/grabber.rs`, `src-tauri/src/ipc.rs`):**
   - Crawl a target URL (`depth = 1 | 2`, bounded same-origin subpage limit `<= 16`, response byte limit `<= 4 MB`), extract `<a href>`, `<img src>`, `<video src|poster>`, `<audio src>`, `<source src>`, decode HTML entities, resolve `<base href>` + relative paths, classify categories, deduplicate, and tag `isDirectFile`.
3. **Frontend UI (`MiniWindowPage.tsx`, `GrabberPage.tsx`, `ShellLayout.tsx`, `DownloadsPage.tsx`, `App.tsx`):**
   - `MiniDetectedView`: replace `<Switch>` with `<Checkbox>` `"Remember this path"`, keep `Browse`, and provide compact `h-8 w-9` Clock icon button (`data-testid="mini-schedule-btn"`) beside `Start Download`.
   - `MiniProgressView`: add compact `h-8 w-9` Clock icon button (`data-testid="mini-schedule-btn"`) to footer (`Cancel · Speed · Clock`) moving the active transfer to `/scheduled`.
   - `GrabberPage.tsx` (`/grabber`): reachable from sidebar + main toolbar `"Link Grabber"` button, featuring URL + depth scan bar, category & search filters, accessible Select-All (`indeterminate` supported) + per-row `<Checkbox>`, Save To folder selector, and **Download Selected** / **Schedule Selected**.

---

### Task 1: Engine Defaults, Scheduler Next-Window, `schedule_download`, & Remember Fallback
- Modify: `crates/engine/src/settings.rs`, `crates/engine/src/db/store.rs`, `crates/engine/src/scheduler.rs`, `crates/engine/src/manager.rs`, `crates/engine/src/clipboard.rs`
- RED tests -> implement -> GREEN with `cargo test -p engine`

### Task 2: Engine HTML Link Grabber (`crates/engine/src/grabber.rs`)
- Create: `crates/engine/src/grabber.rs`
- Modify: `crates/engine/src/lib.rs`, `crates/engine/src/db/store.rs` (write/status command if needed)
- RED tests (HTML entity decoding, `<base href>`, category tagging, deduplication, live `axum` depth-1 & depth-2 crawl) -> implement -> GREEN with `cargo test -p engine`

### Task 3: Tauri IPC, Specta Bindings, Frontend IPC & Zustand Store
- Modify: `src-tauri/src/ipc.rs`, `src/lib/ipc.ts`, `src/stores/appStore.ts`, `src/app/App.tsx`
- Regenerate `src/lib/bindings.ts` via `export_typescript_bindings_succeeds`
- Run `cargo test --manifest-path src-tauri/Cargo.toml --lib`

### Task 4: Mini Window Confirmation Checkbox & Clock Schedule UI
- Modify: `src/locales/en-US.json`, `src/locales/id-ID.json`, `src/features/mini/MiniWindowPage.tsx`, `src/features/mini/MiniWindowPage.test.tsx`
- RED tests -> implement -> GREEN `vitest`

### Task 5: Link Grabber Page, Navigation, & Full Verification
- Create: `src/features/grabber/GrabberPage.tsx`, `src/features/grabber/GrabberPage.test.tsx`
- Modify: `src/app/ShellLayout.tsx`, `src/features/downloads/DownloadsPage.tsx`, `src/app/App.tsx`, `src/locales/en-US.json`, `src/locales/id-ID.json`, `tests/verify_mini_window_transition.py`
- RED tests -> implement -> run `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`, `cargo clippy`, `cargo test`, `check_syntax.py`, Playwright E2E, visual screenshot inspection.
