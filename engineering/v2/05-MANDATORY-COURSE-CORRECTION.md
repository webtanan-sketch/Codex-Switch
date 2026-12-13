# Mandatory V2 course correction

Owner-authorized engineering baseline — 2026-12-13. Reviewed main at f7baa31758d8e4abca81a37c4f0d0d00897579c5. Applies to every subsequent implementation agent. This is a corrective contract, not evidence that the features are implemented.

## Verified baseline findings

- StudioSessionScope.tsx initializes selectedId to an empty string on mount. Scope consent exists but there is no persisted default for reopening a project; the catalog requires the caller to supply project and profile IDs.
- StudioChat.tsx removes the composer while running. start_studio_chat rejects a second active job globally. No live steer or durable follow-up queue has been implemented.
- chat.rs starts a new App Server process per turn; lib.rs cleans it up on drop. Runtime is read-only, file approvals are optional, command approval is denied, and hooks are explicitly disabled. No explicit automatic model/effort policy is implemented.
- The most recent UI commit adds navigation improvements but excludes runtime changes. Markdown is displayed as plain preformatted text; transcript height is limited independently of surrounding panels.
- Existing runtime ownership, encrypted drafts, token ledger, scoped recovery, file review, native history, local search and quota handling are valuable; do not rewrite them without evidence. Native history remains read-only unless ownership and exclusive writer handoff are verified.
- Reported synthetic tests and GNU compilation are useful development evidence, not proof of actual Windows coding experience. Validate latest HEAD, not an earlier screenshot or test count.

## Revised delivery sequence (blocking order)

1. Persist authorized project account binding and auto-restore it on reopening. Preserve explicit first-time authorization, per-thread ownership, and explicit sign-in if needed. No quota-dependent selection or substitute identity. Default binding invalid/disabled/restricted means blocked, not another account. Multiple legacy choices require a one-time decision; a single previously authorized scope may be restored if verified. The backend remains authoritative for all operations.
2. Chat UX: one conversation timeline, always-mounted composer, compact activity, safe Markdown, keyboard/accessibility, attachment controls and settings drawers. No decorative dashboard inside chat. Never delete existing draft data.
3. Interactive runtime: typed persistent process per authorized scope, streaming events, safe stop, steer if supported, durable follow-up queue; persist intents and reconcile ambiguous outcomes. Queue must pause on errors, quota, approvals or identity changes; no auto-replay of ambiguous requests.
4. Real coding: explicit trusted project mode with supported workspace-write sandbox and command/file approvals, tests, generated files, diffs and explicit deployment/push permissions. Read-only remains available. Do not silently relax sandbox or managed policy.
5. Native environment compatibility: inventory effective config, Skills, MCP, rules, hooks and user-approved nonsecret settings; preserve precedence and expose unsupported features. Hooks require explicit trust and verification, not blanket enablement or disablement. Validate actual installed tools.
6. Model policy and measurement: discover supported models and effort, choose by task complexity/risk and user budget; manual override, never circumvent quotas. Measure baseline before claiming reductions. Prefer local deterministic search, diff, test aggregation, and incremental indexing. Optional local LLM only with informed opt-in.
7. Bounded multi-project scheduler and worktree isolation after single-turn coding acceptance; independent authorized jobs, never pool accounts to bypass limits. Synthetic 50/100 profile scale tests, not live account load tests.

## Delivery discipline

Make small, reviewable commits against current main with no force push. Update tasks/validation evidence per increment. Run meaningful local tests; record exact commands, outputs and blockers. Do not label unrun tests as passed. If native Windows tooling is unavailable, state that explicitly and keep acceptance open. Avoid unnecessary GitHub Actions; docs-only commits use skip ci. Do not create releases, change visibility, publish credentials or expose private diagnostics. No unrelated features until chat and single-user coding workflow satisfy the acceptance contract.

Do not mistake UI fixtures for functional completion. The next agent must reconcile this document with HEAD, list outstanding requirements, and continue the earliest unfinished step.

## Multi-project and agent-team extension

Read `08-MULTI-PROJECT-AGENT-ORCHESTRATION.md` for the required run registry, independent project continuity, durable task graph, role-specific models, artifact handoffs and quota-scoped pause/recovery. Maintain the blocking delivery order: single-project coding acceptance precedes parallel dispatch. No automatic quota-based identity rotation.

## Explicit Full Access — owner-authorized UX extension (2026-12-13)

In addition to existing safe modes, expose the official native Full Access sandbox as a deliberately chosen, non-default, non-persistent conversation-view setting with a clear warning. This removes per-action approval for supported native operations, not managed policy or OS restrictions. Require the thread response to match the requested sandbox and approval policy before starting a turn. Never silently escalate on failure, inherit a previous session grant, or auto-approve unexpected server requests. Warn that this mode can access credentials, files and network available to the OS user; recommend a dedicated OS account or VM. Keep explicit attachment/skill sharing consent, identity/ownership verification and external deployment/push rules. Acceptance must include negative policy-mismatch tests and a scratch-project native smoke test before release.
