# Codex Studio V2 acceptance status

Snapshot: 2026-12-20 · validated code commit `bdc5b2d` · CI Windows preview run `50658559993` · GitHub Pages deployment `50658559265` · application version `0.1.8`.

This status maps the eight delivery gates in `engineering/v2/01-MASTER-ARCHITECTURE.md` to evidence currently available. It is an engineering record, not a release approval. A mock or fixture result never stands in for a live Codex account or a Windows installer acceptance.

Older ignored per-run preview downloads were removed after checksum verification on 2026-12-20. Historical local paths below are retained as audit context; only the newest verified preview is present locally.

## Scoped workspace-write mode — CI verified (2026-12-20)

Workspace Write is an explicit opt-in and starts disabled. It is exclusive with read-only, file-review and Full Access modes. The runtime starts the official App Server with `workspaceWrite`, sends a turn policy limited to the selected project with network access disabled, and requires the returned policy to match. Mismatches and any extra writable root are rejected. The existing per-action approval UI remains required; no session-wide approval is added.

- Local desktop tests passed 81/81, VS Code extension tests passed 4/4, and typecheck, production build, full Moli 1.1.30 UI suite, Rust formatting and `git diff --check` passed.
- GitHub Actions [run 50658559993](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50658559993) passed Windows and Ubuntu core, frontend and Windows preview, including the new Windows admission regression for Workspace Write exclusivity. GitHub Pages [run 50658559265](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50658559265) passed.
- The Windows preview built the standalone EXE, x64 NSIS installer and VSIX, generated a SHA-256 manifest and passed the synthetic install/uninstall preservation smoke. Downloaded files and independent hashes are recorded in `docs/VALIDATION.md`; the EXE and installer are unsigned.
- C01 real-account acceptance, Windows 11 acceptance, real-profile migration and comparison with the owner's actual configuration remain open.

## Scoped command approval — CI verified (2026-12-20)

When file review is explicitly enabled, Studio now displays supported native command approval requests with their command, project-relative working directory and safe reason. The user can deny or allow that execution once. Incomplete or sensitive command text, a working directory outside the selected project, an unsafe path, and unsupported approval kinds are declined without a prompt. The working directory is checked again when the user approves. No session-wide command grant is offered.

- Moli 1.1.30 full UI suite passed with synthetic command allow/deny and existing file-review scenarios. `npm.cmd test` passed 81/81, `npm.cmd run typecheck` passed, and the desktop production build passed.
- GitHub Actions [run 50648266048](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50648266048) passed Linux and Windows core, Clippy, workspace tests, all nine official stable Codex CLI `0.179.0` App Server checks, frontend, Windows desktop packaging, and the synthetic install/uninstall preservation smoke. Windows runtime tests include scoped one-time allow/deny, out-of-project and sensitive-command rejection, and revalidation of a working directory before approval.
- Artifact `17375213243` is 13,919,656 bytes with archive digest `sha256:5ad17ee0e5fe05533254f2cfe528d847d4a627a91a28303bf030dda2b72298d7`. The downloaded EXE (22,249,984 bytes), x64 NSIS installer (5,746,284 bytes) and VSIX (10,854 bytes) each independently match `SHA256SUMS.txt`: `a7bb4f9660be71c3e39d01a3aaec381d7505c45e5111863218be1e053d842c83`, `1a2d6ae07921ca2722a548d7d0f109a7f8e5e8a3e2671c1cda70b28da8d6d690`, and `b6c8e5f086b6521e5790309aa4d1578a3dfbdc582897661448fe3ce93260e259`, respectively. The VSIX reports version `0.1.8`, publisher `webtanan`; EXE and installer Authenticode status is `NotSigned`.
- GitHub Pages deployment [run 50648264650](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50648264650) passed. This remains a preview artifact, not a public release or Windows 10/11 client acceptance.

## Daily command-log archive — CI verified (2026-12-20)

Commit `e1dbfb3` groups retained command logs by the user's local calendar day and orders entries newest first. Each command's timestamp stays visible as local time; archived output remains paged and rendered as plain text. The existing opt-in, profile/project scope, DPAPI encryption and retention limit remain in force.

- Local Windows checks passed: Node 81/81, TypeScript/Vite production build, Moli 1.1.30 full UI suite with a two-day fixture, `git diff --check`, and the secret scan (213 source paths).
- GitHub Actions [run 50581914289](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50581914289) passed frontend, Ubuntu/Windows core and Windows preview. GitHub Pages deployment [run 50581912930](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50581912930) passed.
- The Windows preview job built the standalone EXE, NSIS installer and VSIX, generated the SHA-256 manifest and passed the synthetic install/uninstall preservation smoke. All three extracted files were independently matched to the manifest; paths and hashes are in `docs/VALIDATION.md`. GitHub artifact ID and archive digest could not be retrieved after an API timeout. The preview is unsigned and no public release was published.

## Project account binding safety — Moli fixture verified (2026-12-20)

The Moli fixture now opens a project whose saved default points to a disabled account while another account remains enabled. The Workspace reports the saved account as unavailable, leaves the selector blank, and makes no scope-status, authorization, or default-binding request for the other account. This verifies that a disabled binding blocks Studio instead of silently changing identity. The fixture uses synthetic accounts and does not establish live-account acceptance.

- `npm.cmd test`: 81/81 passed. The full Moli 1.1.30 UI suite passed, including the new disabled-default scenario and the existing explicit authorization/reopen flow.
- CI [run 50587896088](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50587896088) passed frontend, Ubuntu/Windows core, the official stable App Server integration, and Windows preview. The unsigned EXE, x64 NSIS installer and VSIX were downloaded and all three hashes matched the CI manifest; see `docs/VALIDATION.md` for sizes and hashes.
- C01 real-account scratch-project acceptance, Windows 11 acceptance, real-profile migration, and account/configuration comparison remain open.

## Synthetic profile-catalog scale — CI verified (2026-12-20)

Commit `370f905` added a Windows CI measurement for 50 and 100 synthetic account profiles. On the Windows Server 2025 x64 runner, 100 reads of the local state catalog measured p50/p95 of `0.295/0.338 ms` at 50 profiles and `0.587/0.644 ms` at 100. The test also verified unique profile IDs, persisted reorder/disable behavior, and preservation of the active identity and current auth bytes. The test ran against a temporary synthetic account store; it did not inspect or change the installed user's profiles.

- CI [run 50591924573](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50591924573) passed the full matrix and Windows preview; Pages [run 50591923248](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50591923248) passed. Artifact files and independent SHA-256 results are listed in `docs/VALIDATION.md`.
- This result covers profile-catalog read latency only. It does not close 1,000 queued mock jobs, worktree isolation/collision, bounded-memory, resource-use, fairness, or Windows 10/11 client acceptance.

## Safe chat Markdown — CI verified (2026-12-19)

Commit `f63f593` is on `main`; GitHub Actions run [#47](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50518472076) and GitHub Pages deployment [#98](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50518471585) both succeeded. `react-markdown` with GFM and `rehype-sanitize` renders assistant prose with raw HTML disabled. Remote images are shown as alt text only; only explicit HTTP(S) links without user-info are clickable, and the Tauri opener permission is scoped to HTTP(S). Existing copyable LTR code blocks remain intact. The Markdown renderer is split into a lazy chunk.

- Desktop production build passed with Vite `6.4.6`; Node suite passed 81/81; the full Moli UI flow passed; `cargo fmt --all -- --check` passed. CI run `50587896088` passed Ubuntu and Windows core, all nine official Codex CLI `0.179.0` App Server integrations, the updated handshake test, Windows native build, VSIX packaging and install/uninstall preservation smoke. Local Rust linking is unavailable because MSVC `link.exe` is missing.
- `npm audit --omit=dev` reports 0 vulnerabilities. The full audit reports 7 moderate advisories, all through development-only `@vscode/vsce` packaging dependencies; the previous critical Vite advisory is cleared. The production JS entry is 506.05 kB minified, with the Markdown renderer isolated in its own 174.95 kB chunk.
- Local Rust `cargo check -p codex-account-manager --features studio-v2` could not compile because MSVC `link.exe` is absent in this shell; CI's Windows native build passed. The Moli fixture verifies URL filtering and click routing, not launching a real system browser from the installed application.
- Windows preview artifact ID `17321389947`, size 13,917,063 bytes, archive digest `sha256:4e6df39c2914d1e3e1685c6e44cc4973aa1cec78301346c4fe5cd82f63c2b228`. The archive was not downloaded locally, so its per-file manifest hashes have not been independently checked here. This remains an unsigned preview; no public GitHub release was published.

## Gate status

| Gate | Current evidence | Status |
| --- | --- | --- |
| 0 — baseline | Account and DPAPI regressions remain in the suites. GitHub Actions [run 50587896088](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50587896088) passed Ubuntu core, Windows core, frontend, and Windows preview for `7a2fc45`. | Automated CI is green; independent security review remains open. |
| 1 — runtime | Windows path checks canonicalize both absolute paths. All nine official CLI `0.179.0` App Server integration tests passed in run `50658559993`; workspace-write policy matching, network denial, extra-root rejection and turn policy payload have runtime coverage. | Synthetic same-process reuse, native history/resume, one-time scoped approval and per-turn permission override passed; a live authorized turn, clean-profile confirmation, and Windows 11 acceptance remain open. |
| 2 — workspace | Synthetic Edge and Moli UI suites cover project/chat navigation, drafts, attachments, changes, command/file approvals, stop/recovery, RTL/LTR, workspace-write opt-in and mode exclusivity. Moli also verifies disabled project bindings block without selecting another account, daily command-log grouping, long-transcript scrolling and safe Markdown. | Fixture coverage passed; real account, accessibility, native browser handoff and target-window acceptance remain open. |
| 3 — sessions/configuration | SQLite schema/migration and ownership tests pass. Both installed App Server versions also passed isolated synthetic configuration/Rules/MCP inventory and Skills discovery/invocation tests. | Existing-user install/migration and comparison with the owner's actual Skills, Rules, hooks and MCP setup remain open. |
| 4 — measurement | Unit and fixture coverage for reported token events, quota, limits and model capability handling. The synthetic three-turn session also verified per-turn usage while switching chats and reusing a process. | Real-account usage capture and the comparable official IDE benchmark have not been run. |
| 5 — local intelligence | Local search, Git diff review, safe excerpts and test-result presentation have automated and fixture coverage. | Disposable real-repository coding acceptance has not been run. |
| 6 — resource/model | Admission, capacity, model/effort validation and no quota-based identity fallback are covered by tests. | Live model policy/budget acceptance and measured resource behavior remain open. |
| 7 — concurrency | Scoped run registry, conflict rejection and manual workflow DAG/handoff/queue behavior have unit and fixture coverage. CI measured 50/100 synthetic profile catalog reads on Windows Server 2025. | The catalog read measurement passed; 1,000 queued jobs, worktree isolation/collisions, resource bounds, fairness and independent-job recovery acceptance remain open. |
| 8 — release | Run `50658559993` rebuilt the standalone EXE, x64 NSIS setup, VSIX and SHA-256 manifest; all three downloaded files independently match the manifest. The same run passed the synthetic install/uninstall preservation smoke; see `docs/VALIDATION.md`. | Artifacts are unsigned. Real-profile migration and Windows 10/11 client acceptance, owner approval and public release remain open. |

## Build and automated evidence

- Native App Server integration: `official_token_measurement_uses_the_native_resume_checkpoint` passed separately against installed npm CLI `0.178.0` and VS Code CLI `0.179.0-alpha.5.1`. With each official binary, three turns stayed on one App Server PID, switched to a second thread, listed the project chats, read history, then resumed the first thread. Per-turn token usage remained 4 tokens in the local fixture. No account credentials were used; inference requests went only to the loopback fixture. The runtime suite passed 69 tests with 10 official-binary/sandbox cases ignored; Tauri `studio-v2` tests passed 10/10; formatting, Clippy with warnings denied, and the secret scan passed.
- The current official stable CLI `0.179.0` passed nine targeted native App Server integration cases, including catalog, read-only start, history/attachment/resume, Skills, usage checkpoints, MCP startup reporting, file approval, configuration/rules inventory, and explicit permission changes on a resumed thread. All used temporary Codex homes and local fixtures; see `docs/VALIDATION.md`.
- Native App Server probe: `cargo run --locked -p codex-runtime --example probe -- <codex.exe>` and the same command with `--thread-catalog` passed for both installed binaries. The first cold probe exceeded the prior 10-second startup deadline; the startup-only deadline is now 30 seconds. These probes used an isolated temporary `CODEX_HOME`, made no account request, and did not start a model turn.

- Environment: Windows 10 Enterprise x64, build 19045; `Codex Account Manager 0.1.8` is already installed. Node/npm and Rust are available, but this session has no MSVC `link.exe`; no in-place upgrade was run against the active user profile.
- Current CI: [run 50581914289](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50581914289) passed Ubuntu/Windows core, frontend and Windows preview for `e1dbfb3`. It passed formatting, Clippy, workspace tests, the official stable Codex App Server checks, the EXE/NSIS/VSIX build, and the synthetic install/uninstall preservation smoke. Local `cargo fmt --all -- --check`, `git diff --check`, and secret scan pass. Local Cargo check could not compile because MSVC `link.exe` is unavailable in this shell.
- Run #47 uploaded the standalone EXE, NSIS setup, VSIX and `SHA256SUMS.txt`; artifact ID `17321389947`, size 13,917,063 bytes, archive digest `sha256:4e6df39c2914d1e3e1685c6e44cc4973aa1cec78301346c4fe5cd82f63c2b228`. The archive was not downloaded locally, so per-file hashes were not independently checked. No public release was published.
- GitHub Pages build/deployment [run #98](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50518471585) for `f63f593` completed successfully.
- Run #46 uploaded the standalone EXE, NSIS setup, VSIX and `SHA256SUMS.txt`; artifact ID `17319382143`, size 13,648,125 bytes, archive digest `sha256:0c8734e84a5439d285a502051749b239a1a99f8319745d3267c1407b291763cd`. The archive was not downloaded locally, so the manifest's individual hashes have not been independently checked here. The locally downloaded and individually verified files from run #37 remain under the ignored `release-artifacts/run-37-v2-preview-2026-12-19/` directory; they are older unsigned preview artifacts, not a public release.
- Full installer build and suite passed on `5640532`: TypeScript, desktop tests (76/76), extension tests (4/4), and secret scan (208 source paths). On `ace9b4b`, the access-mode enum rename was checked with the Tauri `studio-v2` tests, Clippy, formatting and fresh desktop/NSIS/VSIX builds. After runtime fix `deafd40`, the EXE, NSIS installer and VSIX were rebuilt from checkout `0af038e`.
- `cargo test --workspace --exclude codex-account-manager --locked`: 189 passed, 9 ignored. Ignored tests require an installed official Codex executable and/or supported sandbox behavior.
- `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --features studio-v2 --locked`: 10 passed, 0 failed after the access-mode cleanup.
- `cargo fmt --all -- --check`, Clippy with `-D warnings` for `codex-runtime` and desktop `studio-v2`, and desktop `studio-v2` feature build: passed.
- At `af17140`, the Vite production build passed with a 504.32 kB JavaScript chunk warning. The Tauri build then stopped at Rust linking because `link.exe` was not found; no new EXE or NSIS installer was produced. The existing EXE and installer retain the `0af038e` hashes. The VSIX was rebuilt from `af17140`.
- GitHub Actions [run #26](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50316830196): frontend passed, Ubuntu full-workspace Clippy failed, Windows core was cancelled, and Windows preview was skipped. No preview artifacts were produced.
- Synthetic UI: the complete Edge CDP suite passed, including explicit workflow draft transfer and no implicit dispatch. The Moli suite passed using `moli serve --realtime --scrollbars`; it includes bounded long-transcript auto-follow, a simulated user scroll away, jump-to-latest, and the safe Markdown checks. See `docs/VALIDATION.md` for detail.
- Current local dependency audit: 0 production advisories; 7 moderate advisories remain only in the development-only `@vscode/vsce` packaging chain. Vite is locked at patched `6.4.6`; the production build reports a 506.05 kB main JS chunk and a separate 174.95 kB Markdown chunk.

Artifacts and checksums are recorded in `docs/VALIDATION.md`. They are local build outputs; no public GitHub release was published.

## Release blockers and next evidence

1. On disposable Windows 10 and Windows 11 x64 environments, install and upgrade the latest verified package. Verify account profiles, auth files, DPAPI vault, workspace database, settings, VS Code environments and logs are retained; uninstall must leave user data intact. The current Windows 10 profile already has version 0.1.8, so it was not overwritten.
2. With a disposable maintainer-owned Codex account and installed official Codex, run the live-runtime and scratch-project cases in `engineering/v2/07-FUNCTIONAL-ACCEPTANCE-TESTS.md`. Record versions and sanitized outcomes only.
3. Compare effective Skills, Rules, MCP, hooks and policy with the installed Codex instance. Run same-account conversation resume and ambiguous-dispatch recovery cases.
4. Complete bounded scale/worktree checks, benchmark representative tasks against the official IDE, arrange independent security review, and sign artifacts with a verifiable publisher identity.
5. Obtain explicit owner approval before publishing a GitHub release. This document and the built files are not that approval.

The V2 goal is **active and incomplete** until these acceptance items have evidence and the owner approves the release documentation.
