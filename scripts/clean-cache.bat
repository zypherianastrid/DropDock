@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0\.."

echo [DropDock] Cleaning caches...
where cargo-sweep >nul 2>&1
if not errorlevel 1 (
  echo Running cargo sweep --time 14...
  cargo sweep --time 14
) else (
  echo cargo-sweep not installed; skipping age-based sweep.
)

if exist "target\debug\incremental" (
  echo Removing target\debug\incremental...
  rmdir /s /q "target\debug\incremental"
)

if exist "node_modules\.vite" (
  echo Removing node_modules\.vite...
  rmdir /s /q "node_modules\.vite"
)

echo Pruning pnpm store...
call pnpm store prune

echo [DropDock] Cache cleanup complete.
call "%~dp0\disk-report.bat"
exit /b 0
