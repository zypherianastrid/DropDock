@echo off
setlocal enabledelayedexpansion
chcp 65001 >nul 2>&1
title DropDock - Full Automated Test & Verification Runner

REM Pindah ke direktori tempat test.bat berada (taruh test.bat di root repo DropDock)
cd /d "%~dp0"

if not exist "package.json" (
  if exist "..\package.json" (
    cd /d "%~dp0.."
  ) else (
    echo [ERROR] package.json tidak ditemukan!
    echo Letakkan file test.bat ini di folder root repositori DropDock ^(sejajar dengan package.json dan Cargo.toml^).
    echo.
    pause
    exit /b 1
  )
)

if not exist "test-results" mkdir "test-results"
for /f %%i in ('powershell -NoProfile -Command "Get-Date -Format yyyyMMdd_HHmmss"') do set "TS=%%i"
if "%TS%"=="" set "TS=manual"
set "LOGFILE=%CD%\test-results\full_test_%TS%.log"

set "PASS_COUNT=0"
set "FAIL_COUNT=0"
set "SKIP_COUNT=0"
set "SUMMARY="

echo ============================================================================
echo   DROPDOCK FULL AUTOMATED TEST SUITE ^(9 GATES + OPTIONAL x64 INSTALLER^)
echo   Repo : %CD%
echo   Log  : %LOGFILE%
echo ============================================================================
echo.
(
  echo ============================================================================
  echo DROPDOCK FULL TEST RUN - %DATE% %TIME%
  echo Repo: %CD%
  echo ============================================================================
) > "%LOGFILE%"

REM ----------------------------------------------------------------------------
REM GATE 1: Toolchain & Dependencies Check
REM ----------------------------------------------------------------------------
call :log_header "GATE 1/9: Toolchain & Environment Check"
set "MISSING_TOOL=0"
for %%T in (node pnpm cargo rustc python) do (
  where %%T >nul 2>&1
  if errorlevel 1 (
    echo   [MISSING] %%T tidak ditemukan di PATH
    echo   [MISSING] %%T tidak ditemukan di PATH >> "%LOGFILE%"
    set "MISSING_TOOL=1"
  ) else (
    for /f "delims=" %%V in ('%%T --version 2^>^&1') do (
      echo   [OK] %%T : %%V
      echo   [OK] %%T : %%V >> "%LOGFILE%"
      goto :next_tool_%%T
    )
    :next_tool_%%T
  )
)
if "!MISSING_TOOL!"=="1" (
  call :record_fail "Gate 1: Toolchain Check"
  echo [FATAL] Lengkapi toolchain yang hilang terlebih dahulu.
  goto :final_summary
)
if not exist "node_modules" (
  echo   [INFO] node_modules belum ada, menjalankan pnpm install...
  call pnpm install >> "%LOGFILE%" 2>&1
  if errorlevel 1 (
    call :record_fail "Gate 1: pnpm install"
    goto :final_summary
  )
)
call :record_pass "Gate 1: Toolchain & Dependencies"

REM ----------------------------------------------------------------------------
REM GATE 2: TypeScript Typecheck
REM ----------------------------------------------------------------------------
call :run_gate "Gate 2/9: TypeScript Typecheck (pnpm typecheck)" "pnpm typecheck"

REM ----------------------------------------------------------------------------
REM GATE 3: Biome Lint & UI Primitives Guard
REM ----------------------------------------------------------------------------
call :run_gate "Gate 3/9: Biome Lint & UI Guard (pnpm lint)" "pnpm lint"

REM ----------------------------------------------------------------------------
REM GATE 4: Dead Code & Unused Exports (Knip)
REM ----------------------------------------------------------------------------
call :run_gate "Gate 4/9: Dead Code Check (pnpm knip)" "pnpm knip"

REM ----------------------------------------------------------------------------
REM GATE 5: Frontend Unit & Component Tests (Vitest)
REM ----------------------------------------------------------------------------
call :run_gate "Gate 5/9: Frontend Unit Tests (pnpm test)" "pnpm test"

REM ----------------------------------------------------------------------------
REM GATE 6: Browser Extension & Production Frontend Build
REM ----------------------------------------------------------------------------
call :run_gate "Gate 6/9: Extension & Frontend Build" "pnpm build:extension && pnpm build"

REM ----------------------------------------------------------------------------
REM GATE 7: Rust Clippy Strict Check
REM ----------------------------------------------------------------------------
call :run_gate "Gate 7/9: Rust Clippy (--workspace -D warnings)" "cargo clippy --workspace --all-targets -- -D warnings"

REM ----------------------------------------------------------------------------
REM GATE 8: Rust Engine & Tauri Unit/Integration Tests
REM ----------------------------------------------------------------------------
call :run_gate "Gate 8/9: Cargo Test Workspace" "cargo test --workspace"

REM ----------------------------------------------------------------------------
REM GATE 9: Python Playwright E2E Verification Suite
REM ----------------------------------------------------------------------------
call :log_header "GATE 9/9: Python Playwright Verification Suite (tests/verify_*.py)"
python -c "import playwright" >nul 2>&1
if errorlevel 1 (
  echo   [SKIP] Paket Python 'playwright' belum terpasang.
  echo   Jalankan: pip install playwright ^&^& python -m playwright install chromium
  echo   [SKIP] Python playwright tidak terpasang >> "%LOGFILE%"
  set /a SKIP_COUNT+=1
) else (
  set "PW_FAIL=0"
  for %%F in (tests\verify_tahap1.py tests\verify_tahap2.py tests\verify_tahap3.py tests\verify_tahap4.py tests\verify_tahap7.py tests\verify_tahap8.py tests\verify_tahap9.py tests\verify_tahap10.py tests\verify_tahap11.py tests\verify_tahap12.py tests\verify_mini_window_transition.py) do (
    if exist "%%F" (
      echo   [RUN] python %%F
      echo --- [RUN] python %%F --- >> "%LOGFILE%"
      python "%%F" >> "%LOGFILE%" 2>&1
      if errorlevel 1 (
        echo   [FAIL] %%F
        echo   [FAIL] %%F >> "%LOGFILE%"
        set "PW_FAIL=1"
      ) else (
        echo   [PASS] %%F
        echo   [PASS] %%F >> "%LOGFILE%"
      )
    )
  )
  if "!PW_FAIL!"=="0" (
    call :record_pass "Gate 9: Python Playwright E2E Suite"
  ) else (
    call :record_fail "Gate 9: Python Playwright E2E Suite"
  )
)

:final_summary
echo.
echo ============================================================================
echo   RINGKASAN HASIL PENGUJIAN DROPDOCK
echo ============================================================================
echo   PASSED  : %PASS_COUNT%
echo   FAILED  : %FAIL_COUNT%
echo   SKIPPED : %SKIP_COUNT%
echo   LOG     : %LOGFILE%
echo ============================================================================
echo.

if "%FAIL_COUNT%"=="0" (
  echo [SUKSES] Semua pengujian yang dijalankan LULUS!
  echo.
  set /p "DO_BUILD=Apakah Anda ingin langsung build Installer 64-bit (.exe NSIS) sekarang? (Y/N): "
  if /i "!DO_BUILD!"=="Y" (
    echo.
    echo [BUILD] Menjalankan scripts\build-installer.bat ...
    call scripts\build-installer.bat
    if errorlevel 1 (
      echo [ERROR] Build installer gagal. Periksa pesan di atas.
    ) else (
      echo [DONE] Installer 64-bit berhasil dibuat di target\release\bundle\nsis\
    )
  )
) else (
  echo [PERINGATAN] Terdapat %FAIL_COUNT% gate yang GAGAL. Periksa log:
  echo   %LOGFILE%
)

echo.
pause
exit /b %FAIL_COUNT%

:log_header
echo.
echo ----------------------------------------------------------------------------
echo %~1
echo ----------------------------------------------------------------------------
echo. >> "%LOGFILE%"
echo ==== %~1 ==== >> "%LOGFILE%"
goto :eof

:run_gate
call :log_header "%~1"
echo   CMD: %~2
echo CMD: %~2 >> "%LOGFILE%"
call %~2 >> "%LOGFILE%" 2>&1
if errorlevel 1 (
  call :record_fail "%~1"
) else (
  call :record_pass "%~1"
)
goto :eof

:record_pass
set /a PASS_COUNT+=1
echo   [PASS] %~1
echo   [PASS] %~1 >> "%LOGFILE%"
goto :eof

:record_fail
set /a FAIL_COUNT+=1
echo   [FAIL] %~1  ^(lihat log untuk detail^)
echo   [FAIL] %~1 >> "%LOGFILE%"
goto :eof
