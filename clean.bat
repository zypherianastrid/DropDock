@echo off
setlocal EnableExtensions EnableDelayedExpansion

:: ============================================================================
:: DropDock Cleaner (React + TypeScript + Tauri + Rust)
:: Safely cleans Rust/Tauri build artifacts, caches, and dependencies.
:: ============================================================================

set "SCRIPT_DIR=%~dp0"
if "%SCRIPT_DIR:~-1%"=="\" set "SCRIPT_DIR=%SCRIPT_DIR:~0,-1%"

set "PROJECT_ROOT=%SCRIPT_DIR%"
set "MODE="
set "DRY_RUN=0"
set "AUTO_YES=0"
set "INTERACTIVE=0"
set "HAD_ERROR=0"

:: --- Parse CLI Arguments ---
:parse_args
if "%~1"=="" goto :args_done
set "ARG=%~1"
if /i "%ARG%"=="--help" goto :show_help
if /i "%ARG%"=="-h" goto :show_help
if /i "%ARG%"=="/?" goto :show_help
if /i "%ARG%"=="--report" (
  set "MODE=report"
  shift
  goto :parse_args
)
if /i "%ARG%"=="--quick" (
  set "MODE=quick"
  shift
  goto :parse_args
)
if /i "%ARG%"=="--standard" (
  set "MODE=standard"
  shift
  goto :parse_args
)
if /i "%ARG%"=="--full" (
  set "MODE=standard"
  shift
  goto :parse_args
)
if /i "%ARG%"=="--deep" (
  set "MODE=deep"
  shift
  goto :parse_args
)
if /i "%ARG%"=="--global" (
  set "MODE=global"
  shift
  goto :parse_args
)
if /i "%ARG%"=="--dry-run" (
  set "DRY_RUN=1"
  shift
  goto :parse_args
)
if /i "%ARG%"=="--yes" (
  set "AUTO_YES=1"
  shift
  goto :parse_args
)
if /i "%ARG%"=="-y" (
  set "AUTO_YES=1"
  shift
  goto :parse_args
)
if /i "%ARG%"=="--root" (
  if "%~2"=="" (
    echo [ERROR] Argumen --root membutuhkan path folder.
    exit /b 1
  )
  set "PROJECT_ROOT=%~2"
  shift
  shift
  goto :parse_args
)
echo [ERROR] Argumen tidak dikenal: %ARG%
echo Jalankan "clean.bat --help" untuk melihat daftar opsi.
exit /b 1

:args_done
if "%PROJECT_ROOT:~-1%"=="\" set "PROJECT_ROOT=%PROJECT_ROOT:~0,-1%"

:: --- Safety Guard: ensure PROJECT_ROOT is a valid React/Rust project ---
if not exist "%PROJECT_ROOT%\" (
  echo [ERROR] Folder project tidak ditemukan: "%PROJECT_ROOT%"
  exit /b 1
)
if not exist "%PROJECT_ROOT%\package.json" if not exist "%PROJECT_ROOT%\Cargo.toml" (
  echo [ERROR] Safety guard: "%PROJECT_ROOT%" tidak memiliki package.json atau Cargo.toml.
  echo Pembersihan dibatalkan agar tidak menghapus folder yang salah.
  exit /b 1
)

:: --- Interactive menu if no mode flag was given ---
if "%MODE%"=="" (
  set "INTERACTIVE=1"
  goto :interactive_menu
)

goto :dispatch_mode

:: ============================================================================
:: Interactive Menu
:: ============================================================================
:interactive_menu
echo.
echo ============================================================================
echo   DropDock Project Cleaner (React + TypeScript + Tauri + Rust)
echo   Folder: %PROJECT_ROOT%
echo ============================================================================
call :show_report
echo.
echo Pilih mode pembersihan:
echo   [1] Quick Clean    - Hapus cache sementara saja (incremental, .vite, dist, test-results)
echo   [2] Standard Clean - Hapus folder target/ Rust ^& Tauri + cache (DIREKOMENDASIKAN)
echo                        (Membebaskan puluhan GB, node_modules tetap aman)
echo   [3] Deep Clean     - Standard Clean + hapus node_modules/ (perlu pnpm install lagi)
echo   [4] Global Cache   - Bersihkan pnpm store ^& Cargo global cache di profil user
echo   [5] Cek Ukuran     - Muat ulang laporan ukuran folder (tanpa menghapus)
echo   [0] Keluar
echo.
set "CHOICE="
set /p "CHOICE=Masukkan pilihan [0-5]: "

if "%CHOICE%"=="0" (
  echo Dibatalkan. Tidak ada file yang dihapus.
  exit /b 0
)
if "%CHOICE%"=="1" set "MODE=quick" & goto :dispatch_mode
if "%CHOICE%"=="2" set "MODE=standard" & goto :dispatch_mode
if "%CHOICE%"=="3" set "MODE=deep" & goto :dispatch_mode
if "%CHOICE%"=="4" set "MODE=global" & goto :dispatch_mode
if "%CHOICE%"=="5" goto :interactive_menu

echo.
echo [ERROR] Pilihan tidak valid: %CHOICE%
goto :interactive_menu

:: ============================================================================
:: Mode Dispatcher
:: ============================================================================
:dispatch_mode
if /i "%MODE%"=="report" (
  call :show_report
  goto :finish
)

if "%DRY_RUN%"=="1" (
  echo.
  echo [DRY-RUN] Mode simulasi aktif. Tidak ada file atau folder yang akan dihapus.
)

if "%AUTO_YES%"=="0" if "%DRY_RUN%"=="0" (
  echo.
  echo Mode dipilih: %MODE%
  echo Target folder: %PROJECT_ROOT%
  set "CONFIRM="
  set /p "CONFIRM=Lanjutkan pembersihan? (y/N): "
  if /i not "!CONFIRM!"=="y" if /i not "!CONFIRM!"=="yes" (
    echo Dibatalkan oleh pengguna.
    goto :finish
  )
)

echo.
echo [DropDock] Memulai pembersihan mode: %MODE%
echo ============================================================================

if /i "%MODE%"=="quick" (
  call :run_quick_clean
) else if /i "%MODE%"=="standard" (
  call :check_running_processes
  call :run_quick_clean
  call :run_standard_clean
) else if /i "%MODE%"=="deep" (
  call :check_running_processes
  call :run_quick_clean
  call :run_standard_clean
  call :run_deep_clean
) else if /i "%MODE%"=="global" (
  call :run_global_clean
) else (
  echo [ERROR] Mode tidak dikenal: %MODE%
  exit /b 1
)

echo.
echo ============================================================================
if "%DRY_RUN%"=="1" (
  echo [DRY-RUN] Simulasi selesai. Tidak ada file yang dihapus.
) else (
  echo [DropDock] Pembersihan selesai!
  echo.
  call :show_report
  if /i "%MODE%"=="deep" (
    echo.
    echo [INFO] Karena node_modules dihapus, jalankan "pnpm install" sebelum dev/build.
  )
)

:finish
if "%INTERACTIVE%"=="1" (
  echo.
  pause
)
exit /b %HAD_ERROR%

:: ============================================================================
:: Cleanup Routines
:: ============================================================================
:run_quick_clean
echo.
echo --- [Quick Clean] Cache sementara ^& build output ringan ---
call :remove_dir "target\debug\incremental"
call :remove_dir "target\release\incremental"
call :remove_dir "src-tauri\target\debug\incremental"
call :remove_dir "src-tauri\target\release\incremental"
call :remove_dir "node_modules\.vite"
call :remove_dir ".vite"
call :remove_dir ".turbo"
call :remove_dir "dist"
call :remove_dir "extension\build"
call :remove_dir "extension\dist"
call :remove_dir "test-results"
call :remove_dir "playwright-report"
call :remove_dir "coverage"
call :remove_dir ".pytest_cache"
call :remove_dir "__pycache__"
call :remove_file_glob "*.tsbuildinfo"
exit /b 0

:run_standard_clean
echo.
echo --- [Standard Clean] Rust ^& Tauri build artifacts (target/ ^& gen/) ---
call :remove_dir "target"
call :remove_dir "src-tauri\target"
call :remove_dir "src-tauri\gen"
exit /b 0

:run_deep_clean
echo.
echo --- [Deep Clean] Node.js dependencies (node_modules/) ---
call :remove_dir "node_modules"
exit /b 0

:run_global_clean
echo.
echo --- [Global Cache Clean] pnpm store ^& Cargo global cache ---
where pnpm >nul 2>&1
if not errorlevel 1 (
  if "%DRY_RUN%"=="1" (
    echo   [DRY-RUN] Would run: pnpm store prune
  ) else (
    echo   Menjalankan: pnpm store prune ...
    call pnpm store prune
  )
) else (
  echo   [SKIP] pnpm tidak ditemukan di PATH.
)

if defined USERPROFILE (
  call :remove_abs_dir "%USERPROFILE%\.cargo\registry\cache"
  call :remove_abs_dir "%USERPROFILE%\.cargo\registry\src"
  call :remove_abs_dir "%USERPROFILE%\.cargo\git\checkouts"
)
exit /b 0

:: ============================================================================
:: Helper Functions
:: ============================================================================
:check_running_processes
for %%p in (dropdock.exe cargo.exe rustc.exe) do (
  tasklist /FI "IMAGENAME eq %%p" 2>nul | find /i "%%p" >nul
  if not errorlevel 1 (
    echo   [WARN] Proses %%p sedang berjalan. Tutup aplikasi/build jika ada file yang gagal dihapus.
  )
)
exit /b 0

:remove_dir
set "REL_PATH=%~1"
set "FULL_PATH=%PROJECT_ROOT%\%REL_PATH%"
if not exist "%FULL_PATH%" exit /b 0

if "%DRY_RUN%"=="1" (
  echo   [DRY-RUN] Would remove dir: %REL_PATH%
  exit /b 0
)

echo   Menghapus folder: %REL_PATH% ...
rmdir /s /q "%FULL_PATH%" 2>nul
if exist "%FULL_PATH%" (
  powershell -NoProfile -Command "Remove-Item -LiteralPath '\\?\%FULL_PATH%' -Recurse -Force -ErrorAction SilentlyContinue" >nul 2>&1
)
if exist "%FULL_PATH%" (
  echo   [WARN] Sebagian file di "%REL_PATH%" gagal dihapus ^(mungkin sedang dipakai proses lain^).
  set "HAD_ERROR=1"
) else (
  echo   [OK] Terhapus: %REL_PATH%
)
exit /b 0

:remove_abs_dir
set "ABS_PATH=%~1"
if not exist "%ABS_PATH%" exit /b 0

if "%DRY_RUN%"=="1" (
  echo   [DRY-RUN] Would remove global dir: %ABS_PATH%
  exit /b 0
)

echo   Menghapus global cache: %ABS_PATH% ...
rmdir /s /q "%ABS_PATH%" 2>nul
if exist "%ABS_PATH%" (
  powershell -NoProfile -Command "Remove-Item -LiteralPath '\\?\%ABS_PATH%' -Recurse -Force -ErrorAction SilentlyContinue" >nul 2>&1
)
if exist "%ABS_PATH%" (
  echo   [WARN] Sebagian file di "%ABS_PATH%" gagal dihapus.
  set "HAD_ERROR=1"
) else (
  echo   [OK] Terhapus: %ABS_PATH%
)
exit /b 0

:remove_file_glob
set "PATTERN=%~1"
for %%f in ("%PROJECT_ROOT%\%PATTERN%") do (
  if exist "%%~ff" (
    if "%DRY_RUN%"=="1" (
      echo   [DRY-RUN] Would remove file: %%~nxf
    ) else (
      del /f /q "%%~ff" 2>nul
      if not exist "%%~ff" (
        echo   [OK] Terhapus: %%~nxf
      )
    )
  )
)
exit /b 0

:show_report
echo [Laporan Ukuran Folder Project]
powershell -NoProfile -Command ^
  "$root = '%PROJECT_ROOT%'; " ^
  "$items = @('target\debug', 'target\release', 'target\debug\incremental', 'src-tauri\target', 'src-tauri\gen', 'node_modules', 'dist', 'extension\build', 'extension\dist', 'test-results'); " ^
  "$topCleanable = @('target', 'src-tauri\target', 'src-tauri\gen', 'node_modules', 'dist', 'extension\build', 'extension\dist', 'test-results', 'playwright-report', 'coverage'); " ^
  "function Get-DirBytes($p) { " ^
  "  if (-not (Test-Path -LiteralPath $p)) { return -1 } " ^
  "  $s = (Get-ChildItem -LiteralPath $p -Recurse -File -Force -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum; " ^
  "  if ($null -eq $s) { return 0 } else { return [double]$s } " ^
  "} " ^
  "function Fmt-Size($b) { " ^
  "  if ($b -ge 1GB) { return ('{0,8:N2} GB' -f ($b / 1GB)) } " ^
  "  return ('{0,8:N2} MB' -f ($b / 1MB)) " ^
  "} " ^
  "foreach ($rel in $items) { " ^
  "  $full = Join-Path $root $rel; " ^
  "  $b = Get-DirBytes $full; " ^
  "  if ($b -ge 0) { Write-Output ('  {0,-28} {1}' -f $rel, (Fmt-Size $b)) } " ^
  "} " ^
  "$total = 0.0; " ^
  "foreach ($rel in $topCleanable) { " ^
  "  $b = Get-DirBytes (Join-Path $root $rel); " ^
  "  if ($b -gt 0) { $total += $b } " ^
  "} " ^
  "Write-Output '  ----------------------------------------'; " ^
  "Write-Output ('  {0,-28} {1}' -f 'Total dapat dibersihkan', (Fmt-Size $total))"
exit /b 0

:show_help
echo.
echo DropDock Project Cleaner (clean.bat)
echo.
echo Penggunaan:
echo   clean.bat                      Buka menu interaktif
echo   clean.bat --report             Tampilkan laporan ukuran folder saja
echo   clean.bat --quick [--yes]      Hapus cache sementara (incremental, .vite, dist, test-results)
echo   clean.bat --standard [--yes]   Hapus target/ Rust ^& Tauri + cache (node_modules tetap aman)
echo   clean.bat --deep [--yes]       Standard Clean + hapus node_modules/
echo   clean.bat --global [--yes]     Bersihkan pnpm store ^& Cargo global cache
echo.
echo Opsi tambahan:
echo   --dry-run                      Simulasi saja, tampilkan apa yang akan dihapus
echo   --yes, -y                      Lewati konfirmasi Y/N
echo   --root ^<path^>                  Tentukan path folder project (default: folder script ini)
echo   --help, -h                     Tampilkan bantuan ini
echo.
exit /b 0
