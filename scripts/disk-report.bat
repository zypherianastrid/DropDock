@echo off
setlocal
cd /d "%~dp0\.."

echo [DropDock] Disk usage report:
powershell -NoProfile -Command ^
  "$paths = @('target', 'node_modules', 'dist', 'target\release\bundle'); " ^
  "foreach ($p in $paths) { " ^
  "  if (Test-Path $p) { " ^
  "    $bytes = (Get-ChildItem -LiteralPath $p -Recurse -File -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum; " ^
  "    if ($null -eq $bytes) { $bytes = 0 }; " ^
  "    $mb = [math]::Round($bytes / 1MB, 2); " ^
  "    Write-Output ('  {0,-24} {1,10} MB' -f $p, $mb) " ^
  "  } else { " ^
  "    Write-Output ('  {0,-24} {1,10}' -f $p, 'not present') " ^
  "  } " ^
  "}"

for /f "delims=" %%s in ('pnpm store path 2^>nul') do set "PNPM_STORE=%%s"
if defined PNPM_STORE (
  powershell -NoProfile -Command ^
    "if (Test-Path '%PNPM_STORE%') { " ^
    "  $bytes = (Get-ChildItem -LiteralPath '%PNPM_STORE%' -Recurse -File -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum; " ^
    "  if ($null -eq $bytes) { $bytes = 0 }; " ^
    "  Write-Output ('  {0,-24} {1,10} MB' -f 'pnpm store', [math]::Round($bytes / 1MB, 2)) " ^
    "}"
)

where sccache >nul 2>&1
if not errorlevel 1 (
  echo.
  echo sccache stats:
  sccache --show-stats
)
exit /b 0
