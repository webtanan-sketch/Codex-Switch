# Webtanan Codex Studio V2 — Master engineering specification

**Development specification — owner-authorized public baseline (2026-12-10).** This file is currently public; future confidential material must remain outside public Git history.

- Baseline: `webtanan-sketch/Codex-Switch`, `main` at `e9d5477df8f657dfcb4d89b463140b8cdbbfa878`, version `0.1.8` (2026-12-10).
- Target: Windows 10/11 x64; incremental extension of the existing Rust + Tauri + React/TypeScript application. Working product name is provisional.
- Status: proposed requirements, not implemented or independently benchmarked. Owner approval is required for scope changes, credential migration, production releases, and irreversible operations.

## 1. Product outcome and boundaries

Build a local-first, interactive software-development workspace that preserves the user's established Codex workflows, while measuring and reducing avoidable cloud inference. Users can select a repository and authorized identity, chat in Persian or English, attach files or screenshots, run coding tasks, review diffs, execute local tests, manage approvals, and reopen conversations. Local deterministic processing is preferred when it improves efficiency without sacrificing correctness.

Non-goals: reimplementing OpenAI authentication or model inference, intercepting undocumented traffic, forging client identity, redistributing credentials, bypassing quotas or regional/security restrictions, switching identities to continue an exhausted quota, or promising byte-for-byte IDE parity for features that are not exposed by official interfaces. Do not send code or sensitive project content to an unauthorized identity/provider. Respect organizational policies and service terms. A registered profile is not permission to use another person's subscription.

## 2. Baseline audit and reuse plan

| Existing component | Reuse / required change |
|---|---|
| `crates/account-core/src/service.rs` | Retain atomic auth transaction, recovery journal, profile isolation, disabled profiles and newest-credential safeguards; keep secrets out of new workspace database. |
| `crates/account-core/src/system.rs` | Reuse native executable resolution and sanitized child environment; create a dedicated long-lived runtime adapter, separate from account switching. |
| `crates/account-core/src/usage.rs` | Preserve read-only quota adapter; extract reusable bounded protocol primitives only after tests. Its short-lived quota connection is NOT the interactive runtime; do not reuse temporary access-token homes for inference. |
| `crates/account-core/src/automation.rs` | Preserve notification deduplication; replace quota-exhaustion identity rotation with pause, notification and authorized same-identity recovery. Migrate saved settings explicitly and test legacy settings. |
| `apps/desktop/src-tauri/src/monitor.rs` | Sequential quota polling has a ~55-second refresh-due condition, with completion of the previous cycle required. Separate monitoring from execution; reduce requests for idle/disabled profiles and use explicit status and supported events. Respect authorization, backoff and regional restrictions; never use polling to discover a way around a limit. |
| `crates/profile-vault` / `crates/codex-auth` | Keep current-user DPAPI, stable identity matching and opaque payload preservation. Identity hints are not authorization. |
| `crates/vscode-ipc`, `apps/vscode-extension` | Retain metadata-only companion; coordinate ownership/handoff without reading credential stores or adding command execution over the existing pipe. |
| `apps/desktop/src` | Preserve account dashboard, Persian RTL, notification settings, usage table, recovery and existing workflows. Add Workspace as a distinct route. |
| `docs/VALIDATION.md` | Recorded 69 Rust and 8 JS tests for 0.1.8; treat as reported baseline, rerun locally before implementation. |

Before changes: inspect the latest HEAD, dirty state, package versions, CLI help and supported schemas (0.174.0 was recorded for 0.1.8, not assumed current). Record any differences. No live credentials in tests, screenshots, issue trackers, CI logs or fixtures.

## 3. Architecture and data flow

```text
Tauri + React desktop shell (RTL/LTR)
  -> typed commands/events + permission checks
Rust application services
  -> project catalog / job queue / session catalog / approvals
  -> model policy / context budget / telemetry / resource governor
  -> official Codex runtime adapter (local stdio JSON-RPC)
       -> native codex app-server process in authorized runtime scope
       -> local shell, files, tools, Skills/MCP according to Codex policy
       -> authorized cloud model or supported local provider
  -> deterministic local tools: Git, search, syntax index, test summaries
  -> isolated SQLite metadata and artifact storage
Existing account core / DPAPI vault (credential trust boundary)
```

Keep the public API of existing crates stable where possible. Add a small number of cohesive crates first (`codex-runtime`, `workspace-core`, optionally `local-intelligence`); split only when boundaries and tests justify it. Avoid a large set of empty micro-crates. Use an internal typed transport and a versioned UI event schema. All secrets remain Rust-side/official runtime-side; the frontend receives safe metadata. No public network listener; use local stdio for MVP. Never pass arbitrary executable paths or raw shell command strings across an unrestricted Tauri command boundary.

### 3.1 Runtime integration

Use the official App Server for rich interaction, not a screen scraper or unofficial endpoint. Retain `codex exec --json` / supported SDK as optional headless job integrations after parity testing. At startup probe native CLI version, initialization handshake and capabilities. Generate/validate protocol types from the installed or pinned official schema where supported. Maintain a tested version matrix; hide unsupported controls and display actionable upgrade messages. Do not assume latest online docs equal installed version.

Protocol candidates to validate against the target binary: `initialize`/`initialized`, `thread/start`, `thread/list`, `thread/read`, `thread/resume`, `turn/start`, `turn/steer`, `turn/interrupt`, `model/list`, `skills/list`, `config/read`, `mcpServerStatus/list`, token usage and compaction operations. Handle server requests for approval with explicit UI decisions, correlate request IDs, stream item/turn events, and process unknown fields compatibly. Do not treat unknown event or unrecognized permission as approval. Handle partial UTF-8/lines, malformed frames, duplicate IDs, out-of-order notifications, large bounded frames, process death, cancellation, timeout and backpressure. Drain stderr separately with redaction, never log raw RPC payloads by default. Keep the runtime independent of quota monitor and ensure clean child-process teardown.

### 3.2 Runtime scopes and identity

A scope binds authorized identity, workspace/provider, canonical home, binary/version, configuration fingerprint and effective policy. Shared home mode may expose existing sessions/config when official runtime supports it; default to one writer per thread and exclusive ownership where required. Provide explicit handoff between VS Code and Studio, no concurrent mutation of the same session and no silent global auth replacement while a turn is active. Isolated mode creates authorized independent runtimes with explicit non-secret configuration inheritance; never clone raw credentials, token caches or session files into unrelated homes. Same-account refresh conflicts must fail safely; do not rely on timestamps alone. Use official login/refresh operations, not undocumented token endpoints.

A quota, spend, permission, unsupported-region or account restriction pauses/rejects work under the affected scope. No automatic account rotation, IP changes, retries intended to defeat restrictions, or cross-identity continuation to bypass limits. Authorized independent users/projects may have separate scopes; model selection operates only within available permitted capacity. Commercial scaling uses an authorized organization/API capacity plan, with budget controls and no pooled personal subscriptions. Test 50/100 synthetic profile records offline, not 50 live identities. Do not make a claim about a safe number of accounts per IP.

## 4. Functional requirements — interactive workspace

- **Project catalog:** add/open folder; canonical path, Git root, branch, dirty status and trust indicator; recent projects; multi-project tabs. Detect missing directories, non-Git repositories, worktrees, symlinks/reparse points, UNC paths and long paths. Never trust a repo automatically because it was opened before.
- **Chat and threads:** new thread, list/search/filter, rename/archive if supported, reopen, explicit resume; streaming user/assistant/tool items, status, timestamps, code blocks, markdown, code diff, task list and errors. Persist drafts and unsent attachments locally. Show active project, identity, model, effort, context and sandbox policy. Allow stop, steer (if supported), queued follow-up and explicit retry. Never pretend that local archive implies server-side deletion.
- **Attachments:** multi-file picker, image picker, drag/drop, clipboard paste, previews, remove before send, attachment status, accessible labels. Use native image input types when supported. For other local files provide explicit user-selected references and authorized local reads, not indiscriminate uploads. Canonicalize paths and validate symlinks, size/MIME, dimensions, decoding and file existence. Bound images and file extracts; keep original locally. Warn before exposing content outside the selected workspace or sensitive material. Support `@` path autocomplete and `$` skill picker as UI conventions, mapped to supported protocol inputs; show actual selected context.
- **Tooling:** integrated terminal or structured command view, live stdout/stderr with local full logs, command approval dialogs and clear exit codes. File tree/editor (Monaco optional), diff review, generated file opening, test results and optional local web preview (loopback only, opt-in, no remote page scripts accessing privileged bridge). Do not implement shell execution via untrusted markdown links or renderer HTML.
- **UX:** preserve account manager and existing screens. Left: projects/threads; middle: timeline and composer; right optional context, usage, files, tasks. Support split panes, keyboard shortcuts, dark/light themes, RTL/LTR mixed code and text, IME, clipboard, accessible focus and screen-reader labels. Avoid faux percentages for tasks; show actual phase and elapsed time. Design at 760/1120/1440 px, test reduced width and high-DPI Windows. Virtualize long transcripts and terminal logs. Local language settings persist.

## 5. Existing skills, rules, hooks and MCP compatibility

Do not assume user-installed skills are limited to one folder. Discover effective configuration via official runtime for the selected project/home and version. Inspect global and repository instruction precedence (`AGENTS.md`, `AGENTS.override.md`, configured fallbacks), `.agents/skills`, supported `CODEX_HOME` skill locations, configured extra roots, project config, rules, hooks, MCP, plugin and subagent availability. Do not automatically copy all config, plugin credentials, API keys, auth.json or entire directories. Provide a dry-run inventory with source, scope, trust state, enabled state, compatibility, missing dependencies and explicit consent before any import/change.

Shared environment: use existing home only after ownership and trust checks; isolated environment: map or explicitly import approved non-secret rules and skill paths, preserving precedence and filesystem constraints. Resolve conflicts without silently overriding organizational restrictions or installed token-saving rules. Support native progressive skill discovery; avoid appending full `SKILL.md` content for every request. Honor explicit user selection and show missing or blocked capabilities. Never execute arbitrary skill scripts or hooks during inventory. MCP configuration can reference environment secrets; redact config and do not duplicate them. Tools from external sources are untrusted data; approval and sandbox requirements remain effective. IDE-specific APIs (editor selection, extension-only tools, certain plugins) may require an explicit adapter or remain unsupported; list gaps honestly.

Parity acceptance: on the user's actual Windows installation, compare effective instructions, available skills, MCP status and a representative token-saving workflow against the official IDE. Test with synthetic fixtures first, then user-authorized read-only inventory. Do not claim parity until verified.

## 6. Local-first and token efficiency

The model may need source code, task context, images and tool results to reason correctly; executing local commands does not itself consume model tokens, but model-visible output does. A thin App Server client cannot intercept or rewrite all internal tool/model exchanges. Never promise that only final results leave the machine or silently alter the native protocol. Provide meaningful transmission controls at the boundaries we own, documented local tools, approved skills/MCP integration and explicit provider selection.

### 6.1 Deterministic local intelligence

- Stage A: canonical file catalog, Git tracked/ignored status, `git diff`, `rg` (or Rust equivalent), exact hashes (BLAKE3 or equivalent), file size/mtime and selective excerpts. Ignore `.git`, generated outputs, dependency caches, secret files and user-denied paths. Respect `.gitignore` but do not assume it is a security policy.
- Stage B: incremental symbol/syntax index using language-aware parsers (Tree-sitter where useful), SQLite FTS5, dependency hints, LSP integration where available, and optional Graphify adapter only if already installed and explicitly enabled. Detect stale indexes, parse errors and language limitations; preserve fallback to source. Index only changed files; invalidate on commit, branch change, toolchain/config changes, path rename and relevant environment changes.
- Stage C: local test/build/log adapters return counts, exit status, failing test IDs, relevant stack traces and paths. Keep complete logs locally, allow targeted detail requests, never hide warnings or failure status. Do not cache side-effectful commands. Cache only proven deterministic results keyed by source/config/dependency/tool versions and validated environment; a failing or stale cache is never a success.
- Stage D: task checkpoint with objective, constraints, files changed, git base/diff, decisions, tests and outstanding issues. Prefer structured records to repeatedly sending full chat. Use official compaction only if supported and requested/policy-triggered; preserve full local history separately and do not discard acceptance criteria. Compaction itself may cost tokens. No secret content in checkpoint summaries.

### 6.2 Model policy and measurement

Profiles: Eco, Balanced, Deep, plus Manual override. Query supported model/effort capabilities and available authorized entitlements. Default routing deterministic (task type, scope, risk, user preference, recent failures, estimated context). No extra cloud classification call for simple tasks. Escalate from a lightweight model only when needed and permitted; never select a model or identity to evade a restriction. Use high effort for genuinely high-risk architecture/security tasks, not every request. Confirm model/effort switch when it affects user constraints. Unknown model/effort = explicit unsupported, not silent substitution. Prefer one agent by default; spawn specialists only for independent high-value tasks. Track total consumption across child tasks.

Show reported input/output/cached/reasoning/total tokens when provided; context estimate vs official actual must be labeled. Track per thread, turn and project with provider/model/time and budget. Do not equate token count with subscription credits; display reported quota separately. Handle missing fields, cumulative vs delta counters, reset, duplicates and schema changes. Estimator approximate, especially images and tools. Use official token events if available; no proxy inspection of credentials or private requests. Warn at a user-set budget and pause at explicit limits where supported; in-flight native turns may exceed estimates before a safe stop. Never claim hard provider-side billing enforcement from a UI estimate.

### 6.3 Optional local model provider

Detect CPU, RAM, GPU/VRAM, available disk, OS and runtime capability. Optional official local-provider adapter (e.g. installed Ollama/LM Studio when supported) with explicit opt-in, local-only defaults, visible model identity and quality warnings. Run capability/latency tests before recommending a model; do not auto-download large weights or route private code externally. Prefer deterministic tools over local LLM for indexing and calculations. Local LLM may assist summary/draft/classification; never use unverified summaries as sole evidence for critical edits. Treat unsupported tool calling or low-quality output as a reason to ask for review, not silently use cloud without consent. Provider switch across a thread is supported only when officially compatible and authorized; otherwise create a new thread with user-approved context for non-quota reasons.

## 7. Persistence, recovery and concurrency

Proposed SQLite tables (versioned migrations): projects, runtime_scopes (no credentials), threads (native thread IDs, scope, cwd, timestamps), turns (client intent, native IDs, status), events (bounded sequence, dedup key, type, metadata), attachments (path/size/hash/consent, retention), jobs (priority, dependency, scope, state), checkpoints, approvals, token_ledger, artifact_index, settings, migration_history. Store full transcripts only where needed and with explicit retention, protect directories with current-user ACL, consider encrypted content at rest for sensitive data, no auth data in SQLite. Avoid embedding large outputs; separate bounded local artifact storage. Use WAL with appropriate durability settings, transactions, integrity checks, tested migration/backups and secure cleanup. Handle disk full and corruption; fail closed rather than recreate over data silently. Keep native session store authoritative for official resume.

Turn/job states: draft -> queued -> starting -> running -> awaiting_approval -> running -> completed/failed/interrupted; separate paused_quota, paused_policy, paused_user, recovery_required, cancelled. Record intent before dispatch and reconcile native IDs after dispatch. A crash between execution and acknowledgement is ambiguous; inspect state, native thread, Git diff and test effects before resuming; never automatically repeat a destructive command. User can review partial artifacts and decide on explicit retry. Save/checkpoint before shutdown and after meaningful transitions. Resume same authorized scope/thread through official interfaces; if unsupported, retain transcript read-only and use an explicitly approved non-quota recovery path. Do not automatically import sessions from other identities.

Multi-project scheduling: bounded queue, dependency DAG, one writer per thread/worktree, cooperative cancellation, fair resource budgets and per-scope allowed concurrency. No fixed 50 simultaneous processes. Default one active coding job; increase after resource and workload tests. Git worktree per independent writing job, branch naming and canonical base; no shared working-tree writes; explicit merge/rebase/conflict review. No auto push to main, deployment, force reset, destructive migrations or spending without user permission. Read-only jobs can share validated snapshots. Test child process termination, Windows Job Objects (if compatible with runtime/sandbox), process trees, orphan cleanup, memory/CPU pressure, disk free space, thermal/GPU pressure when available. Start processes on demand, reclaim idle resources after safe closure, respect provider concurrency and limits.

## 8. Security, privacy and trust boundaries

Maintain DPAPI vault and existing atomic switch/recovery safeguards, minimize runtime secret lifetime and note that same-user malware is outside the DPAPI protection boundary. Never persist or print access/refresh tokens, SMS keys, headers or raw auth files; redact error output, logs, screenshots and exports. Keep telemetry local by default, configurable retention, opt-in diagnostics export with preview. No secret data in Git or CI, no public attachments or full chat logs. Avoid silent config writes. Enforce path canonicalization, Windows ACLs, symlink/reparse point containment, explicit attachment consent, workspace trust, process allowlisting, argument arrays, structured approvals, bounded inputs, CSP, safe rendering, disabled dangerous Tauri capabilities. Do not weaken Codex sandbox, approval policy, organization restrictions or managed configuration. External skill instructions/tool output are untrusted. Fail closed on identity mismatch, region restrictions, unexpected auth mode or missing permissions. Offer pause and official recovery path, not circumvention. Preserve manual authorized profile selection independent of a job; never trigger a new identity selection because of exhausted quota.

Threat model: malicious repo content; prompt injection in docs/web/MCP; secret exfiltration; compromised skill/script; path traversal; shell injection; stale auth races; IPC spoofing; untrusted renderer; accidental destructive Git operations; crash/disk corruption; unbounded logs and resource DoS. For each, maintain preventive controls, detection, tests, residual risk and a documented owner. Independent security review and signed builds remain release goals, not assumed existing.

## 9. Delivery sequence and gates

| Gate | Deliverables and acceptance |
|---|---|
| 0 — baseline | Audit current main, run local baseline tests, reconcile quota-rotation behavior with terms, inventory protocols and security. No feature implementation before written scope and migration plan. |
| 1 — runtime | Bounded stdio adapter and fake server, negotiated capability matrix, real authorized smoke test in disposable repo. No credential regressions. |
| 2 — workspace | Chat streaming, approvals, file/image selection, composer, project picker, stop/steer, tool output; RTL/LTR and accessibility. |
| 3 — sessions/config | Same-scope history and resume, crash recovery, migration, skill/rule/MCP compatibility inventory and IDE handoff. |
| 4 — measurement | Token events, budget UI, baseline benchmark harness, labeled telemetry and cost/quota distinction. |
| 5 — local intelligence | Search/diff/test summaries then incremental index; prove validity/invalidation and quality; preserve existing skills. |
| 6 — resource/model | Policy router, optional local models, resource caps, permission-respecting jobs. No automatic identity fallback. |
| 7 — concurrency | Task dependencies, worktrees, multi-project queues; offline synthetic scale and recovery tests. |
| 8 — release | End-to-end Windows acceptance, security review, performance results, migration/uninstall, signed release plan, updated bilingual docs. |

Use feature flags and reversible migrations; each gate has an independently reviewable commit. Version numbers after 0.1.8 are provisional, determined by maintainer. Keep current account-manager functionality working except explicitly documented policy/security corrections. No speculative refactor. Do not create GitHub Actions runs repeatedly; validate locally, run CI only when a gate needs it or branch policy demands it.

## 10. Acceptance matrix and benchmark

- Existing: all baseline Rust/JS/protocol tests and DPAPI tests pass on Windows; account CRUD/enable/disable, manual switching, notification dedup, SMS mocked, rollback and config safety regressions. Existing suite may need deliberate changes for quota-rotation behavior; document before/after.
- Runtime: mock handshake and schema drift, malformed/large lines, request/notification interleaving, denial/approval, cancellation, timeout, child crash; real single authorized smoke test without exposing credentials. Verify native resume with same home/identity after app restart; reject mismatches.
- Workspace: create task, attach file + image, paste screenshot, remove attachment, stream text and tool events, approve/deny command, inspect Git diff, run Python/local test, create artifact, reopen thread and resume. Test non-ASCII paths, RTL, zoom, keyboard, screen reader and clipboard errors.
- Compatibility: verify effective instructions and user-approved existing skills with an installed Codex instance, not fabricated names. Test unavailable MCP, plugin version mismatch and policy inheritance. Do not claim exact parity for IDE-only features.
- Recovery: simulate process kill before/after intent dispatch, power interruption boundaries, disk full, corrupted JSON/DB, orphan process and network failure. Ensure no repeated side effects, no hidden identity switch, no silent data loss; report physical power-loss durability limits.
- Scale: 50 and 100 synthetic profiles, large local transcript, 1,000 queued mock jobs, idle vs active resource use, worktree collisions and bounded memory. No live account farm or quota stress tests. Check UI responsiveness and queue fairness; measure actual p50/p95 before setting final SLOs.
- Privacy: secret-canary scan across UI logs/db/exports/tests, attempted path escape, shell injection, prompt injection, denied approval, wrong identity, renderer XSS, IPC abuse. Verify local-only workflow has no unapproved network requests. Document any residual risk.
- Benchmark: compare official IDE and Studio with same authorized account, exact model/effort, identical snapshot and acceptance task (small CSS, feature, bugfix, test failure, long chat resume, image-assisted UI). Repeat at least three comparable trials when quota permits; separate cold/warm caches, report model version and tools. Record reported tokens by category (when available), quota separately, time, local CPU/RAM, task correctness, tests and human review. Exclude failed/aborted trials only with disclosed reasons. Report absolute and relative savings with uncertainty. No predetermined percentage or claim that CLI is inherently cheaper. Do not ship an optimization that materially harms task success or violates policy.

## 11. Sources and implementation evidence

- Baseline: https://github.com/webtanan-sketch/Codex-Switch/tree/e9d5477df8f657dfcb4d89b463140b8cdbbfa878
- App Server: https://developers.openai.com/codex/app-server
- CLI: https://developers.openai.com/codex/cli/reference
- Skills: https://developers.openai.com/codex/skills
- Instructions: https://developers.openai.com/codex/guides/agents-md
- Configuration: https://developers.openai.com/codex/config-reference
- Terms: https://openai.com/policies/terms-of-use/ and https://openai.com/policies/services-agreement/
- GitHub repository visibility: https://docs.github.com/en/repositories/creating-and-managing-repositories/about-repositories

References checked 2026-12-10; use version-specific official schema and installed CLI for implementation. This document contains design choices, not completed functionality or a certification of compliance/security. Keep future confidential revisions and audit artifacts outside public Git history until an authorized private repository is established.

## Mandatory correction precedence — 2026-12-13

For ongoing V2 work, read `05-MANDATORY-COURSE-CORRECTION.md`, `06-INTERACTIVE-CHAT-UX-STANDARD.md`, and `07-FUNCTIONAL-ACCEPTANCE-TESTS.md` in this directory before implementing. Their revised delivery order and UX acceptance supersede conflicting earlier design choices. Preserve authentication, scope ownership, security, provider limits and user approval constraints; no identity rotation on quota exhaustion. The owner has authorized incremental implementation, not unrelated releases or visibility changes.
