# ObscuraBrowser

A native Windows desktop browser shell powered by the Obscura rendering engine (not Chromium, Electron, CEF, or WebView2).

> Status: early development. Windows CI has passed a verified Obscura 0.2.9 CDP navigation/rendering smoke test and release build. The packaged app has not yet been interactively tested on the target PC, and it is not beta-ready.

## Design goals

- Use the installed Obscura engine as the page renderer through its loopback-only Chrome DevTools Protocol (CDP) endpoint.
- Build the desktop interface as a native Rust application.
- Stream rendered page frames from the engine and forward mouse, keyboard, and wheel input back to the page.
- Keep browser profile data local to the current Windows user.
- Be transparent about engine limitations; do not claim Chromium feature parity or OS-level sandboxing.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| Ctrl+L | Focus the address bar |
| Ctrl+T | Open a new tab |
| Ctrl+W | Close the current tab |
| Ctrl+R | Reload the current page |
| Ctrl+Tab / Ctrl+Shift+Tab | Switch tabs |
| Ctrl+1 … Ctrl+4 | Select a tab |
| Alt+Left | Go back |
| Alt+Right | Go forward |

## Development target

- Windows 10/11, x64
- Rust stable toolchain
- Obscura engine 0.2.9 (external runtime; not bundled in the source repository)
- Designed for modest hardware (approximately 12 GB RAM)

## Planned milestones

1. Native application shell and Obscura process lifecycle — initial implementation.
2. CDP connection, page screencast rendering, and basic input forwarding — initial implementation; requires runtime validation.
3. Independent per-tab CDP targets (up to four), SQLite bookmarks/history, tab-session restoration, and basic settings UI — initial implementation.
4. Attachment download manager, safe filename handling, four-tab runtime stress test, and further security hardening.
5. Formatting, unit tests, Windows checks, and optimized release builds run in CI; runtime packaging and release validation remain.

## QA and release preparation

- QA matrix and first-release gates: `docs/QA_FIRST_RELEASE_PLAN.md`.
- Windows RAM/CPU measurement helper: `scripts/measure-obscura.ps1`.
- The measurement helper records aggregate Working Set, Private Bytes, and CPU for the browser shell and Obscura runtime processes. Run it from the repository root while the browser is open.

See `docs/ARCHITECTURE.md`, `docs/KNOWN_LIMITATIONS.md`, `docs/BUILD_WINDOWS.md`, and `SECURITY.md`.
