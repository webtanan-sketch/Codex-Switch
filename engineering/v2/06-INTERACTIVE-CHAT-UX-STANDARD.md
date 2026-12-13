# Interactive chat UX standard

## Primary experience

A returning user opens a project, sees its authorized conversation history and can type immediately if the scope is ready. Do not require an account selector, history-load button, model chooser or configuration form for each chat. For an unconfigured project, show one concise setup state with explicit consent and official sign-in. Account information is available from the project settings/header; manual identity selection is exceptional and must never rebind existing threads. A blocked or disabled identity is explained; do not silently select another account.

## Layout

- One compact, collapsible project/conversation sidebar with search and new chat. Show a single coherent list; native read-only history may have a filter, not an unrelated parallel dashboard. Preserve ownership warnings.
- Main pane fills the remaining height; a single scrollable chronological timeline, no arbitrary 48vh transcript cap or nested scrolling in normal use. Auto-scroll only when following the bottom; preserve reading position and offer jump-to-latest.
- Composer stays at the bottom in idle, running, stopping and awaiting-approval states. Keep typed follow-ups, attachments, copy/paste and draft persistence available as safely supported. Sending must clearly indicate steer versus queue; unsupported steer cannot be simulated as a successful send. Show stop beside send, not instead of composer.
- Compact tool activity grouped in chronological order with expand/collapse, real status, elapsed time and safe bounded output. No invented percentages. Approvals appear inline with exact operation, scope and approve/deny, never concealed in a drawer.
- Render Markdown with a safe parser, disabled raw HTML and sanitized links. Code blocks use LTR, language/copy controls and horizontal scrolling. Diff viewer uses line additions/deletions and paths. Keep user text and tool output untrusted.
- Advanced model/effort, token ledger, logs, Skills/MCP, Git review and project details live in menus/drawers. Display only concise status in main chat. Preserve attachment previews and consent.
- RTL Persian and English LTR; mixed code and paths use bidi isolation. Accessible focus order, keyboard navigation, IME-safe Enter/Shift+Enter behavior, labels and contrast. Test 760/1120/1280/1440 px, 125/150% DPI. No regression in account manager, vault, tray or recovery.

## Behavioral state contract

Use real backend state: loading, ready, queued, starting, running, awaiting approval, stopping, completed, interrupted, failed, paused quota/policy, renewal required, recovery required. Preserve drafts and acknowledged thread IDs across state changes and restart. Never treat a button, placeholder, fixture or merely persisted message as successful dispatch. Show explicit failure and retry semantics. A safe staged change may leave queue or steer disabled and explained; it is not the final acceptance state.
