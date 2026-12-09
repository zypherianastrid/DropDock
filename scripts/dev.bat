@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0\.."

echo [DropDock] Checking toolchain prerequisites...
where rustc >nul 2>&1 || (echo ERROR: rustc not found in PATH & exit /b 1)
where cargo >nul 2>&1 || (echo ERROR: cargo not found in PATH & exit /b 1)
where node >nul 2>&1 || (echo ERROR: node not found in PATH & exit /b 1)
where pnpm >nul 2>&1 || (echo ERROR: pnpm not found in PATH & exit /b 1)

if not exist "node_modules" (
  echo [DropDock] Installing frontend dependencies...
  call pnpm install || exit /b 1
)

echo [DropDock] Starting Tauri development server...
call pnpm tauri dev
exit /b %errorlevel%
