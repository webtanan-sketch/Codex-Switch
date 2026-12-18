# Codex Studio V2 acceptance status

Snapshot: 2026-12-18 · tested source commit `a4bbad6` · application version `0.1.8`.

This status maps the eight delivery gates in `engineering/v2/01-MASTER-ARCHITECTURE.md` to evidence currently available. It is an engineering record, not a release approval. A mock or fixture result never stands in for a live Codex account or a Windows installer acceptance.

## Gate status

| Gate | Current evidence | Status |
| --- | --- | --- |
| 0 — baseline | Windows 10 x64 workspace and Tauri tests, TypeScript, JS, credential scan, format and Clippy checks passed; existing account and DPAPI regressions are in the suites. | Automated checks passed; independent security review remains open. |
| 1 — runtime | Bounded stdio/fake-server tests pass. The installed Codex CLI `0.178.0` and VS Code bundled CLI `0.179.0-alpha.5.1` passed startup, empty-catalog, isolated configuration-inventory, and Skills invocation tests using temporary homes and a loopback Responses fixture. | A live authorized turn, same-scope resume, and confirmation on a clean Windows profile remain open. |
| 2 — workspace | Synthetic Edge UI suite covers project/chat navigation, drafts, attachments, changes, approvals, stop/recovery and RTL/LTR; Moli covers most scenarios but its long-transcript geometry assertion timed out. | Fixture coverage passed in Edge; real account, accessibility and target-window acceptance remain open. |
| 3 — sessions/configuration | SQLite schema/migration and ownership tests pass. Both installed App Server versions also passed isolated synthetic configuration/Rules/MCP inventory and Skills discovery/invocation tests. | Existing-user install/migration and comparison with the owner's actual Skills, Rules, hooks and MCP setup remain open. |
| 4 — measurement | Unit and fixture coverage for reported token events, quota, limits and model capability handling. | Real usage capture and the comparable official IDE benchmark have not been run. |
| 5 — local intelligence | Local search, Git diff review, safe excerpts and test-result presentation have automated and fixture coverage. | Disposable real-repository coding acceptance has not been run. |
| 6 — resource/model | Admission, capacity, model/effort validation and no quota-based identity fallback are covered by tests. | Live model policy/budget acceptance and measured resource behavior remain open. |
| 7 — concurrency | Scoped run registry, conflict rejection and manual workflow DAG/handoff/queue behavior have unit and fixture coverage. | Concurrent execution is intentionally limited; 50/100-profile scale, worktree isolation and independent-job recovery acceptance remain open. |
| 8 — release | Windows 10 x64 EXE, NSIS installer and VSIX were built and hashed. | Installer upgrade/uninstall data retention, Windows 11, signing, owner approval and public release remain open. |

## Build and automated evidence

- Native App Server probe: `cargo run --locked -p codex-runtime --example probe -- <codex.exe>` and the same command with `--thread-catalog` passed for both installed binaries. The first cold probe exceeded the prior 10-second startup deadline; the startup-only deadline is now 30 seconds. These probes used an isolated temporary `CODEX_HOME`, made no account request, and did not start a model turn. Runtime crate tests passed 68/68 executable cases (9 ignored); formatting and Clippy with warnings denied passed.

- Environment: Windows 10 Enterprise x64, build 19045; Node/npm, Rust MSVC and Windows SDK environment.
- `npm run typecheck`; `npm test` (desktop 76/76, extension 4/4); `npm run check:secrets` (206 source paths): passed.
- `cargo test --workspace --exclude codex-account-manager --locked`: 188 passed, 9 ignored. Ignored tests require an installed official Codex executable and/or supported sandbox behavior.
- `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --features studio-v2 --locked`: 10 passed, 0 failed.
- `cargo fmt --all -- --check`, Clippy with `-D warnings`, and desktop `studio-v2` feature check: passed.
- Synthetic UI: the complete Edge CDP suite passed, including explicit workflow draft transfer and no implicit dispatch. Moli passed the workflow/transfer and earlier UI scenarios; its scroll-geometry assertion at the long-transcript case timed out. See `docs/VALIDATION.md` for detail.
- Production dependency audit: 0 advisories. Full npm audit: 11 advisories in the complete dependency tree, including development dependencies. The Vite build reports a 503.51 kB minified JS chunk warning.

Artifacts and checksums are recorded in `docs/VALIDATION.md`. They are local build outputs; no public GitHub release was published.

## Release blockers and next evidence

1. On Windows 10 and Windows 11 x64, install and upgrade in a disposable Windows user/VM. Verify account profiles, auth files, DPAPI vault, workspace database, settings, VS Code environments and logs are retained. Exercise uninstall without removing user data. Do not test this against the owner's active account store until the disposable path passes.
2. With a disposable account owned by the maintainer and installed official Codex, run the exact live-runtime and scratch-project cases in `engineering/v2/07-FUNCTIONAL-ACCEPTANCE-TESTS.md`. Record Codex/App Server/extension versions and sanitized outcomes only.
3. Compare effective Skills, Rules, MCP and policy with the installed Codex instance. Run the same-account conversation resume and ambiguous-dispatch recovery cases.
4. Complete bounded synthetic scale/worktree checks, benchmark representative tasks against the official IDE, arrange independent security review, then sign artifacts with a verifiable publisher identity.
5. Obtain explicit owner approval before publishing a GitHub release. This document and the built files are not that approval.

The V2 goal is **active and incomplete** until these acceptance items have evidence and the owner approves the release documentation.
