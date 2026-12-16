# ObscuraBrowser

A native Windows desktop browser shell powered by the Obscura rendering engine (not Chromium, Electron, CEF, or WebView2).

> Status: project bootstrap. The application is under active development; this repository does not yet contain a runnable browser build.

## Design goals

- Use the installed Obscura engine as the page renderer through its loopback-only Chrome DevTools Protocol (CDP) endpoint.
- Build the desktop interface as a native Rust application.
- Stream rendered page frames from the engine and forward mouse, keyboard, and wheel input back to the page.
- Keep browser profile data local to the current Windows user.
- Be transparent about engine limitations; do not claim Chromium feature parity or OS-level sandboxing.

## Development target

- Windows 10/11, x64
- Rust stable toolchain
- Obscura engine 0.2.9 (external runtime; not bundled in the source repository)
- Designed for modest hardware (approximately 12 GB RAM)

## Planned milestones

1. Native application shell and Obscura process lifecycle.
2. CDP connection, real page rendering, input forwarding, and tabs.
3. Navigation, bookmarks, history, and settings.
4. Downloads implementation and documented engine limitations.
5. Automated tests, Windows packaging, and release documentation.

See `docs/ARCHITECTURE.md` and `docs/KNOWN_LIMITATIONS.md` as they are added.
