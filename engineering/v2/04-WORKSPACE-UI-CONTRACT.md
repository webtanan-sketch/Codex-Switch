# V2 workspace UI contract

## Screen purpose

Make the selected local project and its conversations the main place to work. A user should be able to open a project, choose an authorized account, find or start a conversation, and review the current response without walking through a stack of generic cards.

## Layout and behavior

- When the V2 workspace is enabled, open the app in Workspace. Keep account management, settings, and recovery one click away in the application rail.
- Use one compact project and conversation rail next to the active chat. Project recents, account choice, Codex history, and thread search belong in that rail; keep the active conversation and composer in the main pane.
- Make project details, Git review, project search, and compatibility controls available on demand so they do not crowd the chat.
- Keep open conversation switching and `Ctrl+PageUp` / `Ctrl+PageDown`. Codex app history stays visibly read-only and scoped to the authorized account.
- Keep approval, stop, sign-in renewal, quota warnings, and unfinished-run recovery visible when their state requires attention.
- Preserve the current account store, DPAPI protection, session ownership checks, and stop-on-quota behavior. Do not change runtime or account IPC as part of this visual increment.
- Support Persian RTL and English LTR, narrow windows, keyboard focus, and accessible names. Use the existing neutral charcoal and green palette; avoid card grids, decorative gradients, and new dependencies.

## Review checklist

- At 1280 by 800 and at narrow widths, the active chat remains the primary surface and the conversation list stays usable.
- Open project, choose account, load saved conversations, open native Codex history, switch an open conversation, compose, attach, review, approve, stop, and recover retain their existing behavior.
- The English and Persian views keep labels, focus, and reading order clear.

## Mandatory correction precedence — 2026-12-13

For ongoing V2 work, read `05-MANDATORY-COURSE-CORRECTION.md`, `06-INTERACTIVE-CHAT-UX-STANDARD.md`, and `07-FUNCTIONAL-ACCEPTANCE-TESTS.md` in this directory before implementing. Their revised delivery order and UX acceptance supersede conflicting earlier design choices. Preserve authentication, scope ownership, security, provider limits and user approval constraints; no identity rotation on quota exhaustion. The owner has authorized incremental implementation, not unrelated releases or visibility changes.
