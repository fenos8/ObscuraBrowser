param(
    [string]$ObscuraDir = (Join-Path $env:LOCALAPPDATA "Programs\Obscura"),
    [string]$Target = "x86_64-pc-windows-msvc"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Dist = Join-Path $Root "dist\ObscuraBrowser"
$RuntimeFiles = @(
    "obscura.exe",
    "obscura-worker.exe",
    "vcruntime140.dll",
    "vcruntime140_1.dll"
)

Push-Location $Root
try {
    # Validate every external input before building or changing the package directory.
    foreach ($Name in $RuntimeFiles) {
        $Source = Join-Path $ObscuraDir $Name
        if (-not (Test-Path -LiteralPath $Source -PathType Leaf)) {
            throw "Required Obscura runtime file is missing: $Source"
        }
    }

    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { throw "Rust formatting check failed." }

    cargo test --all-targets --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Rust tests failed." }

    cargo build --release --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Release build failed." }

    $AppExe = Join-Path $Root "target\$Target\release\obscura-browser.exe"
    if (-not (Test-Path -LiteralPath $AppExe -PathType Leaf)) {
        throw "Application executable not found: $AppExe"
    }

    # Never recursively delete dist\ObscuraBrowser: it may contain user files.
    # Only the files owned by this packaging script are created or replaced.
    New-Item -ItemType Directory -Path $Dist -Force | Out-Null
    Copy-Item -LiteralPath $AppExe -Destination $Dist -Force
    foreach ($Name in $RuntimeFiles) {
        Copy-Item -LiteralPath (Join-Path $ObscuraDir $Name) -Destination $Dist -Force
    }

    @"
ObscuraBrowser
==============

Run obscura-browser.exe. The app expects the Obscura runtime files beside it.
User profile and application state are stored in %LOCALAPPDATA%\ObscuraBrowser.

This is an early development package. It is not a production-ready browser.
"@ | Set-Content -Path (Join-Path $Dist "README.txt") -Encoding UTF8

    Write-Host "Package created or updated: $Dist"
}
finally {
    Pop-Location
}
