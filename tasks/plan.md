# Usage dashboard, priority switching, and IPPanel alerts

## Design
- Isolated per-account usage reads feed one shared, cached dashboard.
- Either exhausted provider window blocks use. Missing, failed, future-dated, or stale readings cannot qualify a fallback.
- State.profiles order is the persistent, user-controlled fallback priority. Move controls never switch credentials.
- Auto-switch is enabled from Settings and uses an atomic expected-active guard. It applies to the global Codex home and broadcasts the change to the existing companion.
- A separate background monitor keeps quota/SMS network calls out of the credential watcher and UI thread.
- Native Tauri notifications work while the main window is hidden. The installed Windows app is the acceptance target.
- IPPanel Edge receives HTTPS POST /v1/api/send with Authorization, webservice payload, assigned sender, recipient, and alert text. HTTP status and application-level acceptance are checked. Redirects are disabled and the request timeout is 15 seconds.
- The SMS API key is a separate transient command input. It is protected with current-user DPAPI, omitted from settings/snapshots, and can be replaced or removed in Settings.
- An alert ledger is persisted before paid network requests to suppress duplicate SMS across polls/restarts. Ambiguous failures are not retried automatically.

## Implementation
- [x] Secure SMS configuration and local HTTP protocol tests
- [x] Shared dashboard, guarded auto-switch, persisted priority
- [x] Native notifications and duplicate-alert handling
- [x] Persian/English table and Settings controls
- [x] Core tests and Moli functional/layout checks
- [x] Final Windows packaging and artifact verification

## Verification
58 Rust tests passed, including either-window exhaustion, priority selection, newer manual selection, persisted order, encrypted SMS storage, HTTP payload/response behavior, and restart deduplication.
Moli passed dashboard rendering, priority changes, unavailable/wrong-account readings, re-login, SMS settings, clearing the secret input, notification/test-SMS commands, and SMS-failure display. Screenshot: target/moli-accounts-fa.png.
Whole-workspace compile, Clippy with warnings denied, formatting, frontend type checks, and the canonical installer build passed. The canonical build repeated all 58 Rust and 7 JavaScript tests successfully. Final Moli tests also passed against the 0.1.5 production assets, including English/LTR rendering. Installer, executable, companion VSIX, Persian guide, and SHA-256 checksums are in release-artifacts/v0.1.5.

## Sources
- https://ippanelcom.github.io/Edge-Document/fa/docs/send/webservice/
- https://github.com/ippanelcom/node-sdk
- https://v2.tauri.app/plugin/notification/

## Acceptance limits
Live SMS requires the user's key and assigned numbers. Native Windows toast appearance depends on the installed app and Windows notification settings. No real account quota is consumed by automated tests.
