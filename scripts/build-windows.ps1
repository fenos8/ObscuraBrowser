param(
    [string]$ObscuraDir = (Join-Path $env:LOCALAPPDATA "Programs\Obscura"),
    [string]$Target = "x86_64-pc-windows-msvc"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Dist = Join-Path $Root "dist\ObscuraBrowser"

Push-Location $Root
try {
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { throw "Rust formatting check failed." }

    cargo test --all-targets --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Rust tests failed." }

    cargo build --release --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Release build failed." }

    $AppExe = Join-Path $Root "target\$Target\release\obscura-browser.exe"
    if (-not (Test-Path $AppExe)) { throw "Application executable not found: $AppExe" }
    if (-not (Test-Path (Join-Path $ObscuraDir "obscura.exe"))) {
        throw "Obscura runtime not found in $ObscuraDir. Install Obscura 0.2.9 or pass -ObscuraDir."
    }

    if (Test-Path $Dist) { Remove-Item $Dist -Recurse -Force }
    New-Item -ItemType Directory -Path $Dist -Force | Out-Null
    Copy-Item $AppExe $Dist
    foreach ($Name in @("obscura.exe", "obscura-worker.exe", "vcruntime140.dll", "vcruntime140_1.dll")) {
        $Source = Join-Path $ObscuraDir $Name
        if (-not (Test-Path $Source)) { throw "Required runtime file is missing: $Source" }
        Copy-Item $Source $Dist
    }

    @"
ObscuraBrowser
==============

Run obscura-browser.exe. The app expects the Obscura runtime files beside it.
User profile and application state are stored in %LOCALAPPDATA%\ObscuraBrowser.

This is an early development package. It is not a production-ready browser.
"@ | Set-Content -Path (Join-Path $Dist "README.txt") -Encoding UTF8

    Write-Host "Package created: $Dist"
}
finally {
    Pop-Location
}
