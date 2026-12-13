# Functional acceptance matrix

Each test must include commit SHA, environment, exact steps and observed result. Label mock vs real runtime separately. Keep full sensitive data local. Do not report unexecuted tests as passed.

| ID | Required behavior | Evidence |
| --- | --- | --- |
| A01 | First authorization persists the chosen project default; reopening the project/app restores it without repeated account selection. | Backend migration/persistence + UI fixture + real Windows |
| A02 | Multiple authorized projects keep separate defaults; disabled/missing/restricted defaults never fall back automatically; no new identity on quota. | Core and negative tests |
| A03 | Existing thread uses its recorded scope; changing a project default does not migrate or resume it under another identity. | Ownership tests |
| U01 | Single usable conversation view, fixed composer, safe Markdown, collapsible tool activity, full-height timeline; RTL/LTR and keyboard. | Real screenshots and UI tests at target widths |
| U02 | While a turn runs, draft entry and safe attachments remain available; send steers or queues only through supported, acknowledged behavior. | Runtime event fixtures and live test |
| U03 | File/image picker, paste/drop, previews, remove, external consent and acknowledged draft clearing. | UI and backend integration |
| R01 | Same authorized runtime remains alive for consecutive turns; correct request/event correlation and clean shutdown. | Process lifecycle integration |
| R02 | Stop, steer, approvals, failures, disconnect and queued cancellation behave correctly; no duplicate dispatch. | Fake server and live smoke |
| R03 | Crash/reopen retains thread and draft; ambiguous operation is reviewed before replay. | Recovery integration |
| C01 | In explicitly trusted coding mode, add a feature in a scratch repo, execute Python and unit tests, inspect diff/artifacts, reject a sensitive command. | Native Windows real-account acceptance |
| S01 | Approved installed Skills/rules/MCP/hooks available with correct precedence; unsupported capabilities identified. | Effective configuration comparison to installed Codex |
| T01 | Auto model/effort respects reported capabilities and budget; actual usage distinguished from estimates and quota. | Router tests and reported native usage |
| T02 | Compare representative identical tasks with official IDE: same model/effort, repository snapshot and acceptance, cold/warm runs, measured tokens and task quality. | Benchmark report; no assumed savings |
| P01 | Independent authorized jobs use bounded resource/worktree controls; no duplicate writers or quota-based identity reassignment. | Offline synthetic load and isolation tests |
| P02 | A quota event pauses only affected authorized scopes; independent eligible jobs and local tasks remain usable; no alternate identity selected or contacted to extend allowance. | Mock provider and scheduler isolation tests |
| P03 | Two projects remain accessible while runs execute; navigation does not cancel jobs, mix streams or lose drafts. | Runtime and UI integration |
| P04 | Agent graph rejects cycles, respects dependencies, hands off bounded artifacts and blocks dependent tasks on failed predecessors. | Deterministic DAG fixtures |
| P05 | Distinct configured models/efforts per role are capability-validated, logged and budgeted; no silent provider/billing change. | Router and policy fixtures |
| P06 | Same-thread safe recovery after authoritative availability; ambiguous dispatch requires reconciliation before replay. | Mock recovery and authorized live smoke |
| P07 | Concurrent writers cannot share a worktree; integration requires review and verified tests. | Worktree and approval integration |
| W01 | Windows MSVC build, installer/update/uninstall preservation and real UI checks. | Actual Windows logs and user acceptance |

Regression tests must preserve the baseline account dashboard, credential isolation, DPAPI, rollback, quota pause, SMS deduplication, native history scope and secret hygiene. New tests should reject previous undesirable behavior rather than codify it. Do not remove assertions solely to make the suite green.

### Additional access and activity acceptance

| ID | Required behavior | Evidence |
| --- | --- | --- |
| C02 | Full Access starts disabled, requires explicit opt-in, sends official native sandbox and approval policy, and does not inherit permission from restored history. | UI fixture and protocol tests |
| C03 | Requested Full Access is distinguished from acknowledged execution; mismatched policies, managed restrictions and unexpected approval requests fail without silent escalation. | Negative protocol fixtures and managed policy smoke |
| C04 | In a disposable, trusted Windows worktree or VM, opt into Full Access and execute a harmless file edit, Python command and test without repeated native approvals; stop and inspect the resulting diff. Verify a new view returns to read-only. | Native Windows acceptance; never use sensitive real data |
| U04 | Live activity displays only reported command states/counts, with terminal output and test results accessible, no fictional percentages or hidden errors. | UI fixture and live smoke |
