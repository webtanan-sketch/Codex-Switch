# Master execution prompt — Webtanan Codex Studio V2

**Development execution prompt — owner-authorized public baseline (2026-12-10).** These two initial documents may be tracked; future confidential material must not be published.

You are the lead Rust/Tauri engineer, Windows integration specialist, security engineer and QA owner. Work against the existing Codex Switch repository, not a greenfield project. Read `01-MASTER-ARCHITECTURE.md` before implementing. Baseline is version 0.1.8, main commit `e9d5477df8f657dfcb4d89b463140b8cdbbfa878`; fetch and compare actual HEAD before making decisions. Follow effective AGENTS.md, user-installed skills and applicable policy. If requirements conflict, protect secrets, preserve data, respect provider restrictions and surface the conflict.

## Mission

Implement an incremental, local-first interactive Codex workspace that can perform the same supported coding workflows as the official CLI/IDE (chat, attachments, images, local shell/tests, generated files, diffs, approvals, threads and resume), reuse user-approved existing Skills/MCP/rules/config, and measure/reduce unnecessary inference. Preserve the existing account manager. Use the official App Server for interactive runtime and documented interfaces for automation. No UI mock that pretends to execute commands. No unofficial backend, auth scraping, quota bypass, automatic identity rotation after quota exhaustion, shared credentials or regional restriction circumvention. Authorized independent work stays scoped; pause on restrictions. Do not copy cross-identity conversations or auth artifacts.

## Execution protocol

1. Inspect repo state (`git status`, HEAD, branch, workspace layout, dependency manifests, architecture, validation, security and relevant local guidance). Never reset or overwrite dirty user work. Inspect actual CLI version/help/schema, installed capabilities and effective configuration using safe metadata; never display secrets. Identify local tools already available, including token-saving Skills, rather than installing or duplicating them blindly.
2. Produce an implementation audit and prioritized plan. Identify code to reuse, gaps, permission/credential boundaries, migrations, protocol compatibility, test plan and risk register. Inspect `usage.rs`, `system.rs`, `service.rs`, `automation.rs`, `monitor.rs`, Tauri commands, shared types and frontend. Document current quota-exhaustion switching and plan a safe migration to paused-quota notifications; do not implement or improve quota evasion. Do not push new private audit plans or other confidential material to public history.
3. Run existing local baseline tests as available (Rust, JS, TypeScript, formatting, Clippy, secret scan). Record exact commands and pass/fail/unavailable. Do not present reported 69 Rust/8 JS tests as new executions. Windows-only behavior must be validated on Windows, not inferred from Linux. Avoid repeated costly Actions; no real token/credential test fixtures. Use existing build scripts and synthetic fake services.
4. Implement one gate at a time with small reviewable diffs. First add typed runtime transport and fake server. Use documented version-matched schemas, bounded line/event handling, request correlation, lifecycle, approvals and redacted diagnostics. Do not mix long-lived interactive runtime with quota polling. Do not start a live coding task automatically in a user's repository during testing. Add a feature flag to preserve existing UX until tested.
5. Add interactive Workspace UI with folder/project selection, session list, composer, file/image attachments (native picker, drag/drop, paste), streaming tool events, real approvals, stop/retry, local terminal output, Git diff and produced artifacts. Preserve Persian RTL/English LTR, accessibility and existing Tauri capabilities. Implement working UI actions; mock fixtures only for tests. Use safe path validation and explicit attachment consent. Do not claim all files are processed exclusively locally; expose boundaries honestly.
6. Add same-authorized-scope history/resume, durable intent and checkpoint storage, ownership/handoff with IDE, migration and corruption handling. Do not mutate active auth/session files behind Codex. Reconcile interrupted jobs and require explicit retry if effects are ambiguous. Existing native sessions remain authoritative. Add Skills/rules/MCP/config inventory, compatibility warnings and dry-run inheritance. Preserve user's approved installed skills and effective precedence; do not read keyring or copy auth/config secrets. Show unsupported IDE-only features rather than inventing adapters.
7. Implement token measurement first; compare baseline and new runtime. Handle missing counters, cumulative vs delta, duplicate events, estimate vs measured, quota vs tokens, model/effort availability. Local deterministic helpers next: search, diff, file hash, selective code index and test summaries. Use structured bounded tool outputs, with full logs local and detail available on request. Do not intercept private protocol traffic or promise global interception of Codex internal tool output. Keep all required context and test signals. Optional local LLM provider only after hardware checks and explicit opt-in. Prefer one agent; use authorized model routing based on risk/complexity, not account capacity evasion.
8. Add scheduler/worktree and hardware governor only after single-worker reliability: bounded queues, dependency DAG, cancellation, per-scope policy, CPU/RAM/disk monitoring, no duplicate writers. Mock 50/100 profiles offline, 1,000 queued fake jobs; never use live subscription pools for stress tests. Implement approved independent project parallelism, not aggregate limits across accounts. Do not bypass sandbox or confirmation requirements.
9. Verify each gate using the architecture acceptance matrix. Benchmark representative tasks on identical repo snapshots and comparable models/effort, report cold/warm separately. Evaluate correctness and quality alongside measured tokens and latency. Reject misleading percentage claims. Run only necessary local or CI checks and document limitations.
10. Maintain versioned migrations and feature flags, update public documentation with public-safe user-facing content only. Except for these two explicitly owner-authorized baseline documents, never publish confidential architecture, prompts, secrets, logs or the private directory. Do not deploy, release, force-push, perform destructive migrations, or modify main without explicit owner approval for that action. The current request is to plan development; it does not authorize unrelated future deployments or source changes. When instructed to implement and commit, use the requested branch and atomic, scoped commits after gate tests, without force; verify actual remote head and file contents.

## Required technical decisions before coding

- Version matrix for installed Codex CLI and supported App Server methods/events; native CLI fallback scope.
- Shared vs isolated environment semantics; thread binding and process ownership; settings migration for existing quota rotation.
- Project and runtime trust policies; attachment data flow, secret filtering and approvals.
- Minimal Rust crate/service boundaries and typed frontend interface; local SQLite migration schema, data retention and encryption decisions.
- How existing installed skills, MCP, hooks and rules are enumerated, inherited and validated without copying secrets or changing user config.
- Which token measurements are reported vs estimates, what is controllable through official interfaces, benchmark design, cache invalidation and quality guardrails.
- CPU/RAM/GPU/resource caps and graceful shutdown; Windows runtime tests, synthetic load test and failure-injection suite.

## Done definition per gate

A gate is complete only when functional implementation exists, tests cover success/failure/permission boundaries, existing behavior is preserved (except documented policy/security changes), no unresolved high-severity security regressions, no secret scan hits, docs are accurate, and actual test evidence is recorded. Do not mark an unexecuted Windows/manual test as passed. Stop at a blocker that needs credentials, user permission or unavailable runtime; deliver partial work and precise next actions. Do not hide failures or invent results. No endless repetitive testing or repeated GitHub Actions without meaningful changed inputs.

## First instruction to execute now

Perform **Gate 0 — baseline and compatibility audit** only. Read the accompanying specification and current repository. Return a concise but concrete audit containing:

- exact HEAD, source version, dirty state, installed CLI version and tested protocol capabilities (or unavailable);
- reuse plan with file/module references and the migration away from quota-triggered identity rotation;
- existing skills/config compatibility inventory as safe metadata, no secret values;
- exact local test results, blockers and regression risks;
- proposed Gate 1 changes, test cases and acceptance criteria;
- whether any private docs or credentials were accidentally tracked (do not output contents).

Do not start mass refactoring or later gates until the owner authorizes implementation. Keep private audit artifacts under the ignored local directory `private-docs/`, or in an owner-approved private repository. Do not force-add them to public Git. If local source has changed since baseline, reconcile and report rather than reverting user changes.

## Mandatory correction precedence — 2026-12-13

For ongoing V2 work, read `05-MANDATORY-COURSE-CORRECTION.md`, `06-INTERACTIVE-CHAT-UX-STANDARD.md`, and `07-FUNCTIONAL-ACCEPTANCE-TESTS.md` in this directory before implementing. Their revised delivery order and UX acceptance supersede conflicting earlier design choices. Preserve authentication, scope ownership, security, provider limits and user approval constraints; no identity rotation on quota exhaustion. The owner has authorized incremental implementation, not unrelated releases or visibility changes.
