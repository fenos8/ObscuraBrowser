# Beta readiness report

**Snapshot date:** 2026-12-16  
**Project:** ObscuraBrowser  
**Branch:** `feature/native-browser-shell`  
**Pull request:** #1 (draft)

## Current assessment

**Status: NOT READY FOR BETA.**

The repository contains an early native Windows browser shell that uses the Obscura 0.2.9 runtime as its page renderer. This is not a production browser and must not be distributed as a finished product.

## Implemented in the current branch

- Native Rust/egui application window and browser chrome.
- Obscura process startup, readiness-file parsing, loopback-only CDP endpoint validation, and process-tree shutdown.
- CDP page-target creation and attachment, screencast frame acknowledgement, image decoding, and native texture display.
- Pointer, keyboard text, wheel, navigation, reload, back, and forward forwarding.
- Up to four tabs with independent CDP connections.
- URL and page-title synchronization.
- SQLite bookmarks, history, home-page/search-provider preferences, and persisted tab sessions.
- Bookmark removal and history clearing.
- HTTP(S)/about:blank URL normalization and rejection of embedded URL credentials.
- Windows profile-directory ACL restriction to the current account and SYSTEM.
- Windows packaging script and CI workflow; CI is configured to upload the Windows executable as a short-lived artifact after a successful build.

## Beta blockers

| Area | State | Required before beta |
| --- | --- | --- |
| Downloads | Not implemented | Build and test an application-managed download flow; the inspected Obscura 0.2.9 CDP download method is a stub. |
| Runtime compatibility | Not verified on target PC | Run the exact installed Obscura 0.2.9 runtime with this shell and exercise real websites. |
| Windows package | Not certified | Build the package on Windows, verify all runtime files, and launch it on a clean Windows account. |
| Browser permissions | Upstream methods are stubs | Do not claim permission prompts/enforcement; implement or explicitly block unsupported capabilities. |
| Process isolation | No OS-level browser sandbox | Complete a threat review and document the residual risk before any public beta. |
| Profile privacy | Cookies and web storage are not encrypted | Retain restrictive ACLs, verify them on a clean account, and clearly disclose the limitation. |
| Engine compatibility | Feature parity is not guaranteed | Test navigation, forms, input, media, PDFs, long-running pages, and failure recovery. |
| CI | Workflow runs have been repeatedly superseded/cancelled during rapid commits | Obtain one completed green run for the final branch head, including format, compile, tests, release build, and artifact upload. |
| Release/legal | Not reviewed | Confirm the Obscura runtime and DLL redistribution terms before packaging for others. |

## Validation evidence

- On 2026-12-16, GitHub Actions run [49783970727](https://github.com/fenos8/ObscuraBrowser/actions/runs/49783970727) completed successfully for commit `085d98c2e8c3ed83a7cd9a184654ee3ae7f3b8af`.
- That run passed formatting, Windows compilation, unit tests, SHA-256 verification of the Obscura 0.2.9 archive, the live CDP navigation/rendering smoke test, the optimized release build, and Windows executable artifact upload.
- The resulting `obscura-browser-windows-x64` CI artifact is temporary and expires on 2026-12-30. It is a CI artifact, not a signed installer or public release.
- Subsequent reliability changes are being validated in a new CI run; the earlier green run does not validate later commits.
- No local interactive test against the user's installed Obscura runtime has been performed by this report.
- No clean-machine install test, independent security audit, or beta-user test has been completed.

## Release gate

Do not convert PR #1 from draft, merge it, tag a release, or distribute a beta until every required validation item has an owner, evidence, and a passing result. CI success alone does not satisfy the runtime and clean-machine checks.
