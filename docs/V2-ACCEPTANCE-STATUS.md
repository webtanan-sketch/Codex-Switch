# Codex Studio V2 acceptance status

Snapshot: 2026-12-18 · latest synced runtime commit `eb76363` · local follow-up fix `4b87969` (not pushed or CI-verified) · latest EXE/NSIS build commit `0af038e` · application version `0.1.8`.

This status maps the eight delivery gates in `engineering/v2/01-MASTER-ARCHITECTURE.md` to evidence currently available. It is an engineering record, not a release approval. A mock or fixture result never stands in for a live Codex account or a Windows installer acceptance.

## Gate status

| Gate | Current evidence | Status |
| --- | --- | --- |
| 0 — baseline | Existing account and DPAPI regressions are in the suites. GitHub Actions run #28 passed frontend checks but failed full-workspace Clippy on Ubuntu; Windows core was cancelled and the preview build skipped. A test-scoped `MIB` fix is committed locally as `4b87969`, pending CI verification. | Current CI gate is not green; independent security review remains open. |
| 1 — runtime | Bounded stdio/fake-server tests pass. Official CLI `0.179.0` passed nine targeted App Server integration tests, including a same-thread Full Access → read-only → explicit Full Access resume. `0.178.0` and VS Code CLI `0.179.0-alpha.5.1` also passed startup, catalog/configuration/Skills checks and same-process resume cases. | Synthetic same-process reuse and per-turn permission override passed; a live authorized turn, clean-profile confirmation, and Windows 11 acceptance remain open. |
| 2 — workspace | Synthetic Edge UI suite covers project/chat navigation, drafts, attachments, changes, approvals, stop/recovery and RTL/LTR. The complete 39-checkpoint Moli UI suite now passes with live layout, including long-transcript auto-follow, manual scroll-away, and jump-to-latest. | Fixture coverage passed in Edge and Moli; real account, accessibility and target-window acceptance remain open. |
| 3 — sessions/configuration | SQLite schema/migration and ownership tests pass. Both installed App Server versions also passed isolated synthetic configuration/Rules/MCP inventory and Skills discovery/invocation tests. | Existing-user install/migration and comparison with the owner's actual Skills, Rules, hooks and MCP setup remain open. |
| 4 — measurement | Unit and fixture coverage for reported token events, quota, limits and model capability handling. The synthetic three-turn session also verified per-turn usage while switching chats and reusing a process. | Real-account usage capture and the comparable official IDE benchmark have not been run. |
| 5 — local intelligence | Local search, Git diff review, safe excerpts and test-result presentation have automated and fixture coverage. | Disposable real-repository coding acceptance has not been run. |
| 6 — resource/model | Admission, capacity, model/effort validation and no quota-based identity fallback are covered by tests. | Live model policy/budget acceptance and measured resource behavior remain open. |
| 7 — concurrency | Scoped run registry, conflict rejection and manual workflow DAG/handoff/queue behavior have unit and fixture coverage. | Concurrent execution is intentionally limited; 50/100-profile scale, worktree isolation and independent-job recovery acceptance remain open. |
| 8 — release | EXE and NSIS installer remain from `0af038e`. The frontend build succeeded at `af17140`, but Tauri could not link because `link.exe` is unavailable. The VSIX was repackaged from `af17140`; hashes are in `docs/VALIDATION.md`. | A fresh EXE/installer build, installer upgrade/uninstall data retention, Windows 11, signing, owner approval and public release remain open. |

## Build and automated evidence

- Native App Server integration: `official_token_measurement_uses_the_native_resume_checkpoint` passed separately against installed npm CLI `0.178.0` and VS Code CLI `0.179.0-alpha.5.1`. With each official binary, three turns stayed on one App Server PID, switched to a second thread, listed the project chats, read history, then resumed the first thread. Per-turn token usage remained 4 tokens in the local fixture. No account credentials were used; inference requests went only to the loopback fixture. The runtime suite passed 69 tests with 10 official-binary/sandbox cases ignored; Tauri `studio-v2` tests passed 10/10; formatting, Clippy with warnings denied, and the secret scan passed.
- The current official stable CLI `0.179.0` passed nine targeted native App Server integration cases, including catalog, read-only start, history/attachment/resume, Skills, usage checkpoints, MCP startup reporting, file approval, configuration/rules inventory, and explicit permission changes on a resumed thread. All used temporary Codex homes and local fixtures; see `docs/VALIDATION.md`.
- Native App Server probe: `cargo run --locked -p codex-runtime --example probe -- <codex.exe>` and the same command with `--thread-catalog` passed for both installed binaries. The first cold probe exceeded the prior 10-second startup deadline; the startup-only deadline is now 30 seconds. These probes used an isolated temporary `CODEX_HOME`, made no account request, and did not start a model turn.

- Environment: Windows 10 Enterprise x64, build 19045; Node/npm and Rust are available, but this session has no MSVC `link.exe`.
- Current CI: [run #28](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50321261098) reports frontend success, Ubuntu full-workspace Clippy failure (exit 101), cancelled Windows core, and skipped Windows preview. Source inspection found the test module referenced `MIB` after its production definition was scoped inside `normalize_memory`; local commit `4b87969` adds a test-scoped constant. `cargo fmt --all -- --check` and `git diff --check` pass. Local `cargo test`/Clippy stop before crate diagnostics because MSVC `link.exe` is missing. The fix has not yet been pushed or verified by CI; no fresh EXE or installer was produced.
- Full installer build and suite passed on `5640532`: TypeScript, desktop tests (76/76), extension tests (4/4), and secret scan (208 source paths). On `ace9b4b`, the access-mode enum rename was checked with the Tauri `studio-v2` tests, Clippy, formatting and fresh desktop/NSIS/VSIX builds. After runtime fix `deafd40`, the EXE, NSIS installer and VSIX were rebuilt from checkout `0af038e`.
- `cargo test --workspace --exclude codex-account-manager --locked`: 189 passed, 9 ignored. Ignored tests require an installed official Codex executable and/or supported sandbox behavior.
- `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --features studio-v2 --locked`: 10 passed, 0 failed after the access-mode cleanup.
- `cargo fmt --all -- --check`, Clippy with `-D warnings` for `codex-runtime` and desktop `studio-v2`, and desktop `studio-v2` feature build: passed.
- At `af17140`, the Vite production build passed with a 504.32 kB JavaScript chunk warning. The Tauri build then stopped at Rust linking because `link.exe` was not found; no new EXE or NSIS installer was produced. The existing EXE and installer retain the `0af038e` hashes. The VSIX was rebuilt from `af17140`.
- GitHub Actions [run #26](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50316830196): frontend passed, Ubuntu full-workspace Clippy failed, Windows core was cancelled, and Windows preview was skipped. No preview artifacts were produced.
- Synthetic UI: the complete Edge CDP suite passed, including explicit workflow draft transfer and no implicit dispatch. The complete 39-checkpoint Moli suite passed using `moli serve --realtime --scrollbars`; it includes bounded long-transcript auto-follow, a simulated user scroll away, and jump-to-latest. See `docs/VALIDATION.md` for detail.
- Production dependency audit: 0 advisories. Full npm audit: 11 advisories in the complete dependency tree, including development dependencies. The Vite build reports a 503.51 kB minified JS chunk warning.

Artifacts and checksums are recorded in `docs/VALIDATION.md`. They are local build outputs; no public GitHub release was published.

## Release blockers and next evidence

1. Push and verify the test-scoped `MIB` fix, get full-workspace Clippy and Windows CI green, provide the MSVC linker required by Tauri, and build a fresh Windows preview from `main`.
2. On Windows 10 and Windows 11 x64, install and upgrade in a disposable Windows user/VM. Verify account profiles, auth files, DPAPI vault, workspace database, settings, VS Code environments and logs are retained. Exercise uninstall without removing user data. Do not test this against the owner's active account store until the disposable path passes.
3. With a disposable account owned by the maintainer and installed official Codex, run the exact live-runtime and scratch-project cases in `engineering/v2/07-FUNCTIONAL-ACCEPTANCE-TESTS.md`. Record Codex/App Server/extension versions and sanitized outcomes only.
4. Compare effective Skills, Rules, MCP and policy with the installed Codex instance. Run the same-account conversation resume and ambiguous-dispatch recovery cases.
5. Complete bounded synthetic scale/worktree checks, benchmark representative tasks against the official IDE, arrange independent security review, then sign artifacts with a verifiable publisher identity.
6. Obtain explicit owner approval before publishing a GitHub release. This document and the built files are not that approval.

The V2 goal is **active and incomplete** until these acceptance items have evidence and the owner approves the release documentation.
