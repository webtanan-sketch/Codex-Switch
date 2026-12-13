# Multi-project continuity and connected agent teams

Status: mandatory architecture extension, 2026-12-13. Not implemented by this documentation change. Builds on documents 01, 05, 06 and 07; does not supersede identity ownership, provider limits, sandbox or consent requirements.

## Owner's product intent and supported scope

Studio must be a multi-project interactive development orchestrator rather than a single-account chat shell. Projects, chat history and agent task graphs remain accessible even when one authorized execution scope cannot run. A provider quota event is an execution condition, not deletion or closure of a project. No automated scanning, selection or rotation of alternative identities to extend exhausted subscription allowance; no impersonation, credential sharing or cross-account native-thread transplant. Do not equate manual account switching with authorization to bypass provider limits.

Keep independent, already-authorized jobs running where their own dependencies and applicable service allowance permit. Local deterministic work may continue where safe. Same-identity resumption is allowed only after official service availability returns and after resolving any ambiguous prior dispatch. Supported additional capacity (eligible credits, plan options, approved API billing) is user-controlled; never silently purchase or switch billing. Do not use alternative providers to circumvent a restriction. An explicitly configured local/offline provider can perform independent eligible tasks on the user's hardware, with provenance and no assumption of native-session compatibility.

## Separate product concepts

- Project: stable project ID, canonical repository/worktree, trust policy, allowed execution scopes, resource budget and current task graph.
- Conversation: stable Studio conversation ID, encrypted drafts/history references, scope-bound native thread ID and acknowledged turns. Native IDs and ownership are immutable within a native execution binding.
- Agent definition: named role, instruction set, approved tools/skills, model/effort policy, resource and token budget, read/write boundaries, required inputs and outputs.
- Task/run: durable ID, parent/dependency IDs, project, conversation, assigned agent, authorized execution scope, attempt, dispatch intent, provider acknowledgment, checkpoint and terminal outcome.
- Artifact/handoff: bounded summary, source commit/tree, file paths and hashes, tests and acceptance evidence. Treat content as untrusted; no credentials or private histories in handoffs.
- Worker: bounded local or authorized provider runtime; scheduling by dependencies, capability, resources and policy, not by shopping for unused subscription quotas.

## Execution and recovery

Replace the current global single ChatJobs slot with scoped run registry in a staged implementation after interactive single-project acceptance. Each worker and event is tied to project, run, scope, thread and turn; never correlate merely by latest response. Separate view lifetime from execution lifetime. Global controls show active jobs; switching/closing a project tab must not discard an active job or draft.

States: queued, blocked_dependency, ready, starting, running, awaiting_approval, checkpointing, paused_quota, paused_policy, renewal_required, recovery_required, completed, failed, cancelled. Distinguish shared allowance exhaustion from account-specific state; pause all affected scopes only as required. Quota exhaustion pauses affected dispatch, persists progress, and does not trigger identity reassignment. Allow official in-flight completion when supported. Resume the same authorized native thread at a safe boundary only after authoritative availability; do not assume completion or replay unknown side effects. Keep manual resume/cancel and show the next known reset if reported. No automatic replay after ambiguous transport/crash failures.

## Agent teams and graph

Implement a declarative DAG first (no unrestricted recursive delegation). User may create, connect, edit, disable and assign agents to projects and choose models from supported capability lists. Nodes consume dependency artifacts, not every other agent's full transcript. Cycle detection, bounded fan-out/depth, task deduplication, max active workers, per-agent and per-project token/resource budgets, and explicit escalation are mandatory. Supervisor verifies acceptance rather than authorizing arbitrary execution.

Example: Architect defines contract -> Backend and Frontend implement independent worktrees -> QA executes tests -> Reviewer reviews evidence -> Integrator proposes merge. Documentation can run once relevant outputs exist. Dependency failures block only downstream nodes; independent nodes may progress within their authorization. Use a single writer per worktree, explicit file ownership or serialization, and review before merge/push. Agents must not overwrite each other's changes, auto-merge conflicts or approve their own sensitive commands.

Model routing: allow user-pinned model and effort or Auto based on task complexity, available capabilities, latency and budget. Discover actual models from the official runtime. Record requested and effective choices; if unavailable, explain and use a supported permitted fallback only within the configured provider and authorization. No limit evasion. Local tools handle indexing, search, test execution and deterministic summaries when possible. No blanket forwarding of transcripts, skills or logs; send only relevant evidence with permission.

## UI

One project rail, unified conversations, always-mounted composer, compact running task status. A separate Agent Team view provides graph/list editing, roles, models, dependency edges, run/pause/cancel controls and artifact inspection. Advanced settings stay out of primary chat. Each project displays its own progress and blocking reason; account quota is informational and scoped. Users can inspect which authorized scope and model executed each run. Global activity shows real states, no fake progress percentages.

## Delivery sequence

1. Finish current account binding/composer UX, local validation and native single-project coding acceptance.
2. Introduce durable project/run identities, a per-scope registry and view-independent state; mock two independent project runs and quota isolation before enabling concurrency.
3. Persist task graph, dependency state and checkpoint references; implement deterministic local nodes and graph validation.
4. Add configured agent roles, artifact handoff, model discovery/routing, resource limits and worktree locks. Validate one writer and approval boundaries.
5. Add multi-project UI and agent graph controls. Benchmark representative tasks vs official Codex with measured usage and quality.
6. Run offline synthetic scale tests (50/100 task/profile metadata fixtures), Windows native acceptance and authorized live smoke within budget; no real-account load testing or unnecessary CI runs.

References (provider policy and supported capacity):
- https://openai.com/policies/terms-of-use/
- https://openai.com/policies/services-agreement/
- https://help.openai.com/en/articles/20001625-understanding-chatgpt-and-codex-usage-limits
- https://help.openai.com/en/articles/11369540-using-codex-with-your-chatgpt-plan

### Deferred draft queue foundation

Schema v9 introduces a bounded FIFO metadata index pointing at exact encrypted text draft revisions. It is not a dispatch queue yet: edits, attachments, unknown receipts and unfinished runs are surfaced for review, and cancellation preserves the draft. Later explicit dispatch must revalidate the authorized scope, policy, pending turn state, revision and budget in the same transaction that records the new intent. Never persist an inherited Full Access grant or auto-replay an uncertain submission. Resource hints are advisory and cannot authorize additional provider work.

### Managed App Server connection admission

All native App Server operations routed through ServerConnection now require an exclusive process-local lease on the canonical private home and one of four connection slots. This is a limit on connection creation, not the number of inference turns. The existing single-turn desktop gate remains. Never acquire a second connection to inspect a busy home; surface a busy state or defer the inspection. Before persistent reuse, add explicit idle/retirement policy, credential/configuration invalidation and native process cleanup acceptance. External tools and login processes require separate coordination; this lease does not promise OS-wide exclusion.

### Independent-work admission rules

The desktop start path uses a shared typed admission check while holding the registry lock. Active and settling claims are protected. Same project, overlapping canonical folder or private home, and shared runtime scope are conflicts. Any write-capable or Full Access claim requires exclusive execution; different directories alone do not sandbox a process. Only future explicitly authorized disjoint read-only jobs may be eligible for a greater capacity after native acceptance, with no identity reassignment or quota-based scheduling. The actual limit remains one, shared with the resource panel. Repeat identity/scope checks before native startup. Hardlinks, common Git metadata and external processes are outside this path-component check and require explicit isolation.

### Explicit queue dispatch increment

The composer can explicitly start an unchanged queued text draft in read-only mode. Admission, current authorization and existing policy are checked before a SQLite transaction consumes the exact queue reference and creates a turn intent. Native acknowledgement still controls clearing the draft; an unknown outcome requires review and is never replayed. A failed launch after claim requires explicit requeue. This is not a background FIFO dispatcher: unattended execution, durable task policies, scheduling and concurrent turns remain separate acceptance work.

### Local model reasoning policy

Manual remains the default. Explicit Auto/Eco/Balanced/Deep uses the selected model or an unambiguous native default from a complete catalog; Auto classifies the current prompt locally and displays the resolved effort. Unsupported or unknown capabilities block the next send without changing account, quota or access policy. This is a conservative heuristic, not model price ranking, a quality benchmark, or an authorization to change provider. Native revalidation remains mandatory before inference. Measure actual token use and task quality before making savings claims.

### Agent Workflow Studio — local planning prototype

An editable project-scoped plan with seven role templates, per-task title/objective, proposed reasoning policy and dependency edges now has a local designer. The initial limits are 12 nodes, four incoming/outgoing dependencies, eight layers and 32 in-memory nonempty project plans. Invalid/cyclic edges are refused before changing the plan. Dependencies visualize logical order only. This prototype neither binds identities nor dispatches agents, and it is not durable across Workspace unmount/restart. Next increments require authoritative SQLite persistence with revisions and scope, explicit role/tool/skill grants, artifact contracts, run intent/checkpoint tracking and a dependency-aware scheduler. Never infer execution authorization from the visual graph.

### Durable workflow plan storage

Schema v11 replaces the in-memory project plan map with a single revisioned encrypted plan per registered project. The native validator rechecks the graph; compare-and-swap protects concurrent editors. Empty plans keep their revision. Save is explicit; unsaved drafts may be lost on application exit. The planning record neither binds a profile nor grants execution access. Execution snapshots and artifact handoffs remain separate work.

### Role contracts and task brief

The designer derives a local English brief from the selected task, role and planned reasoning policy. Seven roles have distinct evidence deliverables. Prerequisite titles are references only; the plan never implies verified completion. User-authored title/objective are encoded as data. The brief is not an executable task or an access grant. Future artifact handoff must bind the accepted evidence to an immutable plan revision and task identity rather than relying on this preview.

### Revision-bound handoffs

A manually reported handoff is keyed by project, plan revision and task ID. Native persistence checks current plan identity, required reports, immutable uniqueness, bounded fields and capacity. The UI can inspect only the current saved revision and derives a compact JSON packet from direct prerequisites, not the entire chat. Reports are unverified user data, not completion or dispatch authority. Historical reports remain readable through the revision-specific IPC; history UI and lifecycle management precede scheduling. Never convert reported evidence to a verified execution receipt.

### Handoff coverage dashboard

A revision-keyed local snapshot feeds the graph, selected task report editor and aggregate coverage. Reports are manual unverified evidence. A task with complete metadata and all direct reports present is ready for manual review only, never automatically runnable. Dirty/replaced plans do not display a prior revision's coverage. Selection no longer initiates redundant report reads; recording locks dialog navigation and refreshes the snapshot. No scheduler or runtime completion claims.

### Workflow scheduler — manual preparation increment

The native current-revision read transaction checks the saved plan and encrypted reports consistently. A stale revision must be reloaded. Local candidate ordering is dependency layer then plan order, based on report availability, not verified execution success. The user can pause preparation and explicitly create a bounded, copyable role brief with direct prerequisite data. Prepared text carries project/revision/task references and is invalidated on edit, refresh, pause or task selection. No automatic dispatch or retry; later runtime execution needs an atomic intent and independently authorized scope. A preview is not a reservation.

### Historical handoff archive

The archive groups existing reports by revision and exposes the 96-report capacity. The current revision is protected. Historical reports are copyable as explicitly marked JSON data without original plan snapshots. A separate confirmation can prune one older revision; native compare-and-delete checks project, current revision and expected count transactionally. No automatic pruning, live dependency changes or execution authorization. Earlier plan graphs cannot be reconstructed reliably from task IDs alone.

### Local context sizing and lossless packet variants

The composer and scheduler share UTF-8 and UTF-16 text limits. A prepared packet can optionally use a named-column JSON representation for its direct prerequisite reports, only when it is smaller in bytes and fits both composer limits. Standard remains the default; report fields are preserved exactly, and manual review precedes sending. The interface measures bytes rather than guessing tokens, and excludes provider history, skill bodies, attachments and hidden context. Actual native usage and task quality must be measured independently before claiming a token saving.

### Smart context — exact repeated report text

A third optional packet format pools exact repeated nonempty report values. Task IDs, field meaning and row order stay intact. The full candidate including decoding instructions must fit both limits and save bytes versus the standard and available tabular formats; otherwise it is not offered. No semantic information is discarded, no chat memory is rewritten, and the user reviews the selected representation before sending. Model fidelity and actual token consumption still need a measured benchmark.

### Project memory — manual notes

Schema v13 adds a separately revisioned and encrypted project note document. Architecture decisions, constraints, reported evidence and open issues are explicitly maintained by the user. Notes are not verified facts, instructions, or execution grants. They never automatically enter the model context. Future context selection requires an explicit preview, scope binding and current-revision checks. Clearing leaves a revision tombstone; no secure disk erase claim.

### Explicit memory selection in prepared context

Role-based suggestions prioritize nonempty fields but never select them automatically. The user reviews and chooses fields, and a fresh native read must match the reviewed memory before inclusion. The selected note subset is bound to the project, saved plan revision, task and memory revision, then serialized as unverified data into each packet format. No field is silently clipped or inserted into a live conversation. The preview is a point-in-time read, not execution authorization; later dispatch must revalidate the scope and revisions.

### Explicit workflow-to-chat bridge

A prepared packet may be handed to the existing new-chat composer as an explicit, project-bound pending transfer. Native staging verifies scope, saved plan, current handoffs, optional memory revision and an empty nonqueued draft atomically before encrypting the text. The user selects the destination account and reviews the ordinary draft before using the existing Send action. No execution receipt, persistent task/run reservation, automatic retry or account routing is implied. Editing the draft or sending later is the ordinary chat path; future structured execution requires revision revalidation at dispatch and durable task/turn linkage.

### Durable workflow execution intent

Newly staged briefs carry source metadata in schema v14. Unchanged explicit new-chat send atomically revalidates the source and draft and records a task-to-turn-intent link. The unique project/revision/task key prevents a second tracked launch across authorized profiles. Existing native thread/turn binding and terminal/recovery status are the authoritative lifecycle, not separate guessed state. No automatic account failover, execution retry, or completion from reports. Changed draft revisions detach source metadata; prior v13 drafts are ordinary text. Recovery and dashboard read models follow separately.
