# Codex conversation history in Studio

Studio has two distinct conversation lists:

- **Studio conversations** use the profile's isolated Codex home. Matching threads can be reopened and continued in Studio under that profile.
- **Codex app history** reads the current global Codex home through the official App Server. It is read-only in Studio.

Before reading the global history, Studio verifies that the selected profile and the global Codex home contain the same local account identity. It requests threads for the exact canonical project folder and includes CLI, VS Code, App Server, and unknown-source conversations. The title search and opaque page cursor are handled by `thread/list`. `useStateDbOnly: true` limits the listing to already indexed metadata and avoids scanning rollout files to repair the index.

Studio reads a selected conversation with `thread/read` and `thread/items/list`; it does not resume the native thread. Only user and assistant text is shown. Tool records, image objects, and other non-text item types are omitted. Text that a user or assistant wrote may itself contain a local path. Displayed text is rendered as text, not HTML.

Codex does not report which account created each saved thread. A matching current sign-in therefore verifies the home being read, but cannot prove the identity that originally used every thread in that home. Studio keeps native history read-only for this reason. Use the official Codex app to continue a native conversation. Older sessions that are not already indexed by Codex may not appear in this read-only list.

The viewer does not edit authentication, migrate session files, rename/archive/delete threads, or switch accounts. If the selected profile does not match the global Codex sign-in, or its identity cannot be verified from the local auth file, Studio refuses to read that home.
