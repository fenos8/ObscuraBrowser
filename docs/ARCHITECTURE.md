# Architecture

## Product boundary

Obscura is the page-rendering engine. ObscuraBrowser is a native desktop shell that owns browser chrome, application state, persistence, and user interaction. The project must not silently replace the renderer with Chromium, Electron, CEF, or WebView2.

## Target process model

1. The Rust desktop process starts the installed Obscura executable as a child process.
2. Obscura is launched with a loopback-only CDP endpoint and a per-user storage directory.
3. The application discovers the endpoint from Obscura's ready-file mechanism.
4. The application creates and attaches to page targets over CDP.
5. The engine streams page frames to the native window; the shell acknowledges frames and forwards pointer, keyboard, and wheel events.
6. The shell stores bookmarks, history, and preferences in an application-owned local database. Engine-managed cookies and local storage remain in the engine profile.

The CDP endpoint must remain bound to 127.0.0.1. Do not expose it on a LAN interface.

## Planned modules

- `app`: native window, tabs, toolbar, side panel, and status.
- `engine`: Obscura process lifecycle, readiness, shutdown, and version checks.
- `cdp`: WebSocket transport, request correlation, target lifecycle, screencast and input.
- `storage`: SQLite history, bookmarks, and preferences.
- `downloads`: application-managed downloads, because the engine's CDP download behavior is not a usable implementation.
- `security`: profile directory permissions, safe URL handling, and local endpoint restrictions.

## Current implementation

The current branch contains a Rust/egui desktop shell, an Obscura process supervisor, CDP browser-target initialization, activity-driven JPEG screencast decoding, and basic forwarding of pointer, keyboard text, and wheel events. Bookmarks, browsing history, and preferences are stored in a local SQLite database under `%LOCALAPPDATA%\\ObscuraBrowser`. Address normalization, loopback ready-file validation, and SQLite behavior have unit tests.

Each visible tab now owns a separate CDP WebSocket connection and page target, with its own rendered texture and navigation state. The first implementation caps the browser at four tabs using Obscura's `--max-connections 4` limit. Separate CDP connections also mean separate engine-side execution contexts, so the cap is intentional for memory control on modest hardware. Bookmarks, browsing history, home-page and search-provider settings, and the active tab session are persisted in SQLite. The sidebar supports opening and removing bookmarks and clearing history; the settings window edits the home page and search provider. Downloads are not implemented because the inspected Obscura 0.2.9 CDP download method is a stub. The application still requires runtime validation against the installed engine and a packaged Windows build. Do not treat this stage as a beta-ready browser.

## Build target

Windows x64, Rust stable. The installed Obscura 0.2.9 runtime is an external dependency during development. Packaging must include the engine executable, worker executable, and required runtime DLLs only after license and redistribution checks.
