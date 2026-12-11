# Mini Window Enter Action & Speed-Monitor Destination Bar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add an Enter icon button ("Show DropDock") to the left of the Pause/Resume and Completed primary action buttons in the Mini Window, and add a 3-control destination rail (`Save to` button | `Browse` icon button | `Category` selector) directly below the Speed Monitor card in `MiniProgressView` with live backend persistence.

**Architecture:** The engine stores `category` and `save_path` in SQLite while HTTP transfers stream into `temp_path` (`.dropdock.part`). Adding an atomic `update_download_destination` path command (plus syncing `category`/`save_path` from DB before `finalize_and_verify` and pause/fail upserts) allows changing destination folder and category while a download is active or paused without interrupting streams. The Tauri `open_download_in_main` command restores the main window, navigates to `/downloads/:id`, and smoothly hides the mini window.

**Tech Stack:** Rust (`engine`, `tauri`, `specta`), React 19, `react-aria-components`, Tailwind CSS v4 (strict 4px spacing grid), Vitest + Testing Library, Playwright + Python (`check_syntax.py`).

---

### Task 1: Engine Live Destination Update (`update_download_destination`)

**Files:**
- Modify: `crates/engine/src/db/store.rs`
- Modify: `crates/engine/src/manager.rs`

- [ ] **Step 1 (RED): Write failing unit test `update_download_destination_updates_category_and_save_path_without_resetting_progress`** in `crates/engine/src/manager.rs` tests calling `engine.update_download_destination(&item.id, Category::Media, new_dir)`.
- [ ] **Step 2: Verify failure** with `cargo test -p engine update_download_destination`.
- [ ] **Step 3 (GREEN): Implement DB write command + manager method + `sync_destination_from_db`** in `store.rs` and `manager.rs`.
- [ ] **Step 4: Run `cargo test -p engine`** and confirm pass.

### Task 2: Tauri IPC Commands, Specta Bindings, & Main Navigation

**Files:**
- Modify: `src-tauri/src/ipc.rs`
- Modify: `src-tauri/src/mini_window.rs` (helper `refresh_open_mini_window_item` + `Progress` height `564.0`)
- Regenerate: `src/lib/bindings.ts`
- Modify: `src/lib/ipc.ts`
- Modify: `src/stores/appStore.ts`
- Modify: `src/app/App.tsx`

- [ ] **Step 1: Implement `update_download_destination` and `open_download_in_main`** in `src-tauri/src/ipc.rs` and register in `build_specta_builder()`.
- [ ] **Step 2: Regenerate TypeScript bindings** via `cargo test --manifest-path src-tauri/Cargo.toml --lib export_typescript_bindings_succeeds`.
- [ ] **Step 3: Wire `ipcUpdateDownloadDestination`, `ipcOpenDownloadInMain`, `appStore`, and `dropdock://open-download` listener in `App.tsx`**.

### Task 3: UI Components, Icons, Locales, Mini Window Layout, & Verification

**Files:**
- Modify: `src/ui/Icons.tsx`, `src/ui/index.ts`, `src/ui/Select.tsx`
- Modify: `src/locales/en-US.json`, `src/locales/id-ID.json`
- Modify: `src/features/mini/MiniWindowPage.tsx`
- Modify: `src/features/mini/MiniWindowPage.test.tsx`
- Modify: `tests/verify_mini_window_transition.py`

- [ ] **Step 1 (RED): Add failing Vitest tests** in `src/features/mini/MiniWindowPage.test.tsx` asserting:
  1. `MiniProgressView` renders `Save to`, `Browse`, and `Category` selector directly below Speed Monitor (`data-testid="mini-destination-bar"` after `[data-testid="mini-speed-monitor"]`), and changing Category triggers destination update.
  2. Enter icon button (`aria-label="Show DropDock"` / `data-testid="mini-enter-main-btn"`) renders immediately to the left of Pause/Resume in `MiniProgressView` AND to the left of Completed actions in `MiniCompletedView`.
- [ ] **Step 2: Run `pnpm vitest run src/features/mini/MiniWindowPage.test.tsx`** and verify RED failure.
- [ ] **Step 3 (GREEN): Add `IconKeyboardReturn`, `Select size="sm"`, locale keys, and update `MiniWindowPage.tsx`** following Unslop (4px grid, no emojis, `pointer-events`, explicit `transition-[...]`, `tabular-nums`).
- [ ] **Step 4: Run `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`, `cargo clippy`, `cargo test`, `check_syntax.py`, and Playwright `tests/verify_mini_window_transition.py`**, adjusting `MiniWindowMode::Progress` height in `mini_window.rs` & Playwright viewport to exact `idealWindowHeight` if needed, then visually inspect screenshot.
