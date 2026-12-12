# Codex conversation history in Studio

Studio has two distinct conversation lists:

- **Studio conversations** use the profile's isolated Codex home. Matching threads can be reopened and continued in Studio under that profile.
- **Codex app history** reads the current global Codex home through the official App Server. It is read-only in Studio.

Open Studio and Codex conversations appear as separate in-window conversation tabs. Selecting a Codex history entry opens its read-only view; selecting a Studio tab returns to that Studio thread. Studio drafts remain scoped to their project and profile and are reloaded when the thread is opened again.

Before reading the global history, Studio verifies that the selected profile and the global Codex home contain the same local account identity. It also requires Codex 0.174.0 or later, then requests `thread/list` with `currentAccountOnly: true` for the exact canonical project folder. This uses the App Server's account-visible history filter, so chats from another account in the same local home are not listed. The list includes CLI, VS Code, App Server, and unknown-source conversations. Title search, pagination, and `useStateDbOnly: true` keep requests bounded and avoid scanning rollout files to repair the index.

Before reading a selected conversation, Studio checks that the thread ID is visible under the same `currentAccountOnly: true` filter using `includedThreadIds`, and confirms the canonical project folder with `thread/read`. It then reads messages with `thread/items/list`; only user and assistant text is shown. Tool records, image objects, and other non-text item types are omitted. Text that a user or assistant wrote may itself contain a local path. Displayed text is rendered as text, not HTML.

The history viewer is read-only because Studio does not coordinate a writer handoff with an already open Codex or VS Code session. Use the official app or editor to continue native conversations. Older sessions that are not already indexed by Codex may not appear in the list.

The viewer does not edit authentication, migrate session files, resume/rename/archive/delete threads, or switch accounts. If the selected profile does not match the global Codex sign-in, its identity cannot be verified from the local auth file, or the App Server lacks the account-scoped history capability, Studio refuses to read that home. The account filter is documented in the [Codex 0.174.0 schema](https://github.com/openai/codex/blob/rust-v0.174.0/codex-rs/app-server-protocol/schema/json/v2/ThreadListParams.json) and remains in the [0.177.0 schema](https://github.com/openai/codex/blob/rust-v0.177.0/codex-rs/app-server-protocol/schema/json/v2/ThreadListParams.json).
