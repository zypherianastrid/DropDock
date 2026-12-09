# DropDock Development Setup & Build Optimization

## Prerequisites (Windows 10 1809+ / Windows 11 x64)

- **Rust**: Managed via `rust-toolchain.toml` (`stable`, `x86_64-pc-windows-msvc`, `minimal` profile, `clippy` + `rustfmt`).
- **Linker**: Configured in `.cargo/config.toml` to use `rust-lld.exe` for faster MSVC linking.
- **Node.js & pnpm**: Node 22+ and `pnpm` (uses hard-linked global store to minimize disk duplication).
- **WebView2 Runtime**: Pre-installed on Windows 11; NSIS installer uses `embedBootstrapper` so Windows 10 machines without WebView2 fetch only the lightweight runtime if missing.

## Build Speed & Disk Space Practices

1. **Workspace Split**:
   - `crates/engine`: pure Rust download engine with zero Tauri dependency (`cargo test -p engine` runs independently without rebuilding Tauri).
   - `src-tauri`: thin Tauri 2 shell, IPC bindings, window management, and Windows integration.
2. **Cargo Profiles** (`Cargo.toml`):
   - `dev`: `debug = "line-tables-only"` (much smaller `.pdb` files), dependencies compiled at `opt-level = 2` with `debug = false`.
   - `release`: `opt-level = "s"`, `lto = "thin"`, `codegen-units = 16`, `panic = "abort"`, `strip = true`.
   - Final release (`scripts\build-final.bat`): overrides `CARGO_PROFILE_RELEASE_LTO=fat` and `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` for minimum `.exe` and NSIS installer size.
3. **Optional Speed & Cache Tools**:
   - **Dev Drive (ReFS)** or **Microsoft Defender Exclusions**: Add `target\`, `node_modules\`, `%USERPROFILE%\.cargo\`, and `%LOCALAPPDATA%\pnpm\store\` to Defender exclusions or place the workspace on a Windows Dev Drive to dramatically cut Windows I/O overhead during compiles.
   - **sccache** (optional): `cargo install sccache` and set `RUSTC_WRAPPER=sccache` + `SCCACHE_CACHE_SIZE=5G`.
   - **cargo-sweep** (optional): `cargo install cargo-sweep` to prune stale build artifacts via `scripts\clean-cache.bat`.
4. **Shared `target-dir`** (optional): Uncomment `target-dir` in `.cargo/config.toml` if you maintain multiple Rust repositories.

## Common Commands

- Start dev desktop app: `scripts\dev.bat` (or `pnpm tauri dev`)
- Fast local x64 NSIS installer: `scripts\build-installer.bat`
- Final size-optimized NSIS installer: `scripts\build-final.bat`
- Check disk usage: `scripts\disk-report.bat`
- Clean incremental/cache artifacts: `scripts\clean-cache.bat`
- Quality gates:
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo fmt --check`
  - `cargo test`
  - `pnpm typecheck`
  - `pnpm lint`
  - `pnpm test`
  - `pnpm knip`
