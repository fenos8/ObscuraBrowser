# Security model and current risks

ObscuraBrowser is an early-development desktop shell around the Obscura 0.2.9 engine. It is not yet suitable for sensitive browsing or production use.

## Current protections

- The engine is started with its CDP endpoint bound to `127.0.0.1`; the app rejects ready-file endpoints that do not use that exact loopback host.
- The app does not enable Obscura's opt-in file-access or private-network flags.
- Address normalization accepts HTTP(S) URLs and `about:blank`; script and other unsupported schemes are treated as search text.
- The app does not store passwords.
- Engine profile data and the SQLite browser database are stored under the current user's Local AppData directory. On Windows, startup applies recursive ACLs granting full access only to the current account and SYSTEM; startup fails closed if `icacls` cannot apply them.
- Engine shutdown attempts to terminate the full Obscura process tree.

## Important limitations

- Obscura does not provide an OS-level sandbox. Page code runs with the privileges of the browser process.
- The inspected Obscura 0.2.9 permission grant/reset CDP methods are stubs. Do not assume normal browser permission prompts or enforcement.
- Cookies and web storage in the engine profile are not encrypted by this application. Local history and bookmarks in SQLite are also stored unencrypted; Windows ACLs restrict ordinary access to the current account and SYSTEM but do not protect data from malware running as that user or an administrator.
- The CDP endpoint is not authenticated because it is restricted to loopback. Do not change the host to a LAN interface.
- Attachment downloads are captured from Obscura's Network response events and saved under the user's Downloads/ObscuraBrowser folder. Filenames are sanitized, files are written through a temporary file and atomically renamed, and files larger than 50 MiB are rejected. Downloads are not malware-scanned; treat downloaded files as untrusted.
- This project has not undergone an independent security audit.

## Safe development defaults

Do not add `--allow-file-access`, `--allow-private-network`, remote CDP binding, password storage, or automatic credential collection without a separate security review and explicit user-facing controls.

Before beta, verify the Windows ACLs on a clean account (including existing profile files), verify child-process cleanup, review navigation and download behavior, and test the packaged build on a clean Windows account.
