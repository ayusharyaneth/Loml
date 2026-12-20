#requires -Version 5.1
<#
.SYNOPSIS
Build Deryxen for Windows x64 and ARM64, then build both installers with Inno Setup 6.

.DESCRIPTION
Run this from a Windows machine with:
  * Rust stable (rustup) and the two MSVC targets
  * Visual Studio Build Tools (Desktop development with C++)
  * Inno Setup 6 (ISCC.exe on PATH or in Program Files)

Outputs:
  target\x86_64-pc-windows-msvc\release\Deryxen.exe
  target\aarch64-pc-windows-msvc\release\Deryxen.exe
  dist\Deryxen-Setup-Windows-x64.exe
  dist\Deryxen-Setup-Windows-ARM64.exe
  dist\Deryxen-Windows-x64.exe
  dist\Deryxen-Windows-ARM64.exe
#>
param(
    [switch]$SkipTests,
    [switch]$SkipInstallers
)

$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent $PSScriptRoot)

Write-Host "== Checking Rust targets ==" -ForegroundColor Cyan
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc | Out-Host

if (-not $SkipTests) {
    Write-Host "== Running core tests ==" -ForegroundColor Cyan
    cargo test -p deryxen-core
    if ($LASTEXITCODE -ne 0) { throw "Core tests failed" }
}

Write-Host "== Building x64 release ==" -ForegroundColor Cyan
cargo build --release --locked -p deryxen --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw "x64 build failed" }

Write-Host "== Building ARM64 release ==" -ForegroundColor Cyan
cargo build --release --locked -p deryxen --target aarch64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw "ARM64 build failed" }

New-Item -ItemType Directory -Force -Path dist | Out-Null
Copy-Item "target\x86_64-pc-windows-msvc\release\Deryxen.exe" "dist\Deryxen-Windows-x64.exe" -Force
Copy-Item "target\aarch64-pc-windows-msvc\release\Deryxen.exe" "dist\Deryxen-Windows-ARM64.exe" -Force

if (-not $SkipInstallers) {
    Write-Host "== Building installers ==" -ForegroundColor Cyan
    $iscc = $null
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { $iscc = $cmd.Source }
    if (-not $iscc) {
        $candidates = @(
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
            "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
        )
        $iscc = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    }
    if (-not $iscc) { throw "Inno Setup 6 (ISCC.exe) was not found. Install it from https://jrsoftware.org/isdl.php" }

    & $iscc "/DMyArch=x64" "installer\Deryxen.iss"
    if ($LASTEXITCODE -ne 0) { throw "x64 installer build failed" }
    & $iscc "/DMyArch=arm64" "installer\Deryxen.iss"
    if ($LASTEXITCODE -ne 0) { throw "ARM64 installer build failed" }
}

Write-Host "== SHA-256 ==" -ForegroundColor Cyan
Get-FileHash "dist\Deryxen-Setup-Windows-*.exe", "dist\Deryxen-Windows-*.exe" -Algorithm SHA256 |
    ForEach-Object { "{0}  {1}" -f $_.Hash.ToLower(), (Split-Path $_.Path -Leaf) } |
    Tee-Object -FilePath "dist\SHA256SUMS.txt"

Write-Host "Done. Artifacts are in dist\." -ForegroundColor Green
