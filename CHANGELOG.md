# Changelog

## [0.1.8](https://github.com/webtanan-sketch/Codex-Switch/releases/tag/v0.1.8)

- Check quotas through Codex App Server 0.174.0 using an in-memory access token in a temporary home. The usage process never receives saved refresh credentials or modifies an account's login files.
- Offer a VS Code session-renewal action after expired or rejected access and keep sign-in available for recovery.
- Preserve the newest saved credential across the main and isolated Codex environments.
- Pause quota polling after an explicit unsupported-region response and show the next retry time.
- Write structured local logs by date, with an Open log folder action in Recovery.
- Refresh the Persian and English desktop dashboard with local Vazirmatn fonts, clearer quota columns, and compact account actions.

## 0.1.7 (local build)

- Saved accounts can be disabled and re-enabled from the account list. Disabled accounts are skipped by usage polling and account switching, and retain their credentials and priority.
- The usage dashboard now shows any individual spend limit that Codex reports, including the remaining percentage and reset time in the account's usage details.

## 0.1.6 (local build)

- Updated the Codex CLI and VS Code integration for the 0.171.0 App Server protocol and current Windows install locations.
- Added provider-reported reset credits and per-model quota windows to account usage details. Background polling requests the reset-credit count, and account details load the credit list when available.
- Read quota through the dedicated App Server method and checked the reported workspace against the saved login. Automatic switching uses Codex's reported eligibility and waits for a fresh reading after a quota window resets.
- Kept the newest Codex credential refresh when the global and isolated copies of a login have different refresh times.

## 0.1.5 (local build)

- Added an all-account usage table with consumed/remaining percentages, reset times, reading status, and persistent user-controlled fallback priority.
- Added optional background switching to the first available account by priority when either quota window is exhausted, with fresh-data checks and a guard against overwriting a newer manual selection.
- Added native Windows notifications and optional IPPanel Edge SMS alerts, encrypted API-key storage, sender/recipient settings, test actions, and persistent duplicate-alert suppression.
- Added usage-selection, priority-persistence, concurrent-selection, encrypted SMS configuration, and local HTTP protocol tests, plus Moli dashboard/settings regression coverage.

## 0.1.4 (local build)

- Added per-account usage and provider-reported reset times to account cards without switching the active Codex account.
- Added a recovery sign-in action; refreshed credentials replace saved credentials only when the signed-in identity matches the selected account.

## 0.1.3 — نسخهٔ پایدار Windows

- Fixed the Open VS Code flow so official Codex extension installation runs best-effort after the editor starts; Marketplace or installation failures no longer prevent the requested window from opening.
- Refreshed the GitHub Pages promotion page with self-hosted Vazirmatn fonts, current release downloads, and clearer Persian copy.
- Published refreshed Windows installer, standalone executable, VS Code companion, and SHA-256 checksums.

## 0.1.2 — Local preview update

- Integrated upstream commit 61f5ee7: provision the official Codex extension in each isolated VS Code environment before opening it, with asynchronous setup and actionable installation errors.
- Preserved the local account-switch confirmation, usage-limit display, and launch environment fixes from 0.1.1.

## 0.1.1 — Local preview update

- Fixed VS Code launches inheriting Electron/Node host settings and reporting success after immediate process failure.
- Replaced the silently disabled Switch button with an explicit file-storage setup and account-switch confirmation. The existing configuration backup and recovery rules still apply.
- Added active-account quota percentages, provider-reported window lengths, reset dates/countdowns, and unavailable/stale states using the official Codex app-server read methods. No AI turn, sign-in, logout, or quota-reset redemption is requested.
- Quota reads never activate saved inactive accounts. Requests are cached for one minute and refreshed in the UI every five minutes; late responses cannot replace another account's displayed quota.

## 0.1.0 — Unreleased development preview

First implementation of the Windows account manager, opaque Codex authentication adapter, current-user DPAPI vault, recoverable atomic switching, refresh synchronization, isolated VS Code launcher, Persian Tauri desktop UI, metadata-only named-pipe companion, automated tests, and English/Persian documentation.

General availability is gated on Windows real-account acceptance, installer lifecycle checks, security review, signing, and publisher verification. No public installer release is implied by this entry.
