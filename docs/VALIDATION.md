# Validation record

## V2 Windows GNU core tests — 2026-12-12

Recorded on `feat/v2-codex-runtime`, code commit `8ac9240` (`test(runtime): fix scoped history reply id`). To get executable Windows coverage without Visual Studio C++ Build Tools, Rust 1.100.1 GNU and a portable GCC/MinGW x64 SEH/MSVCRT toolchain were placed under ignored `target/`; no system PATH or account data changed.

- `cargo test -p account-core -p codex-auth -p codex-runtime -p profile-vault -p vscode-ipc -p workspace-core --target x86_64-pc-windows-gnu --locked --offline` passed: 132 tests passed, 9 ignored because they require an installed Codex executable or a specific sandbox. This ran on Windows and included the Windows DPAPI vault tests. Test temp files were placed outside the repository so Git discovery did not contaminate the synthetic project tests.
- The run exposed a stale fake response ID in the direct `verify_current_account_thread` test. The helper sends request ID 1; the fixture now replies to ID 1 and asserts the correlation. No production behavior changed.
- `cargo fmt --all -- --check` and `git diff --check` passed.
- This uses the GNU target only. The MSVC linker/Windows SDK are still absent and C: has no free space. It does not validate Tauri desktop compilation, Windows 10/11 install/upgrade/uninstall, NSIS/standalone/VSIX packaging, real Codex account acceptance, signing, or performance. Those release gates remain open.

## V2 conversation keyboard switching — 2026-12-12

Recorded on `feat/v2-codex-runtime`, code commit `f787b64` (`feat(studio): add conversation keyboard switching`). Conversation tabs now support `Ctrl+PageUp` and `Ctrl+PageDown`, with a visible hint and tab focus movement. The shortcuts do not fire while typing in form fields or during configuration/account work, and they skip native Codex tabs while a Studio turn is active.

- The Moli 1.1.30 `--lazy` UI suite passed all 24 functional scenarios. It verifies normal tab switching, no switching from the composer, and—during an active Studio turn—navigation from a Studio tab adjacent to a native Codex tab directly to the next Studio tab. Native Codex tabs are disabled during that turn. Synthetic fixtures only.
- Desktop, VS Code extension, and shared-types TypeScript checks passed. The desktop JavaScript suite passed all 4 tests. The Vite 6.4.5 production build and `git diff --check` passed.
- The rendered conversation tabs and shortcut hint were visually reviewed in the Moli layout screenshot.
- This UI increment did not run Rust tests, native Tauri compilation, Windows 10/11 installation or upgrade, real-account acceptance, VSIX/standalone packaging, signing, or performance benchmarks. Those release gates remain open.

## V2 interrupted-turn recovery — 2026-12-12

Recorded on `feat/v2-codex-runtime`, code commit `cc43417` (`feat(studio): add scoped interrupted-turn recovery`). This development increment adds a scope-bound review path; it does not complete release acceptance.

- The new Workspace test covers unfinished, active, and completed intents, another profile, another project, and the reviewed marker. The Rust test could not reach compilation: `link.exe` is missing for the installed MSVC target, and the C: drive had no free space. Rust formatting passed, but the new Rust code is not type-checked on this machine yet.
- Desktop, VS Code extension, and shared-types TypeScript checks passed. The desktop JavaScript suite passed all 4 tests. Vite 6.4.5 production build passed.
- Moli 1.1.30 `--lazy` UI verification passed all 23 scenarios, including scoped recovery listing, opening the recorded Studio thread for inspection, explicitly dismissing both notices, and confirming no turn was automatically resent. The recovery scenario used synthetic fixtures.
- `git diff --check` and `cargo fmt --all -- --check` passed. Bilingual recovery guidance was added in `STUDIO_RECOVERY.md` and `STUDIO_RECOVERY.fa.md`.
- Not run: Rust unit tests, Tauri native compilation, real-account or power-loss recovery, migration/uninstall, Windows 10/11 installer acceptance, VSIX/standalone packaging, signing, or performance benchmarks. These release gates remain open.

## V2 development verification — local synthetic checks — 2026-12-12

Recorded on `feat/v2-codex-runtime`, commit `048f9ca` (`feat(studio): browse local Codex conversation history`). This is a development check, not a release or completion of Windows 10/11 acceptance.

- `cargo test -p codex-runtime -p workspace-core --quiet -- --test-threads=1` passed: 37 `codex-runtime` tests and 23 `workspace-core` tests; 9 runtime tests are ignored.
- `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --features studio-v2` and `cargo clippy --manifest-path apps/desktop/src-tauri/Cargo.toml --features studio-v2 -- -D warnings` passed.
- `npm run typecheck`, `npm run test` (4 desktop and 4 companion tests), and `npm run build` passed.
- The Moli `--layout` suite passed all 23 scenarios. It verified same-project Codex history listing and reading, paging, switching between saved Studio conversations, and returning to a conversation while its response remained active. Tests used synthetic fixtures and a local preview.
- Native Codex history is displayed read-only. App Server history does not identify which account originally created each saved conversation, so Studio cannot safely resume an archived native thread under an asserted account. The list is limited to the selected project and is available only when the current Codex home matches the selected profile; no history or credentials are copied.
- Not run in this check: a live authorized Codex or VS Code session, real-account migration, crash/power-loss recovery acceptance, Windows 10/11 installation/upgrade/uninstall, final NSIS/standalone/VSIX packaging, signing, or performance benchmark. These remain release gates.

## V2 account-scoped Codex history follow-up — 2026-12-12

- Rechecked the [Codex 0.177.0 release](https://github.com/openai/codex/releases/tag/rust-v0.177.0) and its conversation-switching changes. The locally installed CLI reports `codex-cli 0.174.0`. Both the [0.174.0](https://github.com/openai/codex/blob/rust-v0.174.0/codex-rs/app-server-protocol/schema/json/v2/ThreadListParams.json) and [0.177.0](https://github.com/openai/codex/blob/rust-v0.177.0/codex-rs/app-server-protocol/schema/json/v2/ThreadListParams.json) schemas define `currentAccountOnly` and `includedThreadIds` for `thread/list`.
- Native-history listing now requests `currentAccountOnly: true`; reading a selected ID checks that it is visible under the same account filter and exact project. The code refuses this feature on App Server versions older than 0.174.0 or with an unrecognized version. Native history remains read-only because there is no writer handoff with an already open Codex or VS Code process.
- `npm run typecheck`, `npm run test`, `npm run build`, and all 23 Moli scenarios passed after the UI update. `cargo fmt --all` passed.
- The updated Rust tests could not run, and `cargo check` could not type-check the crates: MSVC compilation stopped while building dependency build scripts because `link.exe` is missing. Rust 1.100.1 was installed from the official installer after verifying its published SHA-256, but this Windows user session is not an administrator and Visual Studio C++ Build Tools are not installed. No native account history was queried. Rust unit tests and the Windows package build remain unverified for this follow-up.

## V2 conversation tabs — 2026-12-12

- Studio conversation views and read-only Codex app history now have visible in-window tabs. Selecting a Codex entry displays its native transcript without sending a resume or write request. Switching back to a Studio tab reloads its scope-bound thread/draft. Native Codex tabs are disabled while a Studio turn is active.
- The Moli `--layout` suite passed all 23 scenarios, including two synthetic Codex history entries, switching between both native history tabs and a Studio tab, and checking Persian RTL and English LTR tab labels. The rendered tab layout was also visually reviewed for title overflow and selected-state visibility.
- `npm run typecheck`, `npm run test` (4 desktop + 4 companion tests), and `npm run build` passed using the actual Node.js `npm.cmd` executable. An earlier bare `npm` invocation resolved to an empty `System32` command and was discarded as invalid evidence.
- Rust and Windows packaging remain blocked by missing MSVC `link.exe`; `cargo check` and `cargo test -p codex-runtime --lib` stop while compiling dependencies. No real account history was queried, and no EXE, installer, VSIX, or checksum manifest was produced.

## V2 Codex history ownership notice — 2026-12-12

- The global npm CLI reports `codex-cli 0.174.0`; the CLI bundled with the installed VS Code extension reports `codex-cli 0.176.0-alpha.10`. `codex app-server generate-json-schema` from both binaries produced `ThreadListParams` schemas containing `currentAccountOnly` and `includedThreadIds`.
- The latest stable upstream release checked was Codex 0.177.3; its App Server README states that `currentAccountOnly` filters using recorded creator IDs, while threads created before that metadata existed or without creator IDs remain visible across account switches. API-key sessions can see all local history. Thus, list visibility plus `includedThreadIds` verifies that the App Server can find a thread, not which account created it. [Codex 0.177.3 App Server guide](https://github.com/openai/codex/blob/rust-v0.177.3/codex-rs/app-server/README.md#local-history-by-account)
- Updated the Workspace warning and Persian/English history guides to explain this legacy-ownership limitation. Native Codex history remains read-only and Studio does not treat the filter as proof of account ownership.
- `npm run typecheck`, `npm test` (4 tests), `npm run build`, and the Moli 1.1.30 `--lazy` UI suite (23 scenarios) passed. The UI checks assert the account-ownership warning in both Persian and English and switch between two native history tabs and a Studio conversation.
- This change did not exercise a live account, resume native threads, run Rust tests, or package Windows artifacts. Those gates remain open.

## Local Windows update 0.1.8

- The official Codex 0.174.0 CLI renewed a synthetic file-backed session and saved the replacement credentials against a loopback test service. Separate quota checks for two synthetic accounts used only access tokens and made no refresh requests. The same quota checks handled expired access without a network request and classified an explicit unsupported-region response. [Codex 0.174.0](https://github.com/openai/codex/releases/tag/rust-v0.174.0)
- The Windows suite passed 69 Rust tests, including preservation of a refreshed account changed outside the app and recovery of a stale main copy from the isolated home. All 8 JavaScript unit tests passed.
- Moli verified the Persian and English dashboard, day-log access, the regional pause, and the session action opening VS Code for the intended profile. A quota timeout offered no sign-in action.

## Local Windows update 0.1.7

- Compared the published Codex 0.172.0 App Server quota schema with the 0.171.0 schema. Quota reads still use `account/rateLimits/read`. Individual spend-limit details are optional, and their reset time invalidates the cached reading. [Codex 0.172.0 quota schema](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/app-server-protocol/schema/json/v2/GetAccountRateLimitsResponse.json)
- Windows tests verified that a disabled profile retains its position, cannot be selected or polled, and can be enabled again. Disabling the current profile preserves the current Codex login.
- All 65 Rust and 8 JavaScript tests passed. Moli verified the Persian and English dashboard, account controls, and individual spend-limit display.

## Local Windows update 0.1.6

Validated on Windows x64 on 2026-11-20.

- Account usage, workspace matching, and earned-reset details passed through the official Codex App Server with two synthetic accounts and a local test service. Tested with the 0.171.0 stable CLI and the 0.171.0-alpha.13 CLI bundled with the installed VS Code extension. [Codex 0.171.0](https://github.com/openai/codex/releases/tag/rust-v0.171.0)
- The installed desktop app opened and automatically switched to the eligible test account in priority order. The background read fetched the reset-credit count. The detailed read fetched the credit list.
- An isolated VS Code window opened through the launcher. VS Code reported the installed companion at 0.1.6.
- All 63 Rust and 8 JavaScript tests passed. Formatting, Clippy, TypeScript, the source credential scan, and the Persian and English Moli checks passed.
- The NSIS update preserved eight encrypted profiles and the saved settings and SMS key. The installed executable matched the release build after accounting for Tauri's NSIS marker. Checksums were verified for the installer, standalone executable, and VSIX.
- Account switching and SMS were tested with synthetic data and local test services.

## Release acceptance - 0.1.3

The maintainer confirms that the application acceptance tests, including the real account-switch and VS Code launch scenarios, are complete. This statement records the maintainer report; this document does not include per-machine logs or account data. The 0.1.3 source and Windows artifacts are rebuilt and checked for this release.

## Local Windows update — 0.1.2

Updated on Windows x64, 2026-10-27, to upstream commit `61f5ee7420ff67178f8b35e8cc8883319525a8ec`, preserving the local 0.1.1 fixes. The build includes local changes; the upstream SHA alone does not identify its complete source.

- Rust core suite: 47 tests passed, including the three upstream isolated-extension setup tests and the existing launch-environment regressions.
- TypeScript type checking and all 7 desktop/companion tests passed.
- Rust formatting, core Clippy with warnings denied, and the source credential-pattern scan passed.
- Optimized native x64 desktop compilation and NSIS installer generation passed for version 0.1.2.
- Existing account-switch and quota UI behavior was preserved during conflict resolution. No real-account switch or installation of 0.1.2 was performed during this build update.


## Local Windows update — 0.1.1

Validated on Windows x64, 2026-10-26, with Rust 1.99.1, Node 22.20.0, and native Codex CLI 0.162.0-alpha.17.2:

- Reproduced the inherited `ELECTRON_RUN_AS_NODE` / `NODE_OPTIONS` launch failures with Windows child-process tests; both failed before the fix and passed afterward.
- Rust core suite: 44 tests passed, including actual Windows DPAPI, guarded replacement, quota parsing/framing, account association, and named-pipe tests.
- Desktop formatting helpers and companion protocol: 7 tests passed.
- Moli with `--layout`: quota rendering, setup confirmation/cancel, switching, VS Code action, unavailable quota, wrong-account quota, and late-response protection passed using synthetic metadata only.
- Moli did not apply the CDP viewport override to its real layout viewport. Edge was used only for 760px/1120px viewport and visual parity checks; both passed without horizontal overflow or JavaScript errors.
- Real `Code.exe` GUI launch passed using the core launcher, a dedicated user-data directory, and an empty test Codex home. No saved account was selected for that GUI probe.
- The optional official app-server quota read succeeded for the currently registered login. Identity and `config.toml` remained unchanged; no AI turn, login/logout, or quota-reset action was requested. No account identifiers or authentication data are recorded here.
- The locally built NSIS installer upgraded the per-user installation from 0.1.0 to 0.1.1. Both saved profiles and encrypted vault files were preserved; an encrypted-profile/settings backup was taken before replacement. The installed executable matches the source build after normalizing Tauri's three-byte NSIS bundle marker.
- The installed 0.1.1 window was inspected through accessibility: the version, active-account usage panel, weekly limit, reset countdown, and provider-omitted hourly-limit notice were present, with no quota-read error.

This does not establish completed real-account A → B acceptance, concurrent token-rotation behavior, cross-user ACL testing, code signing, or general availability. The companion remains protocol-compatible at 0.1.0.

## Development environment

- Source development: Linux container, 2026-10-26.
- Inspected installed Codex CLI: `0.159.2`; inspected login help and auth/config shape only. No host credentials were printed, copied into this repository, or modified.
- Rust toolchain: stable `1.99.1`; Node/npm managed runtime.
- No interactive Windows desktop, real-account switching, or signed installer testing was performed in this development environment.

## Automated checks

| Check | Result |
| --- | --- |
| Rust core tests on Linux | Passed; 32 tests after atomic-write, auth-mode, and active-profile regression coverage |
| Rust core Clippy with warnings denied | Passed |
| Rust formatting | Passed |
| Windows-target core and complete Tauri desktop compile checks | Passed for `x86_64-pc-windows-gnu`; compile checks only, no desktop launched |
| TypeScript strict type checking | Passed across all workspaces |
| VS Code protocol tests | Passed; 4 tests |
| Vite production frontend build | Passed |
| Companion TypeScript build and VSIX packaging | Passed locally |
| Source credential-pattern scan | Passed; heuristic scan, not a complete security audit |
| Windows core suite | Passed in [Actions run 40307226917](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/40307226917) on commit `12bcc73`: 34 tests, including real DPAPI/tamper checks, guarded replacement, and duplex named-pipe reconnect |
| Cross-user DACL / remote pipe rejection | Requires manual Windows evidence |
| Tauri Windows installer build and VSIX packaging | Passed on commit `12bcc73` in [Actions run 40307226917](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/40307226917); unsigned preview artifacts uploaded |
| Real Codex/VS Code account adoption (0.1.2 record) | Not run in that build; maintainer confirms complete for 0.1.3 (see above) |
| Windows 10/11 installation, upgrade, uninstall (0.1.2 record) | Not run in that build; acceptance tests are complete for 0.1.3 per maintainer |
| Code signing / Marketplace publication | Not configured / not published |

The Linux transaction suite uses an injected test-only protector; Windows uses actual DPAPI for the same scenarios. A successful Windows-target compile does not validate DPAPI runtime semantics or filesystem permissions. Injected interruption tests exercise transaction boundaries and flushed temporary writes; they do not establish physical power-loss durability.

For v0.1.3, the maintainer reports that manual acceptance is complete. This record does not claim an independent security audit, code signing, or Marketplace publication.

The Windows CI run above caught and verified a fix for guarded file replacement: an existing Windows auth destination now uses `ReplaceFileW` rather than a generic move. It also verifies read/write pipe clients can connect to the broadcast-only application protocol. The subsequent auth-mode rejection test increases the expected totals to 32 on Linux and 35 on Windows; its latest CI result must be checked separately.
