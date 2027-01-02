@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0\.."

echo [DropDock] Running final release NSIS x64 build (fat LTO, single codegen-unit, lzma)...
set CARGO_PROFILE_RELEASE_LTO=fat
set CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1

if not defined TAURI_SIGNING_PRIVATE_KEY (
  if exist "%USERPROFILE%\.tauri\dropdock.key" (
    set "TAURI_SIGNING_PRIVATE_KEY=%USERPROFILE%\.tauri\dropdock.key"
  )
)

echo [DropDock] Building dropdock-cli companion binary...
call cargo build --release -p dropdock-cli
if errorlevel 1 (
  echo ERROR: dropdock-cli release build failed.
  exit /b 1
)

call pnpm tauri build --config src-tauri/tauri.release.conf.json
if errorlevel 1 (
  echo ERROR: Final release build failed.
  exit /b 1
)

if defined TAURI_SIGNING_PRIVATE_KEY (
  call node scripts/generate-latest-json.mjs
)

echo.
echo [DropDock] Final build artifacts:
for %%f in ("target\release\bundle\nsis\*.exe") do (
  echo Installer: %%~ff - %%~zf bytes
)
if exist "target\release\dropdock.exe" (
  for %%f in ("target\release\dropdock.exe") do (
    echo Executable: %%~ff - %%~zf bytes
  )
)
exit /b 0
