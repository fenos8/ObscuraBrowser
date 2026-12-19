# ObscuraBrowser QA and first-release plan

**Snapshot:** 2026-12-19  
**Branch:** `feature/native-browser-shell`  
**Latest automated validation:** [GitHub Actions run 50470783863](https://github.com/fenos8/ObscuraBrowser/actions/runs/50470783863)  
**Validated commit:** `8f417a4764c96f984668b528cf35aea8e69b132c`

## Current release assessment

**Status: NOT READY FOR PUBLIC RELEASE.**

The latest Windows x64 CI run passed all 12 principal steps: formatting, application check, tests, Clippy, download and SHA-256 verification of Obscura Runtime 0.2.9, four-tab CDP/rendering smoke test, release build, and artifact upload.

This proves that the current source compiles and passes its automated test suite in GitHub's Windows runner. It does not prove interactive GUI correctness, performance on a 12 GB PC, clean-machine installation, complete web compatibility, a secure OS sandbox, or permission to redistribute upstream runtime binaries.

The browser is a native Rust/egui shell using Obscura Runtime 0.2.9 over CDP. Do not describe it as Chromium-based or feature-equivalent to a mainstream browser.

## 1. Performance and memory

### Implemented

- CDP stores only the latest pending screencast frame per client, rather than an unbounded frame queue.
- JPEG decoding is performed for the active tab only.
- Screencast is stopped for the previous active tab when switching tabs.
- The previous tab's pending frame is cleared on switch.
- Only the active tab's egui page texture is retained; an inactive tab recreates its texture after it becomes active and receives another frame.
- Screencast parameters currently request JPEG, quality 60, maximum 1280x720, every third frame.
- The CDP receive loop uses a 20 ms sleep after a non-blocking read reports no data.

### Remaining measurements

No reliable before/after RAM or CPU measurements on the target 12 GB Windows PC are currently recorded.

Use `scripts/measure-obscura.ps1`:

```powershell
# From the repository root, after launching the browser:
.\\scripts\\measure-obscura.ps1 -DurationMinutes 15 -IntervalSeconds 2

# Longer soak test:
.\\scripts\\measure-obscura.ps1 -DurationMinutes 60 -IntervalSeconds 2
```

The script records aggregate Working Set, Private Bytes and CPU normalized to total logical-processor capacity for:
- `obscura-browser.exe`
- `obscura.exe`
- `obscura-worker.exe`

Run identical scenarios before and after a source change. Record Windows version, CPU model, number of tabs, URLs, test duration, and whether pages were idle or actively scrolling. Use Process Explorer to cross-check Private Bytes and process trees.

### Required scenarios

1. Idle browser for 5 minutes.
2. One tab on a lightweight page for 3 minutes.
3. Two tabs with 20 tab switches.
4. Four tabs with different pages and 20 tab switches.
5. Close and reopen tabs.
6. Four-tab idle soak for at least 30 minutes.
7. Four-tab mixed-use soak for at least 60 minutes.

### Acceptance

- No unbounded growth in Private Bytes/USS during a stable workload.
- No orphan Obscura processes after normal exit.
- No blank active page after tab switching.
- No persistent high CPU use while all pages are idle.
- Memory and CPU baselines and post-change measurements are attached to the QA record.

Do not require Working Set to return exactly to its initial value after closing a tab: Windows and allocators may retain committed pages. Investigate a sustained upward trend in Private Bytes and repeatable growth after each cycle.

## 2. Real-site compatibility

Use the following representative sites only as compatibility probes; their availability and behavior can change.

| Site | Scenarios |
|---|---|
| https://example.com/ | Basic navigation, title, page rendering |
| https://www.wikipedia.org/ | Links, long pages, images, scrolling |
| https://www.google.com/ | Search form, results, navigation |
| https://github.com/ | JavaScript-heavy UI, dynamic content, forms |
| https://demo.playwright.dev/todomvc/ | SPA updates and interactive controls |
| https://developer.mozilla.org/ | Long documentation pages, code samples, images |
| https://httpbin.org/forms/post | Form input and submission |
| https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4 | Video/media compatibility probe |

For each site:
- open by URL and through a link;
- test back, forward, reload and address-bar updates;
- test scrolling, pointer input and keyboard input;
- switch away and back to the tab;
- record blank frames, stale page metadata, renderer/worker failures and console/runtime errors when available.

Use only a test account for authentication. Never use personal passwords in QA. Video, file uploads, PDFs, downloads, browser permissions, and complex authentication flows are not considered supported until explicitly verified against Obscura 0.2.9.

### Error recovery

Test a nonexistent domain, unavailable server, interrupted network, slow response, failed navigation, and a tab closed during loading. Confirm that the UI remains responsive and that a subsequent navigation succeeds.

## 3. Core browser features

### Downloads

The current application-managed attachment flow:
- detects responses marked `Content-Disposition: attachment`;
- sanitizes filenames;
- writes completed data atomically;
- enforces a 50 MiB application limit;
- has a bounded pending-download bookkeeping map.

Known limitations:
- response bodies are buffered by the engine/CDP path; this is not streaming-to-disk;
- pause, resume, and cancel are not implemented;
- behavior for unknown or missing encoded-size metadata requires runtime validation.

Test small TXT, PDF, PNG/JPEG, Unicode filenames, quoted semicolons and escaped quotes, duplicate names, interrupted responses, missing Content-Disposition, and a response exceeding 50 MiB. Confirm that incomplete downloads are not shown as successful.

### Bookmarks, history, sessions

- Add/remove a bookmark and verify it after restart.
- Navigate several pages and verify history order.
- Clear history and confirm bookmarks remain.
- Open multiple tabs, exit normally, relaunch, and verify session restoration.
- Test corrupted or unavailable stored URLs.
- Confirm history/download limits and database recovery behavior.

### Tabs and UI

Test creation, close, active-tab close, four-tab limit, mouse switching, Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1 through Ctrl+4, address-bar focus, long titles, window resize, and narrow window sizes.

## 4. Security

### Profile and local data

Current data is stored under the user's Local AppData ObscuraBrowser directory. On Windows, the application attempts to restrict its ACL to the current account and SYSTEM. SQLite uses WAL, secure_delete, memory temp storage, and a busy timeout.

Verify on a clean Windows account:
- the actual ACL on the profile and all descendants;
- that another standard user cannot read the profile;
- that profile files are not unintentionally written into the installation directory;
- that backups and crash dumps do not expose cookies or other sensitive state.

ACL restriction is not encryption. Cookies, history, bookmarks, and web storage are not currently documented as encrypted at rest. Do not promise encryption.

### CDP endpoint and process boundary

The engine is launched with a loopback host and an ephemeral port. Verify the actual listening address and process command line on Windows. The CDP endpoint must not listen on `0.0.0.0` or a public interface.

Inspect the engine process tree, integrity level, user token, loaded modules, and listening sockets with Process Explorer and Windows networking tools.

### Sandbox

**No OS-level browser sandbox has been established by the current project evidence.** The fact that the engine is a separate process is not proof of sandboxing.

Before making any sandbox claim:
1. Inspect upstream Obscura 0.2.9 documentation and source for supported Windows isolation mechanisms.
2. Identify whether renderer/worker processes run with restricted tokens, AppContainer, job-object limits, or other OS-enforced restrictions.
3. Confirm which mechanisms are actually enabled by the shipped runtime.
4. Document unsupported features and residual risk.

Do not pass guessed command-line flags to the runtime.

### URLs, downloads, and hostile input

Test that unsupported schemes are rejected or handled safely, including `javascript:`, unknown schemes, and URLs containing embedded credentials. Confirm that filenames cannot escape the Downloads directory, reserved Windows names are handled, and external applications are not silently launched.

Use harmless malformed HTML, large DOMs, broken resources, script errors, and controlled redirect loops. Do not download or execute real malware as part of routine QA.

## 5. Windows validation

On the target Windows 11 x64 computer with 12 GB RAM:
- run `scripts/verify-windows.ps1`;
- launch the GUI and manually test navigation, input, tabs, downloads, history and bookmarks;
- run the RAM/CPU measurement scenarios above;
- complete a 60-minute soak test;
- close normally and check for orphan processes;
- reboot Windows and verify session and data persistence.

A clean-machine test must use a separate Windows account or VM without Rust/Cargo development tools. It must verify that all required runtime files and DLLs are packaged and that the application starts without developer-specific environment variables.

## 6. Release preparation

Required artifacts:
- application icon in ICO format with multiple sizes;
- Windows x64 installer and uninstaller;
- release executable and all required runtime files;
- SHA-256 checksums;
- README, installation guide, user guide, security notes, known limitations, and changelog;
- backup Git bundle and a separate copy of release artifacts.

The upstream Obscura repository's `v0.2.9` tag contains an Apache-2.0 LICENSE file ([source](https://github.com/h4ckf0r0day/obscura/blob/v0.2.9/LICENSE)). This is a useful confirmation for the engine itself, but it is not a complete redistribution audit: identify the exact runtime archive and bundled DLLs, inspect their individual licenses/notices, include the required license and attribution text in the installer, and preserve notices required by dependencies. The root `NOTICE` file was not present at the checked tag. The Cargo package's Apache-2.0 declaration does not automatically cover every bundled component.

Suggested release gates:
1. all CI checks pass on the exact release commit;
2. local Windows verification and GUI tests pass;
3. clean-machine install/uninstall passes;
4. performance results are recorded;
5. security and runtime redistribution review is complete;
6. backup bundle and release checksums are verified.

## Definition of Done

- [ ] CI is green on the exact release commit.
- [ ] Local Windows verification script passes.
- [ ] Four tabs and repeated switching work without blank frames.
- [ ] RAM/CPU baselines and soak-test evidence are recorded.
- [ ] Real-site compatibility matrix is completed.
- [ ] Downloads, bookmarks, history, sessions, and settings are manually verified.
- [ ] Profile ACL and loopback-only CDP are verified on Windows.
- [ ] Sandbox limitations are documented honestly.
- [ ] No known critical or high-severity security defects remain.
- [ ] Clean-machine install, launch, update and uninstall pass.
- [ ] Runtime redistribution terms are confirmed.
- [ ] Installer, icon, docs, checksums and backups are complete.

## Current known blockers

1. No target-PC RAM/CPU measurements.
2. No completed 60-minute Windows soak test.
3. No clean-machine installer validation; installer is not yet established as a release artifact.
4. No confirmed OS-level browser sandbox.
5. No encryption-at-rest for browser profile data.
6. Download manager is limited: no streaming, pause, resume or cancel.
7. Real-site compatibility and media behavior have not been comprehensively verified.
8. Runtime redistribution terms still require review.

**Release decision:** keep PR #1 as draft and do not tag, merge, or distribute a public release until the required gates above have evidence.
