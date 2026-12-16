param(
    [string]$ObscuraDir = (Join-Path $env:LOCALAPPDATA "Programs\Obscura"),
    [string]$Target = "x86_64-pc-windows-msvc",
    [switch]$LaunchGui
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Runtime = Join-Path $ObscuraDir "obscura.exe"

Push-Location $Root
try {
    foreach ($Name in @("obscura.exe", "obscura-worker.exe", "vcruntime140.dll", "vcruntime140_1.dll")) {
        $Path = Join-Path $ObscuraDir $Name
        if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
            throw "Required Obscura runtime file is missing: $Path"
        }
    }

    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { throw "Formatting check failed." }

    cargo check --all-targets --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Compilation check failed." }

    cargo test --all-targets --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Unit tests failed." }

    cargo clippy --all-targets --target $Target -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "Clippy failed." }

    $env:OBSCURA_EXE = $Runtime
    cargo run --bin obscura_smoke --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Obscura four-tab runtime smoke test failed." }

    cargo build --release --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Release build failed." }

    Write-Host "All automated checks passed."
    if ($LaunchGui) {
        $App = Join-Path $Root "target\$Target\release\obscura-browser.exe"
        Start-Process -FilePath $App
        Write-Host "Start Obscura in the opened app and manually check navigation, input, tabs, downloads, and shutdown."
    }
}
finally {
    Pop-Location
}
