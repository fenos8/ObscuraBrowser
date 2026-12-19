# Beta readiness report

**Snapshot date:** 2026-12-17  
**Project:** ObscuraBrowser  
**Branch:** \`feature/native-browser-shell\`  
**Pull request:** #1 (draft)

## Executive assessment

**Status: NOT READY FOR BETA.**

The project is an early native Windows desktop shell powered by the Obscura 0.2.9 runtime. The shell is not a Chromium replacement and does not claim browser feature parity. This update improves reliability, adds a limited application-managed attachment download flow, and expands automated runtime coverage to four simultaneous tabs. It does not remove upstream security and compatibility limitations.

## Implemented

- Native Rust/egui browser window, address bar, toolbar, side panel, status bar, and scrollable tab strip.
- Up to four independent tabs with Ctrl+Tab, Ctrl+Shift+Tab, and Ctrl+1…Ctrl+4 switching.
- Obscura process supervision, ready-file validation, loopback-only CDP, and process-tree shutdown.
- Explicit detection of unexpected engine-supervisor and per-tab CDP worker channel termination; the UI removes failed tab connections instead of silently treating a dead worker as idle.
- Manual recovery action to reconnect missing tabs to a still-running Obscura engine, preserving each tab's last known address.
- CDP navigation, page metadata, screencast frames, pointer/keyboard/wheel forwarding, and SPA same-document navigation tracking.
- Active-tab-only JPEG decoding to reduce unnecessary CPU work on background tabs.
- Reduced CDP screencast workload (JPEG quality 68, every second frame) and aligned the browser viewport/input mapping to 1280×720 (16:9).
- Added a collapsible library sidebar so the page can use the full window width.
- SQLite bookmarks, history, download index, settings, and persisted tab sessions.
- Bookmark toolbar control now reflects the current page's saved state and toggles add/remove; Ctrl+D provides the same action.
- History bounded to 5,000 records.
- Windows profile-directory ACL restriction to the current account and SYSTEM.
- SQLite secure-delete, in-memory temp storage, WAL, and busy-timeout defaults.
- Application-side attachment capture for responses marked \`Content-Disposition: attachment\`; filenames are sanitized, saved atomically, and limited to 50 MiB.
- Windows verification script covering formatting, compilation, unit tests, Clippy, four-tab runtime smoke test, and release build.
- CI Clippy enforcement and a four-tab Obscura runtime smoke test.

## Latest CI investigation

- Previous completed runtime/build validation: [run 49783970727](https://github.com/fenos8/ObscuraBrowser/actions/runs/49783970727), commit \`085d98c2e8c3ed83a7cd9a184654ee3ae7f3b8af\`, passed formatting, compilation, 18 tests, Obscura 0.2.9 runtime verification, single-tab CDP navigation/rendering smoke test, release build, and artifact upload.
- Run [49814619302](https://github.com/fenos8/ObscuraBrowser/actions/runs/49814619302), commit \`11d9931c5653dcd29e169f373a6d7e47422914c8\`, passed formatting, compilation, and all 18 tests. It failed Clippy because the CDP initialization path still used deprecated \`WebSocket::write_message\`; this has been replaced with \`send\`.
- CI run [50051028346](https://github.com/fenos8/ObscuraBrowser/actions/runs/50051028346), commit `acf927ea0ee1f6fabf257d008002b014a6eff29f`, completed successfully: formatting, application check, tests, Clippy, Obscura 0.2.9 runtime verification, four-tab CDP/rendering smoke test, Release build, and Windows executable artifact upload all passed. This does not replace local GUI, clean-machine, security, performance, or legal validation.
- The latest local Windows verification was run by the project owner on commit `2489f4ea60302f38de7950f7aa4b0635a7f99b02` on 2026-12-17. `scripts/verify-windows.ps1` completed with `All automated checks passed`: application check, 26/26 main tests, 11/11 smoke-binary tests, Clippy, Obscura four-tab CDP/rendering smoke test, and optimized Release build. CI run [50062068213](https://github.com/fenos8/ObscuraBrowser/actions/runs/50062068213) for the same source commit also completed successfully. This is strong automated evidence, not a substitute for interactive GUI or clean-machine testing.
- Attachment bookkeeping is capped at four concurrent pending downloads. The CDP flow now checks `Network.loadingFinished.encodedDataLength` and rejects responses above 50 MiB before issuing `Network.getResponseBody`, avoiding an additional large response-body copy in the application. This is not a hard network-memory bound: the engine may already have buffered response data internally, and unknown/missing size metadata still falls back to the existing post-body check. Streaming-to-disk remains unresolved.

## Remaining beta blockers

| Area | State | Required evidence |
|---|---|---|
| Final CI | Passed on source commit `2489f4ea60302f38de7950f7aa4b0635a7f99b02` (run 50062068213); documentation-only follow-up commit `01a2c2633c3f51c8ff383d61f752d40dccfe8fbe` records the result | Re-run after future source changes; local GUI, clean-machine, security, performance, and legal validation remain separate gates |
| Downloads | Limited attachment support; pre-body CDP size check added | Test real attachment responses, confirm `encodedDataLength` behavior in Obscura 0.2.9, filename edge cases, duplicate names, interrupted transfers, and files over the size cap |
| Download lifecycle | No pause/resume/cancel or streaming-to-disk | Decide whether these are beta requirements; implement before claiming full download-manager parity |
| Local Windows test | Not performed by the assistant | Run \`scripts/verify-windows.ps1\` on the target PC and manually test GUI, navigation, input, tabs, downloads, and shutdown |
| Clean-machine install | Not performed | Test package on a clean Windows account without Rust development tools |
| Browser permissions | Upstream grant/reset methods are stubs | Do not claim browser permission prompts or enforcement |
| Process isolation | No OS-level browser sandbox | Complete a threat review; do not use for sensitive browsing until resolved |
| Profile privacy | Cookies, web storage, history, and bookmarks are not encrypted at rest | Verify ACLs on clean account and disclose residual risk; evaluate DPAPI encryption separately |
| Engine compatibility | Feature parity not guaranteed; basic engine/CDP worker disconnect detection and manual tab reconnection added, but end-to-end recovery is not yet validated | Test forms, SPA navigation, media, PDFs, file uploads, long-running pages, engine crashes, tab reconnect, and repeated disconnects |
| Performance | Four-target smoke test only | Measure memory, CPU, frame latency, and stability on the 12 GB target PC |
| Release/legal | Not reviewed | Confirm Obscura runtime and DLL redistribution terms; add signing and installer review |

## Validation plan

1. Obtain a green CI run on the final commit.
2. Run \`scripts/verify-windows.ps1 -LaunchGui\` on the target Windows PC.
3. Start Obscura from the UI; test navigation, address entry, mouse, keyboard, scrolling, reload, history, bookmarks, and all four tabs.
4. Download a small attachment and a file above the 50 MiB limit; confirm safe naming, duplicate-name behavior, and error reporting.
5. Close tabs, stop the engine, exit the app, and verify no orphan Obscura processes remain.
6. Repeat on a clean Windows account and verify profile ACLs and package contents.
7. Record memory/CPU during four active tabs and long page loads.
8. Complete security and redistribution review.

## Release gate

Do not convert PR #1 from draft, merge it, tag a release, or distribute a beta until every required validation item has evidence and passes. CI success alone does not satisfy local GUI, clean-machine, security, performance, or legal checks.
