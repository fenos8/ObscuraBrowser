# ObscuraBrowser

A native Windows desktop browser shell powered by the Obscura rendering engine (not Chromium, Electron, CEF, or WebView2).

> Status: early development. The native shell and initial Obscura/CDP rendering pipeline are being implemented. No tested release build is available yet.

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
3. Independent per-tab CDP targets (up to four) and SQLite bookmarks/history — initial implementation.
4. Downloads implementation, tab-session restoration, settings UI, and security hardening.
5. Formatting, unit tests, Windows checks, and optimized release builds run in CI; runtime packaging and release validation remain.

See `docs/ARCHITECTURE.md` and `docs/KNOWN_LIMITATIONS.md` as they are added.
