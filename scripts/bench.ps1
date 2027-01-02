param(
  [int]$SizeMb = 64,
  [double]$ThrottleMbps = 4,
  [int]$MaxConns = 0,
  [int]$Port = 18080
)

$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent $PSScriptRoot)

Write-Host "[DropDock Bench] Building bench_server and dropdock-cli (release)..."
cargo build --release -p engine --example bench_server
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
cargo build --release -p dropdock-cli
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$tmpDir = Join-Path $env:TEMP "dropdock-bench"
New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null

$serverOut = Join-Path $tmpDir "server.out"
$serverProc = Start-Process -FilePath ".\target\release\examples\bench_server.exe" `
  -ArgumentList @("--size-mb", "$SizeMb", "--port", "$Port", "--throttle-mbps", "$ThrottleMbps", "--max-conns", "$MaxConns") `
  -RedirectStandardOutput $serverOut -NoNewWindow -PassThru

try {
  Start-Sleep -Seconds 2
  $lines = Get-Content $serverOut
  $url = ($lines | Where-Object { $_ -like "BENCH_URL=*" }) -replace "^BENCH_URL=", ""
  $sha = ($lines | Where-Object { $_ -like "BENCH_SHA256=*" }) -replace "^BENCH_SHA256=", ""
  Write-Host "Server: $url (SHA-256: $sha)"

  # 1. curl (1 connection)
  $curlOut = Join-Path $tmpDir "curl.bin"
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  curl.exe -sS -o $curlOut $url
  $sw.Stop()
  $curlHash = (Get-FileHash -Algorithm SHA256 $curlOut).Hash.ToLower()
  Write-Host ("curl       : {0:N2} s | {1:N2} MiB/s | ok={2}" -f $sw.Elapsed.TotalSeconds, ($SizeMb / $sw.Elapsed.TotalSeconds), ($curlHash -eq $sha))

  # 2. dropdock-cli (16 connections)
  $ddDir = Join-Path $tmpDir "dropdock"
  New-Item -ItemType Directory -Force -Path $ddDir | Out-Null
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  .\target\release\dropdock-cli.exe download $url --dir $ddDir --name dd.bin --connections 16 --sha256 $sha
  $sw.Stop()
  $ddHash = (Get-FileHash -Algorithm SHA256 (Join-Path $ddDir "dd.bin")).Hash.ToLower()
  Write-Host ("dropdock   : {0:N2} s | {1:N2} MiB/s | ok={2}" -f $sw.Elapsed.TotalSeconds, ($SizeMb / $sw.Elapsed.TotalSeconds), ($ddHash -eq $sha))

  # 3. aria2c (optional, if on PATH)
  $aria = Get-Command aria2c -ErrorAction SilentlyContinue
  if ($aria) {
    $ariaOut = Join-Path $tmpDir "aria2.bin"
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & $aria.Source -q -x16 -s16 -d $tmpDir -o aria2.bin $url
    $sw.Stop()
    $ariaHash = (Get-FileHash -Algorithm SHA256 $ariaOut).Hash.ToLower()
    Write-Host ("aria2c     : {0:N2} s | {1:N2} MiB/s | ok={2}" -f $sw.Elapsed.TotalSeconds, ($SizeMb / $sw.Elapsed.TotalSeconds), ($ariaHash -eq $sha))
  }
} finally {
  Stop-Process -Id $serverProc.Id -Force -ErrorAction SilentlyContinue
  Remove-Item -Recurse -Force $tmpDir -ErrorAction SilentlyContinue
}
