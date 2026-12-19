# Windows build and packaging

## Prerequisites

- Windows 10/11 x64
- Rust stable with the `x86_64-pc-windows-msvc` target
- Microsoft C++ Build Tools (MSVC linker and Windows SDK)
- Obscura 0.2.9 Windows x64 runtime

The engine is not built from source by this application. This avoids compiling its large rendering and V8 dependency stack on modest development hardware.

## Development

From the repository root:

```powershell
cargo fmt --all -- --check
cargo check --all-targets --target x86_64-pc-windows-msvc
cargo test --all-targets --target x86_64-pc-windows-msvc
cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo run
```

If Obscura is installed in a non-standard location, set the executable path before starting the application:

```powershell
$env:OBSCURA_EXE = "C:\Path\To\Obscura\obscura.exe"
cargo run
```

The app also checks for `obscura.exe` beside its own executable, then falls back to the standard per-user Obscura installation directory.

## Package

Run the PowerShell packaging script from the repository root:

```powershell
.\scripts\build-windows.ps1
```

Or pass the folder containing the Obscura runtime files:

```powershell
.\scripts\build-windows.ps1 -ObscuraDir "C:\Path\To\Obscura"
```

The script runs formatting and tests, builds the release executable, then creates `dist\ObscuraBrowser` containing the application and the expected Obscura runtime files. It intentionally fails if a required runtime file is missing.

## Automated verification

Run the repository verification script to execute formatting, compilation, unit tests, Clippy, the four-tab Obscura runtime smoke test, and the optimized build:

```powershell
.\scripts\verify-windows.ps1
```

Add `-LaunchGui` to open the built app after automated checks. Interactive page input, downloads, tab switching, and close/reopen behavior must still be checked manually on the target PC.

## Current release status

The script is a packaging baseline, not a release certification. Before distributing a build, verify the runtime redistribution terms, profile ACLs, clean-machine startup, navigation/input behavior, downloads, and the known engine limitations.
