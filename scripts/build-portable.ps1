param(
  [string]$Version = ""
)

$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent $PSScriptRoot)

if (-not $Version) {
  $pkg = Get-Content package.json -Raw | ConvertFrom-Json
  $Version = $pkg.version
}

Write-Host "[DropDock] Building portable Windows x64 package for v$Version..."
pnpm build:extension
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
cargo build --release -p dropdock-cli
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
pnpm tauri build --no-bundle --config src-tauri/tauri.conf.json
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$stage = Join-Path $env:TEMP "dropdock-portable-$Version"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item ".\target\release\dropdock.exe" $stage
Copy-Item ".\target\release\dropdock-cli.exe" $stage
Copy-Item ".\extension\dist" (Join-Path $stage "extensions") -Recurse
"portable=true`nversion=$Version" | Set-Content -LiteralPath (Join-Path $stage "portable.txt") -Encoding utf8

$outDir = ".\target\release\bundle\portable"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$zipPath = Join-Path $outDir "DropDock_${Version}_windows-x64-portable.zip"
if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zipPath -CompressionLevel Optimal
Remove-Item -Recurse -Force $stage

Write-Host "Portable ZIP: $((Resolve-Path $zipPath).Path) - $((Get-Item $zipPath).Length) bytes"
