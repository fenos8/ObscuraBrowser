# Known limitations and security boundaries

These limitations are based on the upstream Obscura 0.2.9 interface and documentation. They must be rechecked against the exact runtime shipped with each release.

- Obscura is a headless browser engine, not a complete desktop browser. This application supplies the desktop shell.
- It does not provide Chromium feature parity. Some Web APIs, CSS behavior, service-worker behavior, native media, and compositor features may be incomplete.
- CDP page screencasting is activity-driven. The application must acknowledge frames and handle missing or delayed frames.
- Obscura serializes some JavaScript work within a shared CDP connection. ObscuraBrowser currently gives each tab its own CDP connection to keep tabs independent, which uses more engine resources; the UI and server are capped at four simultaneous tabs/connections.
- The upstream CDP permission grant/reset methods are stubs. The application must not claim that normal browser permission prompts are enforced until this is implemented and tested.
- The upstream CDP download behavior method is a stub. ObscuraBrowser handles responses marked `Content-Disposition: attachment` by reading the body through `Network.getResponseBody` and saving it itself. This is limited to 50 MiB per file; responses without attachment disposition, resume, pause/cancel, and streaming-to-disk are not supported. The body may already be buffered by the engine before the app applies its size check.
- Touch input is not implemented in the inspected upstream input domain; mouse, keyboard, and wheel input are the initial desktop target.
- The standard Windows build does not provide the upstream experimental WebGL preview.
- PDF rendering is raster-backed; selectable/searchable PDF text is not guaranteed.
- Obscura does not provide an OS-level browser sandbox. A loopback-only CDP endpoint is not a substitute for process isolation.
- Engine profile data may include plaintext cookies and local storage. The application must keep the profile under the current user's local application data directory and apply restrictive Windows ACLs. It must not store passwords.

Do not remove or soften these warnings without a verified implementation and tests.
