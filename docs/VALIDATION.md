# Validation record

Current gate-by-gate summaries: [English](V2-ACCEPTANCE-STATUS.md) · [فارسی](V2-ACCEPTANCE-STATUS.fa.md).

Disk cleanup on 2026-12-20 removed older ignored per-run preview downloads after their recorded checksum checks. Historical paths below describe the state when each check ran; they are not current local files. The only retained per-run preview is the latest verified package recorded first below.

## Scoped workspace-write mode — CI verified (2026-12-20)

- Commit `bdc5b2d45fcb385dc087b7d6b5c7aed1a945c446` passed [GitHub Actions run 50658559993](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50658559993) and [GitHub Pages run 50658559265](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50658559265). CI passed the Windows and Ubuntu core jobs, frontend checks, and Windows preview packaging.
- Workspace Write is an explicit opt-in, defaults off, and is mutually exclusive with read-only, file-review and Full Access modes. It scopes the official App Server `workspaceWrite` policy to the selected project, disables network access, keeps approval policy `on-request`, and rejects mismatched policies or additional writable roots. UI and runtime coverage passed without a live account.
- The new Windows regression confirms Workspace Write is exclusive with read-only work in both admission directions. The CI Windows core job passed formatting, Clippy, workspace tests, synthetic profile scale checks and the official stable Codex App Server probe.
- Local checks passed: desktop Node tests 81/81, VS Code extension tests 4/4, typecheck, desktop production build, full Moli 1.1.30 UI suite, `cargo fmt --all -- --check`, and `git diff --check`. The new native admission test could not link locally because MSVC `link.exe` is missing; the Windows CI job passed it.
- Artifact `17379199014` is 13,911,042 bytes with archive digest `sha256:736fa62209957b461e7a0bba6978c8aae3b78f21d4eff7fdbfa119ed9e07fdcf`. Extracted files in `release-artifacts/run-50658559993-v2-workspace-admission/` independently match `SHA256SUMS.txt`:

| Artifact | Size | SHA-256 |
| --- | ---: | --- |
| Standalone EXE | 22,227,968 bytes | `9e538ca734577a7bde78bb7ed7a1f942500e37fc1e0f93f8b6e970d0ed7288fc` |
| x64 NSIS setup | 5,739,954 bytes | `53218e5eec20623541499839b560538457ac41a93655b8c605950f4484194841` |
| VS Code extension | 10,854 bytes | `6e54ee2a874fb8d66ce51f1a9729d1e6e07e83730d7c00bde05127cc8b1adc8c` |

- The EXE and installer are unsigned previews (`NotSigned`). The Windows job's preservation smoke used synthetic data; this does not establish a Windows 10/11 client install, in-place migration, or live-account acceptance.

## Synthetic account-catalog scale and current Windows preview — CI run #53 (2026-12-20)

- Commit `370f905a3d9aa659297691422badb8dccffd6d25` passed [GitHub Actions run 50591924573](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50591924573) and [GitHub Pages run 50591923248](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50591923248). The Windows core job ran the catalog test on Microsoft Windows Server 2025 x64. The test created 100 synthetic profiles in a temporary account-manager root, measured 100 state reads at 50 and 100 entries, asserted unique profile IDs, then reordered and disabled a synthetic profile while checking that the active profile and current auth bytes did not change.
- Measured Windows `Manager::state()` latency: 50 profiles p50 `0.295 ms`, p95 `0.338 ms`; 100 profiles p50 `0.587 ms`, p95 `0.644 ms`. This measures local JSON catalog reads only; it is not an end-to-end UI SLO or the remaining 1,000-job/worktree/resource scale acceptance.
- The run built artifact `17352406651`, 13,920,083 bytes, archive SHA-256 `606515fd8e1b505b3e4dc642c93470ddf3c1434fa8762c81a21f3bc6ea7e3304`. Downloaded files are retained in `release-artifacts/run-2026-12-20-370f905-v2-preview/`; independent hashes matched the embedded manifest:

| Artifact | Size | SHA-256 |
| --- | ---: | --- |
| Standalone EXE | 22,278,656 bytes | `8063a7042f35567435c9bbc2dd82bc6d01c4363e5e65412759624020841f0701` |
| x64 NSIS setup | 5,742,096 bytes | `c3e0e8824591f1708dfea6262133a609a617f0b1125b55b42f54ae7ec4035e6d` |
| VS Code extension | 10,854 bytes | `98fff9f894d94ddebd0e0bceb19eb1eac9eb0d71eeeb1eb458d2c3d8206f0aa0` |

- The EXE and installer report `NotSigned`. These are preview artifacts, not a public release. This CI runner is Windows Server 2025, not a Windows 10/11 client install or migration acceptance.

## App Server handshake metadata review — 2026-12-20

- The current stable Codex release checked is `0.179.0`; `0.180.0-alpha.8` is a prerelease and is not the acceptance baseline. The official `InitializeParams.clientInfo` schema supports `name`, optional `title`, and `version`: [stable protocol source](https://github.com/openai/codex/blob/rust-v0.179.0/codex-rs/app-server-protocol/src/protocol/v1.rs#L722-L743). The runtime now sends all three fields, with the product title `Webtanan Codex Studio`, and the fake-server test asserts it.
- The local global CLI reports `codex-cli 0.178.0`. It was not upgraded while Codex Desktop, VS Code, and related CLI processes were running. The App Server integration guide marks some client workflow integration experimental; stable protocol compatibility and end-to-end account acceptance remain separate checks: [official integration guide](https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md#app-server-integration-experimental).
- GitHub Actions [run 50587896088](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50587896088) passed frontend, Ubuntu and Windows core, Clippy, workspace tests, official stable App Server integration, Windows native build, VSIX packaging and the install/uninstall preservation smoke. GitHub Pages [run 50587894925](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50587894925) also succeeded.
- The downloaded Windows preview is under `release-artifacts/run-2026-12-20-7a2fc45-v2-preview/`. Independent SHA-256 checks matched all entries in its manifest:

| Artifact | Size | SHA-256 |
| --- | ---: | --- |
| Standalone EXE | 22,278,656 bytes | `25aec7e3a2085213cee9d8a8625b6567bdab5ee22f91c7953be4a16696d00333` |
| x64 NSIS setup | 5,743,213 bytes | `197b758b9aa0db912d899b43de7aa47bcf44c408802c3f74b64724199345c874` |
| VS Code extension | 10,854 bytes | `afb236f975701b96438f04ac38a2d7025887ab8d29d09eae6d8ebaf840daab7e` |

- The EXE and installer are unsigned previews; no public release was published. No live account or external inference turn was used for this change. Local `cargo fmt --all -- --check` and `git diff --check` passed; local Rust linking remains unavailable because MSVC `link.exe` is missing.

## Daily command-log archive — CI run (2026-12-20)

- Commit `e1dbfb3d9f2266f0580de9c2828a4456abe97fb4` groups retained command logs by the user's local calendar day and sorts each day's entries newest first. The log text remains paged and rendered as plain text; the archive remains opt-in, scope-bound, encrypted at rest, and limited by its existing retention policy.
- Local checks on Windows: `npm.cmd test` passed 81/81; `npm.cmd run build` passed with TypeScript and Vite 6.4.6; the full Moli 1.1.30 UI suite passed with a two-day archive fixture; `git diff --check` passed; `npm.cmd run check:secrets` passed for 213 source paths. Node.js was 26.13.0. The Moli and Vite test servers were stopped after verification.
- GitHub Actions [run 50581914289](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50581914289) passed frontend, Ubuntu core, Windows core, the official stable Codex App Server checks, and the Windows preview job. The Windows job built the standalone EXE, NSIS installer and VSIX, generated `SHA256SUMS.txt`, and passed the synthetic install/uninstall preservation smoke. GitHub Pages deployment [run 50581912930](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50581912930) also succeeded.
- GitHub's artifact metadata request timed out before its artifact ID or archive digest could be recorded. The downloaded files were checked against all three entries in `SHA256SUMS.txt` with `Get-FileHash -Algorithm SHA256`; every file matched. The files are retained under `release-artifacts/run-48-v2-preview-2026-12-20/`. They remain unsigned; no public release was published and no in-place installation touched the active user profile.

| Artifact | Size | SHA-256 | Local path |
| --- | ---: | --- | --- |
| Standalone EXE | 22,277,632 bytes | `3b655145b5d6c231177a40029577c35895c8c452f90cd6e80ba84266ccc05a11` | `release-artifacts/run-48-v2-preview-2026-12-20/target/release/codex-account-manager.exe` |
| x64 NSIS setup | 5,740,919 bytes | `e0ce8b154dacb072f8fd4a5e699535101e55da879e8d9c36a7f53680d0b2692a` | `release-artifacts/run-48-v2-preview-2026-12-20/target/release/bundle/nsis/Codex Account Manager_0.1.8_x64-setup.exe` |
| VS Code extension | 10,854 bytes | `e833a01a2d94131032a809f2afdb1727ec85beb618fa924c988c3b6144fe8458` | `release-artifacts/run-48-v2-preview-2026-12-20/apps/vscode-extension/codex-account-manager-0.1.8.vsix` |

## Safe chat Markdown and current Windows preview — CI run #47 (2026-12-19)

- Source commit `f63f5932f0d2ca4df9610382a731dcc49ed33166` passed GitHub Actions [run #47](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50518472076) and GitHub Pages [run #98](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50518471585). The native Windows EXE/NSIS build compiled `tauri-plugin-opener 2.7.3`, VSIX packaging succeeded, and the synthetic per-user install/uninstall preservation smoke passed.
- Assistant prose renders through `react-markdown` with GFM and `rehype-sanitize`; raw HTML is skipped. Images never load remote sources and display alt text only. Links are limited to explicit HTTP(S) URLs without embedded credentials and open through the scoped Tauri opener permission only after a click. Existing fenced-code copy, LTR direction and streaming behavior remain.
- Local checks: desktop production build on Vite `6.4.6`; 79 Node tests; complete Moli UI flow plus assertions for GFM, safe link routing, inert images and skipped raw HTML; `cargo fmt --all -- --check`; `git diff --check`; secret scan; and `npm audit --omit=dev` (0 advisories). Full npm audit still reports 7 moderate development-only advisories through `@vscode/vsce`.
- The Vite build emits a 506.05 kB main JS chunk and a separate 174.95 kB lazy Markdown chunk. The previous critical Vite advisory affecting versions through `6.4.5` is resolved by lockfile version `6.4.6`.
- The local `cargo check -p codex-account-manager --features studio-v2` could not compile because `link.exe` is absent in this shell; CI's native Windows build passed. The Moli fixture makes no external network request and does not launch a system browser, so actual browser launch from the installed native application remains untested.
- GitHub artifact ID `17321389947`, name `codex-account-manager-windows-preview`, size 13,917,063 bytes and archive digest `sha256:4e6df39c2914d1e3e1685c6e44cc4973aa1cec78301346c4fe5cd82f63c2b228`. It was not downloaded locally; per-file manifest hashes were not independently checked. This is an unsigned preview and no public release was published.

## Windows project-path alias fix and latest V2 preview — GitHub Actions run #46 (2026-12-19)

- Source commit: `cd05e186765cca8b442b15f3a086c97e467268c0` (documentation-only changes after runtime fix `a9ab0c50916b8d7a65e3875d0553f840847e5328`). GitHub Actions [run #46](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50511215394) passed Ubuntu core, Windows core, frontend, and Windows preview. The runtime fix and Windows regression test were first validated in [run #45](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50509703494), then passed again in run #46.
- `codex-runtime` now canonicalizes both absolute Windows project paths before comparing them. This handles Codex reporting a long path when the caller supplied the same directory through its 8.3 short alias. The Windows-only regression test and the full Windows workspace suite passed. The Windows core job also passed Clippy, formatting, and all nine targeted App Server integration tests against official Codex CLI `0.179.0`, including native history and resume.
- The Windows preview job rebuilt the standalone EXE, NSIS setup and VSIX, created `SHA256SUMS.txt`, and passed the expanded per-user install/uninstall preservation smoke for synthetic app, profile, Codex-home and VS Code data.
- Uploaded artifact ID `17319382143`, `codex-account-manager-windows-preview`, is 13,648,125 bytes. GitHub artifact metadata reports archive digest `sha256:0c8734e84a5439d285a502051749b239a1a99f8319745d3267c1407b291763cd`. The archive was not downloaded locally in this session, so its embedded per-file hashes have not been independently verified here. The latest locally downloaded and individually verified files remain the older run #37 preview under `release-artifacts/run-37-v2-preview-2026-12-19/`.
- Local `cargo fmt --all -- --check` and `git diff --check` passed. Local Cargo tests/Clippy could not compile because this shell has no MSVC `link.exe`; Windows CI completed those checks successfully. No real account or profile migration was tested. Artifacts remain unsigned previews; no public release was published.

## Expanded Windows install/uninstall preservation smoke — GitHub Actions run #38 (2026-12-19)

- Source commit: `ecdd677da00610b3eb4a0dbeab016fd08a094108`. GitHub Actions [run #38](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50498495551) passed Ubuntu core, Windows core, frontend, and Windows preview.
- The Windows preview job built the EXE, NSIS setup, and VSIX, then passed the expanded `Smoke-test install and uninstall data preservation` step. In addition to verifying per-user registration and executable install/removal, the smoke checks eight synthetic files in the application data directory, a generated `.codex-hub` profile and its VS Code user-data/extensions directories. It asserts every file's contents survive both install and uninstall, then removes only the generated fixtures and empty directories. The account-shaped `auth.json` contains a dummy test string, not credentials. The app is not launched and no real user profile is inspected.
- Uploaded artifact ID `17313719051`, `codex-account-manager-windows-preview`, is 13,642,068 bytes. GitHub's artifact metadata reports archive digest `sha256:9c27f92f8dd144c42bf321e3bc1ca3cec7ae38452701367f131b4e8e875a9d6f`. An unauthenticated download returned HTTP 401 and no local copy was obtained, so no individual hashes for run #38 are claimed here.
- The latest locally downloaded and individually hash-verified files remain the run #37 preview in `release-artifacts/run-37-v2-preview-2026-12-19/` (hashes are recorded below). The product sources are identical between runs #37 and #38; `ecdd677` changes only the CI smoke script. Real-profile migration and Windows 10/11 client acceptance remain open.

## Windows V2 preview artifact and installer smoke — GitHub Actions run #37 (2026-12-19)

- Source commit: `aab311bda19a70bc54a9116cff3e884e6106beb5`. GitHub Actions [run #37](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50496020551) passed Ubuntu core, Windows core, frontend, and Windows preview.
- The Windows preview job's `Smoke-test install and uninstall data preservation` step passed on the disposable hosted runner. Its fail-closed checks install the NSIS package silently, verify one per-user uninstall registration and the installed EXE, ensure a synthetic marker under the app-data directory is unchanged after install and uninstall, and confirm the installed EXE is removed. This is an isolated package smoke test; it does not migrate or inspect a real account profile.
- Uploaded artifact `codex-account-manager-windows-preview` is 13,647,870 bytes; archive SHA-256: `6ab32a5208fbd72860ec58991419870d07f50896203b6595ffc4f2501c0bbd6d`. The downloaded archive and extracted files are retained under the ignored local directory `release-artifacts/run-37-v2-preview-2026-12-19/`.

| Artifact | Size | SHA-256 | Metadata |
| --- | ---: | --- | --- |
| Standalone EXE | 21,874,176 bytes | `351668636add4302f06a54e3edc230943b40e71b261255a8c638d4332ce8ed83` | x64 PE (`0x8664`), version `0.1.8`, Authenticode `NotSigned` |
| NSIS setup | 5,628,040 bytes | `5526f2a8b7b0629e31f93236505b0cc6fc366e0876cd8efe9183611d3bc58cf5` | x64 package, 32-bit bootstrapper PE (`0x014C`), version `0.1.8`, Authenticode `NotSigned` |
| VS Code extension | 10,854 bytes | `975d83cab256f746ed46e1acc8c6005b6338a5762df24e274859aba15a02403d` | VSIX version `0.1.8`, publisher `webtanan` |

- `SHA256SUMS.txt` contains the three artifact entries shown above, and all three hashes independently matched the extracted files. This is an unsigned preview artifact, not a public GitHub release. The current Windows 10 profile already has version `0.1.8`; no in-place upgrade or migration was attempted. Windows 11 acceptance, real-profile retention, live authorized-account acceptance, signing, independent security review, and owner-approved publication remain open.

## اصلاح alias مسیر پروژه در ویندوز و آخرین preview نسخهٔ V2 — اجرای GitHub Actions شمارهٔ ۴۶ (۲۰۲۶-۱۲-۱۹)

- commit منبع `cd05e186765cca8b442b15f3a086c97e467268c0` (فقط تغییر مستندات پس از fix runtime در `a9ab0c50916b8d7a65e3875d0553f840847e5328`) است. اجرای [شمارهٔ ۴۶ Actions](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50511215394) در Ubuntu core، Windows core، فرانت‌اند و preview ویندوز موفق شد. fix و آزمون رگرسیون ابتدا در [اجرای ۴۵](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50509703494) و دوباره در ۴۶ گذشتند.
- `codex-runtime` اکنون پیش از مقایسه، هر دو مسیر مطلق ویندوز را canonicalize می‌کند. این کار اختلاف بین alias کوتاه 8.3 و مسیر کامل همان پوشه را پوشش می‌دهد. آزمون رگرسیون مخصوص Windows و کل مجموعهٔ workspace روی Windows موفق شدند. job ویندوز همچنین Clippy، قالب‌بندی و هر ۹ آزمون هدفمند App Server با Codex CLI رسمی `0.179.0`، از جمله تاریخچه و ادامهٔ نشست، را گذراند.
- job preview ویندوز، EXE مستقل، نصب‌کنندهٔ NSIS و VSIX را دوباره ساخت، `SHA256SUMS.txt` را ایجاد کرد و smoke-test نصب/حذف per-user را برای داده‌های ساختگی برنامه، پروفایل، Codex-home و VS Code گذراند.
- artifact با شناسهٔ `17319382143` و نام `codex-account-manager-windows-preview` اندازهٔ ۱۳٬۶۴۸٬۱۲۵ بایت دارد. metadata گیت‌هاب digest آرشیو `sha256:0c8734e84a5439d285a502051749b239a1a99f8319745d3267c1407b291763cd` را گزارش می‌کند. آرشیو در این نشست محلی دریافت نشد؛ بنابراین هش‌های تکی داخل manifest مستقل بررسی نشده‌اند. آخرین فایل‌های دانلود و مستقل بررسی‌شده هنوز preview قدیمی‌تر اجرای ۳۷ در `release-artifacts/run-37-v2-preview-2026-12-19/` هستند.
- `cargo fmt --all -- --check` و `git diff --check` محلی موفق شدند. تست و Clippy محلی به‌دلیل نبود MSVC `link.exe` در این نشست compile نشدند؛ CI ویندوز هر دو را با موفقیت اجرا کرد. حساب واقعی یا مهاجرت پروفایل واقعی آزموده نشد. خروجی‌ها preview امضانشده هستند و انتشار عمومی انجام نشد.

## آزمون گستردهٔ نگهداری داده هنگام نصب/حذف ویندوز — اجرای GitHub Actions شمارهٔ ۳۸ (۲۰۲۶-۱۲-۱۹)

- commit منبع `ecdd677da00610b3eb4a0dbeab016fd08a094108` است. اجرای [شمارهٔ ۳۸ Actions](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50498495551) در Ubuntu core، Windows core، فرانت‌اند و ساخت preview ویندوز موفق شد.
- job ویندوز EXE، نصب‌کنندهٔ NSIS و VSIX را ساخت و گام گسترش‌یافتهٔ `Smoke-test install and uninstall data preservation` را گذراند. علاوه بر ثبت نصب per-user و نصب/حذف EXE، هشت فایل ساختگی در پوشهٔ دادهٔ برنامه، یک پروفایل ساختگی `.codex-hub` و پوشه‌های VS Code آن را بررسی کرد. محتوای فایل‌ها پس از نصب و حذف باید ثابت بماند؛ سپس فقط fixtureهای تولیدشده و پوشه‌های خالی پاک می‌شوند. `auth.json` شامل متن آزمایشی ساختگی است و اعتبارنامه نیست. برنامه اجرا و پروفایل واقعی کاربر بررسی نشد.
- artifact با شناسهٔ `17313719051` و نام `codex-account-manager-windows-preview` اندازهٔ ۱۳٬۶۴۲٬۰۶۸ بایت دارد. metadata گیت‌هاب digest آرشیو `sha256:9c27f92f8dd144c42bf321e3bc1ca3cec7ae38452701367f131b4e8e875a9d6f` را نشان می‌دهد. دانلود بدون احراز هویت با HTTP 401 رد شد و نسخهٔ محلی این artifact دریافت نشد؛ بنابراین هش جداگانهٔ فایل‌های اجرای ۳۸ را ادعا نمی‌کنیم.
- آخرین فایل‌هایی که به‌طور محلی دریافت و هش تک‌تکشان بررسی شد، preview اجرای ۳۷ در `release-artifacts/run-37-v2-preview-2026-12-19/` است و هش‌هایش در بخش پایین ثبت شده. سورس محصول بین اجرای ۳۷ و ۳۸ یکسان است؛ commit `ecdd677` فقط اسکریپت smoke-test در CI را تغییر داد. مهاجرت پروفایل واقعی و پذیرش کاربر در Windows 10/11 همچنان باز است.

## بررسی خروجی preview ویندوز و آزمون نصب — اجرای GitHub Actions شمارهٔ ۳۷ (۲۰۲۶-۱۲-۱۹)

- commit منبع `aab311bda19a70bc54a9116cff3e884e6106beb5` است. اجرای [شمارهٔ ۳۷ Actions](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50496020551) در Ubuntu core، Windows core، فرانت‌اند و ساخت preview ویندوز موفق شد.
- گام `Smoke-test install and uninstall data preservation` روی runner موقت Windows موفق شد. اسکریپت fail-closed نصب بی‌صدا را انجام می‌دهد، ثبت uninstall per-user و وجود EXE را می‌سنجد، ثابت‌ماندن نشانگر ساختگی در پوشهٔ app-data بعد از نصب و حذف را بررسی می‌کند و حذف EXE نصب‌شده را تأیید می‌کند. این smoke ایزوله، پروفایل واقعی حساب را مهاجرت یا بررسی نمی‌کند.
- artifact با نام `codex-account-manager-windows-preview` اندازهٔ ۱۳٬۶۴۷٬۸۷۰ بایت دارد؛ SHA-256 آرشیو `6ab32a5208fbd72860ec58991419870d07f50896203b6595ffc4f2501c0bbd6d` است. آرشیو و فایل‌های استخراج‌شده در مسیر محلیِ نادیده‌گرفته‌شدهٔ `release-artifacts/run-37-v2-preview-2026-12-19/` نگهداری می‌شوند.

| فایل | اندازه | SHA-256 | فراداده |
| --- | ---: | --- | --- |
| EXE مستقل | ۲۱٬۸۷۴٬۱۷۶ بایت | `351668636add4302f06a54e3edc230943b40e71b261255a8c638d4332ce8ed83` | PE x64 (`0x8664`)، نسخهٔ `0.1.8`، Authenticode برابر `NotSigned` |
| نصب‌کنندهٔ NSIS | ۵٬۶۲۸٬۰۴۰ بایت | `5526f2a8b7b0629e31f93236505b0cc6fc366e0876cd8efe9183611d3bc58cf5` | بستهٔ x64 با bootstrapper سی‌ودوبیتی (`0x014C`)، نسخهٔ `0.1.8`، Authenticode برابر `NotSigned` |
| افزونهٔ VS Code | ۱۰٬۸۵۴ بایت | `975d83cab256f746ed46e1acc8c6005b6338a5762df24e274859aba15a02403d` | نسخهٔ VSIX `0.1.8`، ناشر `webtanan` |

- سه مدخل `SHA256SUMS.txt` با هش فایل‌های استخراج‌شده مستقل تطبیق داده شد. این artifact پیش‌نمایش و بدون امضا است و نسخهٔ عمومی GitHub نیست. نسخهٔ `0.1.8` روی پروفایل Windows 10 فعلی از قبل نصب است؛ ارتقا یا مهاجرت روی آن انجام نشد. پذیرش Windows 11، نگهداری دادهٔ پروفایل واقعی، حساب مجاز زنده، امضای فایل، بازبینی مستقل امنیت و انتشار با تأیید مالک همچنان باز هستند.

## Persistent Codex Studio session — 2026-12-18

- Tested source: `9e2d0f7`, Windows 10 Enterprise x64, build 19045. The `TextSession` keeps one initialized official App Server process for one authorized Codex home and project. Turns, project chat pages, history, model/Skills inventory, and configuration reads can reuse it. The desktop transfers an idle connection only when project scope, home, and account identity fingerprint still match; a login retires idle sessions.
- The ignored `official_token_measurement_uses_the_native_resume_checkpoint` integration passed separately against installed npm CLI `codex-cli 0.178.0` and VS Code bundled CLI `codex-cli 0.179.0-alpha.5.1`. It made three synthetic turns: first chat, second chat, then resume of the first. It also read the project catalog and first chat history between turns. The App Server PID stayed the same throughout; fixture usage was 4 tokens per turn and 8 total in the resumed first thread.
- Each run used a fresh temporary Codex home and the test's loopback-only Responses fixture. No signed-in account, pre-existing user conversation, real prompt, or external model endpoint was used.
- `cargo test --locked -p codex-runtime`: 69 passed, 9 ignored. `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --features studio-v2 --locked`: 10 passed. `cargo clippy --locked -p codex-runtime -- -D warnings`, `cargo fmt --all -- --check`, and `npm run check:secrets`: passed.
- A first version of the persistent-session integration failed on the resumed turn because the live process did not replay the native usage checkpoint. The session now carries a bounded 256-thread token checkpoint cache and seeds the next turn's reported usage from it; the corrected test passed on both official binaries. If native counts reset, subtraction fails closed and the turn delta remains unknown.
- Still unverified: the owner's real signed-in account, live authorized turn, identity refresh by a running server, GUI chat switching, install/upgrade data retention, Windows 11, and release signing.

## Current stable Codex App Server compatibility — 2026-12-18

- Tested with the official `@openai/codex@0.179.0` Windows x64 package. `codex.exe --version` returned `codex-cli 0.179.0`; executable SHA-256: `A6820F2E507DA17CA63F7D27B0AB1DAE8481895F99F8F3192924C6C0FDDD2213`.
- At checkout commit `64360aa` (documentation-only commit after artifact source `ace9b4b`; runtime source unchanged), eight targeted official App Server integration tests passed on Windows 10 Enterprise x64: empty-home project catalog, read-only thread start, history/attachment/resume, Skills inventory and explicit invocation, usage checkpoints across chat switching and resume, unavailable MCP reporting, explicit file approval accept/decline/stop, and configuration/rules inventory without connecting to MCP.
- Each case used a fresh temporary Codex home. Turn tests used a loopback Responses fixture; no signed-in account, real prompt, or external inference endpoint was used. This confirms protocol compatibility for these cases, not live account behavior or Windows 11 acceptance.
- Version references: [Codex 0.179.0 release notes](https://github.com/openai/codex/releases/tag/rust-v0.179.0) and the [official App Server integration reference](https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md).

## Resumed-turn permission override — 2026-12-18

- Tested source commit: `deafd40`, Windows 10 Enterprise x64, build 19045, against the official `@openai/codex@0.179.0` executable listed above.
- Added `official_full_access_can_be_downgraded_on_same_thread_resume`. On one App Server PID and one thread, the synthetic test completes a Full Access turn, resumes that same thread in read-only mode, then explicitly opts back into Full Access. All three turns completed against the loopback Responses fixture.
- The initial `thread/start` response is still checked against the requested model provider, approval policy, reviewer, and sandbox. On `thread/resume`, the persisted policy describes the saved thread; each `turn/start` carries the policy requested for that turn. This follows the official [`TurnStartParams` schema](https://github.com/openai/codex/blob/rust-v0.179.0/codex-rs/app-server-protocol/schema/typescript/v2/TurnStartParams.ts), which defines `approvalPolicy` and `sandboxPolicy` as current-turn overrides.
- Focused official-binary regression: 1 passed. Full `cargo test --locked -p codex-runtime`: 69 passed, 10 ignored. Runtime Clippy with `-D warnings` and `cargo fmt --all -- --check` passed.
- No account credentials or external inference were used. This does not establish a live-account turn, GUI resume behavior, migration safety, Windows 11 acceptance, or installation behavior.

## Artifact rebuild including resumed-turn permission fix — 2026-12-18

- Build checkout: `0af038e` on Windows 10 Enterprise x64, build 19045; runtime change in `deafd40`; version `0.1.8`. `npm run desktop:build` produced the standalone EXE and NSIS installer, and `npm run extension:package` produced the VSIX.
- SHA-256 and sizes:

| Artifact | Local path | Size | SHA-256 |
| --- | --- | ---: | --- |
| Standalone EXE | `target/release/codex-account-manager.exe` | 21,863,936 bytes | `BDD15B03A875D1D584372A0406ABE94ADA19A9E11FD1015FC725746B71CF17DB` |
| NSIS installer | `target/release/bundle/nsis/Codex Account Manager_0.1.8_x64-setup.exe` | 5,623,362 bytes | `01CCEB9E11A297056D5C5A50D987422AF786D28C81425E61508AD56BEFADB990` |
| VS Code extension | `apps/vscode-extension/codex-account-manager-0.1.8.vsix` | 10,854 bytes | `1CD77C230438AB72E620DE5AD92BEC2338F5E4B754A107BCA337EC09470626D0` |

- Windows Authenticode reports the EXE and installer as `NotSigned`; the VSIX has no publisher signature. No installation or upgrade was performed, no active account data was touched, and no public release was published.

## Final artifact rebuild after access-mode rename — 2026-12-18

- Full build source: `5640532` on Windows 10 Enterprise x64, build 19045; package version `0.1.8`. `installer/build.ps1` completed through `target/build-v2-deps-env.cmd`, rebuilding the desktop release, NSIS installer and VSIX. After the access-mode enum rename in `ace9b4b`, the desktop release and NSIS installer were rebuilt with `npm run desktop:build`; the VSIX was rebuilt with `npm run extension:package`. The Tauri `studio-v2` tests (10/10), Clippy, desktop production build and extension packaging passed on `ace9b4b`.
- Build validation passed: TypeScript, desktop tests (76/76), extension tests (4/4), credential scan (208 source paths), and workspace Rust tests (189 passed, 9 official-binary/sandbox cases ignored). The separate Tauri `studio-v2` test run passed 10/10. The native three-turn runtime test passed against both installed Codex CLI versions as recorded above.
- `npm audit --omit=dev` exited successfully. `npm ci` reported 11 vulnerabilities in the complete npm dependency tree: 8 moderate, 2 high and 1 critical, including development dependencies. Vite repeated the existing 503.51 kB chunk-size warning.

| Artifact | Local path | Size | SHA-256 |
| --- | --- | ---: | --- |
| Standalone EXE | `target/release/codex-account-manager.exe` | 21,863,936 bytes | `ECE4E5CF16C542EDECB6D51F462E84312A063423C113E9196F86CE69C6C4DAFE` |
| NSIS installer | `target/release/bundle/nsis/Codex Account Manager_0.1.8_x64-setup.exe` | 5,620,297 bytes | `11B2408C8E5FD107400D4EC2E6873D535148799F77D8171A68CA7ED01542B348` |
| VS Code extension | `apps/vscode-extension/codex-account-manager-0.1.8.vsix` | 10,854 bytes | `8DF2C985B9730FBC54831D04246271FA732420CCA1AD39CA885F419953F5D462` |

- The listed artifacts were rebuilt from source `ace9b4b`. Windows Authenticode reports the EXE and installer as `NotSigned`. No install or upgrade was run against the active user profile, and no GitHub release was published. Disposable Windows 10/11 migration acceptance and verifiable code signing remain release blockers.

## Native Codex App Server smoke — 2026-12-18

- Tested source: `a4bbad6` on Windows 10 x64. Installed official binaries: npm CLI `codex-cli 0.178.0`; VS Code extension CLI `codex-cli 0.179.0-alpha.5.1`.
- For each binary, the `codex-runtime` probe passed its native `initialize` handshake and, separately, an empty `thread/list` catalog probe in a fresh temporary Codex home. No signed-in account was used, no model turn was started, and no existing conversation was resumed.
- The first cold probe exceeded the previous 10-second initialization deadline. Initialization now has a 30-second deadline; ordinary RPC requests retain the 10-second deadline. Subsequent isolated-home probes passed for both binaries.
- `cargo test --locked -p codex-runtime`: 68 passed, 9 ignored (official-binary or Windows-sandbox acceptance); `cargo fmt --all -- --check` and `cargo clippy --locked -p codex-runtime -- -D warnings`: passed.
- With `CODEX_STUDIO_TEST_EXE` set separately to each installed binary, these previously ignored integration cases also passed on both versions: `official_project_catalog_in_an_empty_home`, `official_inventory_reads_effective_configuration_without_connecting_mcp`, and `official_skill_inventory_and_explicit_invocation`. The Skills turn used only the test's synthetic loopback Responses server. These results validate protocol handling against the installed binaries, not the owner's real native configuration or account.
- This establishes protocol startup/catalog compatibility only. It does not complete the authorized-account turn, same-account resume, Skills/Rules/MCP comparison, or Windows 11 acceptance.

## Integrated V2 Windows build — 2026-12-18

Validation started from `main` at `4181413`; the tested source was committed and pushed as `d643d08` after validation. Package version remains `0.1.8`. The build ran on Microsoft Windows 10 Enterprise x64, build 19045. `installer/build.ps1` completed through `target/build-v2-deps-env.cmd`, producing the Windows x64 executable, NSIS installer, and VS Code extension package.

- `npm ci`, workspace TypeScript checks, desktop tests (76/76), extension tests (4/4), and the credential-pattern scan (206 source paths) passed. `npm audit --omit=dev` reported no production dependency advisories; the full audit reported 11 advisories in the dependency tree, including development dependencies.
- Rust workspace tests passed: 188 passed, 9 ignored. The ignored fixtures require the official Codex executable and/or a native Windows sandbox. Prior checks also passed `cargo fmt --check`, Clippy with warnings denied, and the desktop `studio-v2` feature check.
- The Tauri application package was additionally tested with `cmd /c target\build-v2-deps-env.cmd cargo test --manifest-path apps\desktop\src-tauri\Cargo.toml --features studio-v2 --locked`: 10 passed, 0 failed on Windows 10 x64. These are desktop crate unit tests; they do not exercise installer upgrades or a live Codex session.
- The complete synthetic UI suite passed through the Edge headless CDP session, including workflow transfer and confirmation that no run is dispatched automatically. Moli passed the workflow and transfer scenarios, then its scroll-geometry assertion timed out at the long-transcript check; this assertion passed in Edge with layout enabled.
- Vite emitted a bundle-size advisory for the 503.51 kB minified JavaScript chunk. This is a build warning, not a failed build.

Build artifacts and SHA-256:

| Artifact | Path | SHA-256 |
| --- | --- | --- |
| Standalone executable | `target/release/codex-account-manager.exe` | `9FF00F966BA46083CEC6A1ECDF8871F38B21A68FF32B1D4E7712674F077DF7C8` |
| NSIS installer | `target/release/bundle/nsis/Codex Account Manager_0.1.8_x64-setup.exe` | `1EF3660EC0961539209D0847EA006F3581B7937568DF93F6A7F019A0F76205BD` |
| VS Code extension | `apps/vscode-extension/codex-account-manager-0.1.8.vsix` | `4A29816F28236D425EA9E6528DD182A73F40B46270F0E155672E3452FF6E248A` |

Still unverified: installation and upgrade against the user's existing account data, Windows 11 acceptance, live authentication/runtime checks with an official Codex installation, and code signing. Windows 10 build/test evidence above is not Windows 11 evidence. No GitHub release was published. The synthetic browser fixtures do not use real accounts or send real prompts.

## V2 course correction — durable workflow intent identity (2026-12-13)

Schema v14 records a source link when staging a reviewed workflow draft and atomically creates one workflow-run row with the existing native turn intent on explicit unchanged new-chat send. The unique key is project + plan revision + task, independent of profile; a second tracked intent is refused even if the first failed or was interrupted. No automatic retry or account switching. The same transaction checks current saved plan and selected memory revision, prerequisite reports, exact encrypted draft bytes/revision, and unresolved intents/attachments/queue; tracked starts are text-only/read-only, with model and budget controls unchanged. Native thread ID, turn ID and terminal status remain in turn_intents and are joined by intent ID. A trigger removes the staging association when the draft revision changes or the draft is deleted. Editing makes the draft ordinary chat text; v13 drafts are not retroactively linked. Queue staging/claim excludes linked drafts. A run record is an intent, not proof of completion; no runtime status UI or retry/recovery action is added here. Two new native fixture tests were written; Rust and desktop builds have not been run in this environment.

Actual SQLite smoke test: 6/6 passed using the exact committed schema blob aa7c9572b66747a482be7ec4bcd25cf796b8dfa0 and a synthetic v13 dependency schema. Cases: migration preserves old drafts without guessing links; unrelated slots and unchanged revisions preserve staging links; acknowledgement/edit clears only the matching scope link; deleting a draft removes only its staging link; duplicate task identity across two scopes rolls back the second intent; separate projects and the joined native lifecycle survive database reopen. Foreign key check passed. These are schema-level tests, not tests of the Rust transaction wrapper, DPAPI, native execution, or full application migration.

## V2 course correction — explicit workflow-to-chat draft bridge (2026-12-13)

A reviewed workflow packet can be staged in memory in the project view, then explicitly imported into a new empty draft under a user-selected ready account. Native staging uses one immediate transaction to check project/scope ownership, current saved plan, report prerequisites, optional memory revision, expected draft revision, empty prompt/attachments, deferred slot and unresolved turn intents. It stores text with DPAPI and never dispatches or creates a turn intent. The draft is then ordinary editable chat text; the existing explicit send path is unchanged. The pending transfer is local UI state, only one at a time, not persisted before import. No automatic account choice, access/skill grants, scheduler execution, or run/task linkage. Staging freshness applies at import, not subsequent manual sends. Added three Rust fixture tests, four TypeScript helper tests and synthetic IPC support; full UI/native validation remains outstanding.

Actual standalone Node 22.16.0 transfer tests: 4/4 passed. Strict TypeScript 5.8.3 helper check passed using a type-only stub of the unchanged WorkflowHandoff shape, not a full desktop build. Exact tested Git blobs: transfer ac916e9ee0954961ffe04cfd1141a9a01c10e37b, test ecee810e9cd6695bd26700e9a4705e35ae171723, context ffa1df2bb8d756200b9ad9374a0df6f91657cb9f. Added synthetic Moli scenario for occupied-draft refusal, destination scope and no automatic dispatch; not executed. Rust toolchain is unavailable in the local validation container.

## V2 course correction — explicitly selected memory context (2026-12-13)

The scheduler now supports on-demand local project memory loading, role-based field suggestions (no default selection), verbatim field preview, and explicit inclusion or removal. Inclusion re-reads memory and compares the entire snapshot and revision; a changed snapshot clears selections and requires review. Selection carries project, plan revision, task ID and memory revision. All packet variants include the same selected fields as unverified JSON data and enforce the existing complete packet limits. No automatic send, account changes, additional provider calls, or memory writes. Prepared text is a point-in-time preview, not a live lock; cross-window edits after the read may make it stale. A new preparation/task/plan or report refresh invalidates selection. Added a synthetic Moli scenario (not run).

Local Node 22.16.0 tests: 24/24 passed (7 new, 17 prior); TypeScript 5.8.3 strict noEmit for pure helper modules passed. Tested blobs: memory context 0243e45667e59e041de0906b93daaf3778dbfec4, handoff 71988ad370b006659cec1693d16e00df6756a27a, test 7ba06c5fdedb33b3d1b81df93e6995fd2961e946. Full desktop and Windows/Rust integration remains unverified.

## V2 course correction — project memory (2026-12-13)

Schema v13 adds one DPAPI-protected note envelope per project, with a separate monotonic revision and compare-and-swap write. Four bounded fields (architecture, constraints, evidence, open issues) are manual, unverified notes. The envelope binds project and revision; clearing preserves the revision. The project dialog loads/saves explicitly, retains edits on conflict, guards unsaved close/reload, and never attaches notes to chat, skills, or agent execution. Notes are shared within the local project, not a profile-specific memory; no automatic cross-account sharing or inference. Logical overwrite does not securely wipe prior disk pages. Four Rust tests (one Windows-only) and a synthetic IPC fixture added. Native compile/DPAPI and integrated desktop tests remain unexecuted.

## V2 course correction — exact repeated-context elimination (2026-12-13)

Added an optional dictionary representation for direct prerequisite reports. Only exact repeated nonempty strings are pooled, with literal task IDs, explicit columns and zero-based reference semantics. No fuzzy matching, trimming, history modification, report deletion, or semantic summarization. The alternative is available only when it fits both composer limits and improves on the standard and any available tabular variant, including the explanatory header overhead. The user explicitly chooses standard, tabular, or pooled format; standard remains the default. Review before sending: a lossless serialization does not establish model comprehension or token savings.

Standalone Node 22.16.0 context and scheduler tests: 13/13 passed (4 new, 9 existing). Strict TypeScript helper check passed with TypeScript 5.8.3. Tested blob IDs: context ffa1df2bb8d756200b9ad9374a0df6f91657cb9f, handoff 4c8f2ee3d2d71fe037ca24feb6da006494036777, new test cf27963b80dcb02db3b93bcd7af233c3d5cfaad9. Full React/desktop build and native Windows tests remain unexecuted.

## V2 course correction — measured local context sizing and lossless compact packets (2026-12-13)

Added a shared UTF-8 byte/UTF-16 unit limit for composer text and scheduled packets (16 KiB and 8192 units). The composer displays the actual draft text size, excluding skills, attachments, hidden context and history. Prepared workflow packets retain the standard format by default; an explicit compact option uses named columns and rows instead of repeated report object keys. Every field and direct dependency remains intact, including Unicode, punctuation and evidence/authorization warnings. The compact option appears only if it fits both limits and saves bytes over the complete standard packet. No silent clipping, automatic send, inference, account change or token estimate. Measured byte savings do not establish model token or cost savings.

Four new standalone context tests and five existing scheduler tests passed locally on Node 22.16.0; TypeScript 5.8.3 strict noEmit helper check passed. Tested helper blob beef35f32047463d5a10c1ca8f2a152bae907ba5, updated handoff blob 20a8020494be5ef6db9e5962650a0f33d26ff076 and test blob 3e36a9d1bf3957902c50b85332392d755ba1bd82. Full desktop and Rust/Windows integration remain untested here.

## V2 course correction — historical handoff archive and capacity management (2026-12-13)

Added a project-scoped archive index with count and capacity, read-only historical report preview and explicitly confirmed deletion of one historical revision. Native deletion is an immediate transaction checking the actual saved plan revision, archived revision strictly older than active, and expected report count. It never deletes current reports, plans or other projects; no automatic deletion. Historic text is not restored into active readiness or scheduling. The index is metadata, the selected report envelopes are decrypted through the existing read path. Original plan snapshots were not retained by earlier schemas, so only report text and revision/task IDs are recoverable. Deletion is logical SQLite deletion, not a secure disk wipe. Added native and synthetic UI scenarios; native/desktop execution is outstanding. No schema change.

## V2 course correction — dependency scheduler preparation (2026-12-13)

Added a native current-revision report snapshot that reads the encrypted plan and reports within one SQLite transaction, rejects stale revisions and inconsistent evidence, and preserves the historical read API. The workflow UI uses it and surfaces revision conflicts. A deterministic local scheduler orders report-ready candidates by dependency layer and plan order. A session-local pause hides candidates and clears the prepared packet; editing, changing selection or refreshing reports invalidates it. Explicit preparation builds a copyable bounded 16 KiB UTF-8 prompt from the existing role brief and direct prerequisite reports. Oversized packets are rejected rather than clipped. Reports remain unverified input; no automatic sending, execution receipts, account routing, or new inference concurrency. Snapshot freshness is at read time, not a reservation or live lock. Native test assertions and synthetic UI scenarios were added; native/full UI tests require separate execution.

## V2 course correction — shared handoff progress dashboard (2026-12-13)

Added a single revision-keyed report snapshot to Workflow Studio. Switching tasks no longer reloads all reports, and explicit refresh/record invalidates the snapshot. The dashboard counts reported, ready-for-report, waiting and incomplete tasks and shows report coverage, not verified execution. Unknown, duplicate, inconsistent or invalid reports fail closed. A dirty plan or revision conflict hides the snapshot. During a handoff write the dialog blocks editing, task switches and closing; native revision checks remain authoritative. The snapshot represents the saved revision opened by the user, not cross-window live synchronization; refresh is explicit. No automated agent start, quota changes, or account selection. Added standalone helper tests and a synthetic Moli scenario; native Windows and full integration remain unverified.

## V2 course correction — manual handoff editor and dependency packet (2026-12-13)

The workflow designer now exposes a revision-scoped report editor only for saved tasks. Direct prerequisites are shown as missing or manually reported; a bounded JSON packet includes only direct prerequisite reports in declared order and marks them unverified. No full conversation, automatic sharing, agent dispatch or account changes. Reports are immutable; the UI presents the saved report read-only. Unsaved report fields are local and may be lost when switching tasks, editing the plan or closing the dialog. Older records remain on disk; history UI and capacity management are still outstanding. Added four standalone helper tests and synthetic IPC fixtures; full UI/native tests remain unexecuted unless verified separately.

## V2 course correction — immutable revision-bound handoff storage (2026-12-13)

Schema v12 adds manually reported, DPAPI-protected evidence envelopes scoped to a project, saved plan revision and task ID. A transaction checks the actual current encrypted plan, task completeness and existing prerequisite reports before inserting an immutable record. The reports describe user-supplied evidence, not verified tests or authorization; no agent is started. Summary, file references, check notes and limitations are bounded; checks and limitations must be explicit. Old reports remain available through the revision-specific read API but never satisfy a new revision. A conservative 96-record lifetime cap per project fails closed without silent deletion; archive management is outstanding. Added two Rust tests and migration fixture updates. Native Rust and Windows tests remain unexecuted here.

## V2 course correction — role-specific task brief and persistence coverage (2026-12-13)

Reviewed the existing v11 persistence commit 643e16c. Added a local deterministic brief for seven roles, describing expected deliverables and prerequisite references without claiming completion. The editor previews the brief in English, with user-authored fields encoded as JSON data; incomplete or ambiguous prerequisite references suppress the preview. No account selection, grants, dispatch, or inference. The graph remains the authority for plan validation. Four standalone role-brief test cases were added. Added native tests for ciphertext envelope isolation and Windows DPAPI round-trip; native tests and full desktop integration have not been executed in this environment.

## V2 course correction — durable workflow plans (2026-12-13)

Workspace schema v11 stores one encrypted plan per registered project, with compare-and-swap revision updates. Empty plans retain a revision tombstone. DPAPI protects the serialized envelope (project ID, revision, tasks); native validation rechecks graph bounds, IDs, roles, policies, dependencies and cycles on save/read. Plans are not run intents or access grants. The designer loads from disk on open, offers explicit Save, prevents accidental dialog dismissal with unsaved edits, and retains edits on conflict or save failure. Closing the application without saving can still lose local edits. No account routing or dispatch. Added portable synthetic protector/catalog tests and updated migration/UI fixtures; these do not test DPAPI or real native execution. Full Rust/Windows and Moli tests remain unexecuted unless separately verified.

## V2 course correction — Agent Workflow Studio planning prototype (2026-12-13)

Added a project-local modal planning editor without unmounting the existing chat. Seven role definitions, editable objectives and planned model policies, a six-task development template, dependency stages, incomplete-task count, and add/remove/dependency controls. The pure graph validator enforces 12 tasks, four incoming and outgoing dependencies per task, eight levels, unique IDs, known prerequisites, no cycles and bounded text. A rejected edge leaves the plan unchanged. Up to 32 non-empty project plans remain in memory while Workspace is mounted; they are not persisted to disk and do not survive app restart. No account data, provider requests, tools, grants, dispatch or runtime progress are generated. Stages are dependency order, not simultaneous workers.

Standalone Node 22.16.0 tests: 6/6 passed; TypeScript 5.8.3 strict noEmit helper check passed. The local tested blob IDs are 9ac43eae5333224a138de4f3a6d0bf7641b6ce12 and c9a5f4bcfa83227553d6552e29419969c49450d0; compare against the committed tree. Added synthetic Moli scenario for template, cycle rejection, reopening and no dispatch; this integration scenario, full desktop build, native Rust and Windows tests remain unexecuted.

## V2 course correction — visible effective model and explicit fallback (2026-12-13)

The next-turn model/preset and effort are now visible with advanced options closed; the compact shortcut opens the model settings and focuses the policy control. Explicit manual choices invalidated by a refresh or known modality mismatch block new sends until corrected, and a deliberate reset to the native default is always available when settings are editable. A synthetic Moli scenario verifies Auto/Balanced selection is passed to the existing start command along with independently selected access mode. No change to active steering, accounts or quotas.

Verified the previous commit's exact helper and test blobs (4f6899d74ad979510e35889ec4ad905c9f9e0171 and ea4287869f7a573032bddf0e3add539b09be088f): Node 22.16.0 standalone helper tests 6/6 passed and TypeScript 5.8.3 strict noEmit passed. Full desktop, Moli, Rust and real Windows/Codex tests remain unexecuted here. These are not measured token savings.

## V2 course correction — local task-aware reasoning policies (2026-12-13)

Added a dependency-free local task heuristic and Eco/Balanced/Deep presets. Auto classifies the current draft in English/Persian, prioritizes complex/security work, and defaults unknown work to Balanced; explicit complex context prevents Eco. The selected model is retained, or a unique reported default is used only for a complete catalog. Automatic choices require known input modalities and listed reasoning levels. No suitable choice blocks new send (including explicit queued execution) rather than silently reverting to native defaults. Manual selection stays independent. The preview and submission derive from the same pure function; live follow-up policy is unchanged. No account selection, quota input, extra inference, budget change, or cost/quality guarantee. Refresh preserves explicit preferences and blocks send while loading. Corrected the synthetic review-checkbox selector to target its stable ID.

Six standalone TypeScript-helper tests and synthetic UI scenarios were added. Native Rust/Windows and full desktop integration remain unverified. See the commit verification for actual helper-test execution; do not treat synthetic tests as live inference results.

## V2 course correction — explicit model and reasoning selection (2026-12-13)

Added optional model/effort controls to the composer and typed submission path. No selection preserves native default behavior. An explicit selection is revalidated against model/list on the same initialized connection before starting or resuming a thread, including image modality when supplied. The chosen model is passed to thread start/resume and its returned model must match before inference. The documented model and effort are sent in turn/start; the UI labels effort as requested, not independently verified actual usage. Native thread defaults may change when overriding turn configuration; steering cannot change an active turn. Manual queued execution may use the current explicit choice; queue records still do not inherit model or access policy. No fallback, account changes, quota routing, or automatic task classification.

Added three synthetic Rust tests covering catalog selection, mismatching thread model, and turn effort payload. No Rust toolchain, live native Codex, Windows or integrated desktop build was run here. Verify installed schema support and actual model/effort before release. Reference: https://developers.openai.com/codex/app-server#turns

## V2 course correction — native model capability discovery (2026-12-13)

Added a bounded model/list catalog for the existing authorized OpenAI scope using the official App Server protocol. Requests exclude hidden models, explicitly select the existing provider, follow up to five pages of 20 entries, reject duplicate IDs/models/cursors and inconsistent default efforts, and report a partial result rather than guessing completeness. The composer exposes on-demand read-only catalog inspection; model and effort are not yet sent to inference. No provider/account switching, quota-based routing, speculative model IDs or automatic dispatch. Official reference: https://developers.openai.com/codex/app-server#models

Four synthetic Rust protocol tests and a Moli backend fixture were added. Native Rust, TypeScript project build, Moli and Windows tests have not run in this editing environment. This increment discovers capabilities; explicit model/effort application and policy routing are next.

## V2 course correction — explicit queued draft dispatch (2026-12-13)

Added a manually initiated text-only read-only queued-draft action to the composer. It uses the existing authorized desktop start path, current token budget and admission gate. Native code verifies the persisted prompt/revision, rejects attachments, skills and write/access grants, and atomically consumes the exact queue reference and records a turn intent. The encrypted draft is not deleted by the claim; only the existing native acknowledgement path may clear the submitted revision. If startup fails after claim, the reference is consumed and the draft remains available for explicit requeue; a crash before dispatch leaves a recoverable intent, not an automatically replayable task. Pending and review-required turn outcomes are shown as unresolved and can be explicitly reconciled. The current scheduler remains manual; there is no timer, automatic dispatch, identity change or increased concurrency.

Added two Rust catalog tests for atomic claim, repeated claim, wrong scope, revision changes, and recovery gating. Synthetic Moli backend supports the new option. Full Rust, desktop UI and native Windows tests were not run in this editing environment. No live release claim.

## V2 course correction — independent project admission rules (2026-12-13)

Added a typed admission check to the actual desktop start path under the run registry lock. Protected active/settling jobs count against the shared CURRENT_DISPATCH_LIMIT (still one). The check rejects a shared scope/home, the same project or overlapping canonical directory components (including nested projects and cross-project/private-home overlaps), and concurrent write-capable or Full Access claims. Windows case variants are compared conservatively. Distinct busy/conflict messages are translated. The worker revalidates its authorized profile/scope immediately before native launch, in addition to the existing thread checkpoint. No account selection, quota routing, automatic queue dispatch or new concurrency is enabled. This check is not filesystem containment: hardlinks, shared Git metadata, path mutations and OS-wide writers require separate validation.

Added five pure Rust policy tests (one Windows-specific). Rust toolchain and native Windows acceptance are unavailable; tests remain unexecuted. Verify integrated builds and real independent scopes before increasing the dispatch limit.

## V2 course correction — bounded wire request ledger and connection retirement (2026-12-13)

Transport tracks up to eight outstanding client request IDs, removes each exactly once on a reply, rejects unknown/duplicate IDs, and marks ambiguous writes or broken/malformed receive paths tainted. A tainted transport cannot issue more commands. Successful one-shot operations have a bounded 100 ms retirement window to consume outstanding late replies, without issuing requests or approving server actions; the connection is still closed and the operation result is not replaced by a retirement error. This ledger is a prerequisite, not proof of reusable native thread state. No persistent idle pool, retries, or new inference concurrency is enabled.

Added four pure protocol tests for correlation, capacity, failed writes and retirement without approval. Rust and Windows tests remain unexecuted in this editing environment. Live native behavior and any future idle reuse require validation.

## V2 course correction — managed connection telemetry (2026-12-13)

The on-demand resource panel reports the occupied process-local App Server leases and their enforced connection cap separately from the desktop chat dispatch limit and advisory hardware hint. The count includes connection setup and teardown; it is not an OS process census, does not report home paths, and does not include external CLI/IDE or login processes. A poisoned admission lock reports an unknown count rather than zero. Updated Rust admission assertions and the synthetic desktop resource fixture to distinguish 0/1 turn slots from 0/4 managed connections.

The Rust and Moli tests remain unexecuted in this editing environment; native Windows integration is outstanding. No persistent idle pool, parallel turn activation, or automatic account/queue dispatch was added.


## V2 course correction — bounded App Server connection admission (2026-12-13)

Added a dependency-free process-local lease manager used before launching each managed native App Server. It accepts only an explicit canonical absolute CODEX_HOME directory, rejects overlapping connections to the same canonical home, and caps managed connections at four (including probes, history, skills and configuration reads). Lease ownership is attached to ServerConnection and released after child/transport shutdown, including early failed starts and unwinding. Busy admission is mapped to the existing busy response. No account selection, quota changes, automatic retries or new inference concurrency; the desktop turn gate remains one. This is not a cross-process file lock, child-tree job object, measured resource budget, or enabled persistent pool. Login and external CLI/IDE processes are not managed by this lease.

Four pure Rust tests cover same-home exclusivity, capacity, unwind cleanup and simultaneous admission. Native Rust and Windows tests have not run in this editing environment. Verify process shutdown and interactions with separately launched tools before enabling reuse or independent parallel turns.

## V2 course correction — non-reusable queue IDs (2026-12-13)

Schema v10 migrates the v9 deferred-reference table to INTEGER PRIMARY KEY AUTOINCREMENT, preserving existing IDs, scope, revision and ordering. The old table is rebuilt in the existing migration transaction. IDs allocated under v10 cannot be reused after cancellation, so stale cancellation of a removed reference cannot remove a later row. No dispatch, provider or access policy changes. Added Rust tests for migration preservation and cancellation/reopen ID monotonicity. Native Rust and Windows builds remain unexecuted.

## V2 course correction — scoped deferred draft queue UI (2026-12-13)

Added local IPC to register a persisted text-only draft revision, list its authorized scope's references and cancel a reference without deleting text. Native identity checks and owned-thread checks remain in force. The composer exposes an explicit Add to queue action, distinct from send/steer; no execution options or Full Access grant are persisted. The sidebar lists the stored reference, revision, changed-draft and unresolved-work status with manual navigation and cancellation. Polling occurs only while the disclosure is open, with cancellation/refresh isolation. It is a review queue, not automatic scheduling; normal manual send remains independent, and changed or already-cleared references remain visible until removed.

Added synthetic UI assertions for queueing without dispatch, preserving prompt and cancellation. No live inference, Rust compiler, native Windows or Moli integration available in this environment; the full desktop build and UI scenario are not executed. No automatic dispatch or release claim.

## V2 course correction — durable deferred-draft queue foundation (2026-12-13)

Workspace schema v9 adds bounded metadata references to text-only encrypted drafts, with one reference per scope/slot, 16 per scope and 128 globally. The queue checks the exact saved revision, owned thread or empty unsent slot, and absence of attachments. Listing is FIFO and reports changed/cleared drafts, unfinished scope turns and unresolved thread steering. Cancellation deletes only the reference, not the draft. No plaintext, access grants, account changes, execution or retry is stored in this queue. A future dispatch must atomically revalidate authorization, current draft, pending work, policy, budget and intent; an unchanged draft is not approval. No desktop IPC or automatic scheduler is exposed yet.

Added three synthetic Rust catalog tests and adjusted old-schema migration fixtures. Rust and Windows tests have not run in this editing environment. No claim of live scheduling or release readiness.

## V2 course correction — host resource diagnostics (2026-12-13)

Added a local host sample using Rust available_parallelism and Win32 GlobalMemoryStatusEx for physical memory. Non-Windows or unavailable memory measurements remain unknown. A conservative additional-local-worker planning hint reserves 2 GiB for the system, estimates 2 GiB per worker, uses half the available CPU parallelism (minimum one) and caps planned CPU slots at four. The currently enforced global dispatch limit remains one. This is neither CPU utilization nor per-process memory accounting, hard resource enforcement or evidence that more inference capacity is available. The UI samples on demand while its disclosure is open and stops on close. Idle activity checks now skip profile/catalog reads when no protected runs exist. No provider calls, quota routing or automatic dispatch added.

Three pure Rust tests and a synthetic UI scenario are included. Rust compiler, Windows API integration, full desktop build and Moli execution are unavailable in this editing environment; tests have not been run. Reference: https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/nf-sysinfoapi-globalmemorystatusex

## V2 course correction — global project activity (2026-12-13)

Added a metadata-only desktop command and compact Workspace activity disclosure that polls local active runs independently of the selected project view. No native provider request, prompts or command output are returned. Existing profile fingerprint and authorized scope checks filter inaccessible runs. Status includes starting, running, stopping, pending file approval and settling a steering receipt. Clicking an entry reopens its project through the existing explicit authorization flow; it does not switch accounts or dispatch a message. Failed reads clear stale status rather than claiming no runs. Polling stops when Workspace unmounts. Added a synthetic Moli scenario for active project close/reopen and terminal-state removal. Full desktop build, Rust tests, Moli and native Windows acceptance are unexecuted in this environment. Still single active turn; the panel does not measure CPU/RAM or imply parallel execution.

## V2 course correction — protected run admission (2026-12-13)

The bounded 16-scope snapshot registry now admits new runs only when it can retain all protected entries. Replacement of the same active scope is refused; a full cache can evict only an explicitly eligible terminal entry. A failed admission/predicate check leaves the existing cache unchanged, and an undispatched intent is closed before returning an error. The global dispatch and profile renewal gates also protect a terminal snapshot whose steering acknowledgement is still being journaled. No waiting on a steering mutex while holding the registry. This remains a single-active-turn product; no quota-driven reassignment or concurrency activation. The cache cap controls retained snapshots, not measured CPU/RAM usage.

Added two pure Rust registry tests for protected replacement, eviction selection, full capacity and predicate failure; adapted existing tests to the admission API. The Rust compiler and native Windows environment are unavailable, so these tests and integrated builds are not executed. No release readiness claimed.

## V2 course correction — terminal and steering acknowledgement ordering (2026-12-13)

When the acknowledged native turn reaches a terminal state while a steering request is still on the wire, preserve the terminal outcome and wait only within the existing steering acknowledgement deadline. No further steering, interrupt or approval request is dispatched after terminal status. A matching late acceptance or rejection is recorded separately; a disconnect after an authoritative terminal result leaves the steering result unknown without inventing a failed turn or retrying the message. A foreign/malformed response is still a protocol error. This reduces an avoidable ambiguity before future persistent connection reuse; it does not make the transport automatically reusable.

Added two synthetic protocol tests for terminal-before-ack acceptance/rejection and mismatched native turn after terminal; the earlier unknown-on-disconnect fixture remains relevant. Tests are unexecuted because no Rust toolchain is available in the editing environment. Native Windows and real Codex validation remain required.

## V2 course correction — runtime connection ownership (2026-12-13)

Separated ownership of the native child process, single transport and bounded output reader into a private ServerConnection. Explicit finish and Drop share an idempotent shutdown path, including early-return/unwind cleanup. Existing one-shot callers retain their spawn/initialize/operate/close behavior and existing bounded graceful-exit window. Extracted the already-initialized turn operation from the public one-shot entry point; no new account, sandbox, retry, or dispatch behavior. Added a synthetic protocol test for two operations sharing a monotonically increasing request sequence without reinitializing.

This is a prerequisite for a persistent runtime, not an enabled persistent pool. Late notifications, pending response IDs, credential/configuration invalidation, idle resource limits, same-scope resume and Windows process cleanup must be proven before reuse is enabled. Rust and native tests have not been executed: the editor has no Rust toolchain or reachable GitHub clone via local shell. Do not mark runtime acceptance complete.

## V2 course correction — interactive composer and steering recovery (2026-12-13)

The active acknowledged non-review turn now exposes a contextual text-only follow-up send action. The existing native turn policy and budget are unchanged; attachments and selected skills prevent live send and stay in the draft. The composer reloads the encrypted authoritative revision after steering, including rejected or uncertain delivery, rather than clearing local state speculatively. Native-acknowledged follow-ups appear in the live transcript. A thread-specific recovery query blocks new sends while unresolved; explicit review becomes available only after the parent run ends and saved history is loaded. It dismisses the journal warning without retrying or clearing the draft. Stop remains separately accessible. The current native process still runs per turn; automatic queueing, persistent multi-turn processes and parallel execution remain open.

Updated the synthetic Moli fixture with accepted/unknown steering and explicit reconciliation assertions; fixtures are not real inference. Full Rust/TypeScript builds and native Windows tests have not been executed in this editing environment. No claim of release readiness.

## V2 course correction — desktop steering IPC and recovery guard (2026-12-13)

Added desktop IPC for a persisted text-only draft revision, using the active project/profile/run/thread/turn and existing identity verification. One bounded request channel and one in-flight caller per run; native acknowledgement is awaited without holding the registry or snapshot lock. Unsent requests expire before dispatch, and an uncertain result is journaled without retry. Only accepted native replies clear the matching original draft and appear in the run's bounded live message list (16). New normal submissions in the affected thread are blocked while an unresolved steering record exists. Scoped list/review commands allow explicit recovery after the run is closed. Review-mode turns, attachments, unsupported and stopped states are not silently converted to another submission. No changes to quota or account ownership.

Extended core tests for exact thread recovery isolation. Desktop IPC, Rust tests, native Codex compatibility and UI are not yet verified by a build in this environment. UI connection is a separate increment. Review metadata contains no prompt plaintext; the existing encrypted draft store is authoritative.

## V2 course correction — durable steering intent journal (2026-12-13)

Workspace schema v8 adds a metadata-only steering journal. An intent is bound to an exact authorized active parent turn, native thread, native turn and persisted text-only draft revision. Unknown/pending outcomes block another steering intent in that thread until explicit reconciliation after the parent run closes. Only matching native acceptance can atomically mark the intent accepted and clear the original draft revision; a newer draft, rejection or uncertain outcome is preserved. No prompt plaintext, credentials, or auto-replay. Also close steering for the remainder of a turn after an acknowledgement timeout; discard unsent requests when stopping or unsupported. This is core infrastructure, not wired to desktop IPC yet.

Added three catalog tests for scope isolation, durable unknown-state recovery, stale revisions and duplicate acknowledgement. Rust tests and full application integration remain unexecuted in this environment. No claim of live acceptance. Old-version migration fixtures now drop the v8 journal before simulating earlier versions.

## V2 course correction — native steering transport increment (2026-12-13)

Added optional text-only steering to the active App Server turn loop using the documented turn/steer method, threadId and expectedTurnId, with one outstanding wire request. It is not connected to desktop IPC or UI yet. Steering is disabled in individual review mode in this increment, never overrides account/model/sandbox and is not dispatched before acknowledgement, during stopping or after terminal status. Matching turnId is required before reporting accepted; unsupported, explicit rejection, not-sent and ambiguous outcomes are distinct. Timeout and lost/late acknowledgement never trigger automatic resend. A caller must retain its draft and reconcile history before replaying an uncertain submission.

Four Rust protocol tests cover matching acknowledgement, stale turn, unsupported method, terminal-before-acknowledgement and mismatched reply. Tests were added but not executed: this environment has no Rust compiler or native Codex. Persistent process lifetime, durable steering intent, desktop integration and Windows acceptance remain open. Protocol reference: https://developers.openai.com/codex/app-server (turn/steer).

## V2 course correction — access acknowledgement and live activity (2026-12-13)

Full Access is shown as requested until a native turn is acknowledged. Added a negative Rust protocol fixture that injects an unexpected command approval request in Full Access and asserts that the runtime returns ServerRequest without accepting or replying to it. Added compact counts and state labels for the bounded set of reported command activities, preserving detailed output, test results and warnings. Counts are not an overall progress percentage. Synthetic Moli assertions were updated to verify running-to-failed transitions and requested-to-acknowledged Full Access. Neither the Rust nor Moli tests have been executed in this editing environment; native Windows and scratch-project Full Access validation remain open.

## V2 course correction — explicit native Full Access (2026-12-13)

Added a non-persistent, explicit conversation-view opt-in for the official Codex danger-full-access sandbox and never approval policy. Default remains read-only. The native thread response must match the requested sandbox and approval policy before turn dispatch; policy mismatch does not trigger a permissive fallback. Full Access and file-review mode are mutually exclusive. Unexpected server requests are not auto-approved. Existing thread ownership, provider/account restrictions, external attachment and skill consent, stop and usage handling remain intact. Full Access is not an OS elevation and does not provide filesystem isolation from other user-accessible data; use only for trusted work, preferably in a separate OS user or VM.

Added synthetic Rust protocol tests and Moli opt-in assertions. No Rust compiler, native Codex process or Windows desktop integration is available in this editing environment; tests and full build remain unexecuted. Do not mark coding or security acceptance complete. No credentials or real commands were sent.

## V2 course correction — conversation navigation and draft identity (2026-12-13)

Open conversation tabs now appear before saved conversations; the saved catalog hides Studio threads already represented by open tabs. Closing a tab returns its entry to the catalog when present. Titles fall back to the loaded authorized catalog. New Conversation reuses the existing unsent draft view for that project/profile because the persisted draft target does not distinguish multiple unsent tabs. Starting-run reattachment reuses the initial draft view when no native thread exists. Native Codex history remains read-only and separate; its pagination uses the last submitted search term, rejects duplicate requests and respects history-loading guards. No account, thread ownership or dispatch policy changed.

Added synthetic UI assertions for a single unsent draft view and avoiding duplicate saved/open entries. Moli and native Windows acceptance remain unexecuted; native-history pagination and fast navigation need real integration checks. This is partial navigation consolidation, not a fully unified cross-source history.

## V2 course correction — shared diff review (2026-12-13)

Git review and file-approval previews now share a read-only diff component with displayed addition/removal counts, old/new hunk line numbers where available, safe literal rendering, horizontal scrolling, and explicit source-text clipboard copying. Counts describe only the supplied preview; incomplete fragments are not assigned invented line numbers. No patch application, command execution or approval policy changed.

Five standalone Node tests passed and the parser passed strict TypeScript checking. Exact tested parser/test Git blobs: 67dfa09bd74105f98eb20ba8d78f5884ee90f993 and caecacd6bb9f2016c9b2cbb1ab89503b855c0886. Added Moli assertions for shared review rendering and unnumbered approval fragments. The full desktop build, native clipboard, Moli fixture and actual screenshots remain unexecuted.

## V2 course correction — submission feedback and locale-neutral message roles (2026-12-13)

The composer now distinguishes an accepted start request from a rejected one; the chat returns a boolean after the native invocation, and a rejected dispatch preserves message options rather than clearing the command-log preference. A synchronous in-flight guard prevents duplicate submit events while the encrypted draft is being saved and dispatched. This is not a guarantee of remote completion or permission to replay ambiguous requests. Existing runtime recovery behavior remains authoritative. Message styling now uses semantic role data rather than translated accessible names, including read-only history.

Added a synthetic rejected-dispatch scenario verifying that a draft and explicit log preference remain available and no response is fabricated. This fixture and the full desktop build have not been executed in the editing environment. No claim of Windows acceptance or live runtime verification.

## V2 course correction — workspace visual system and compact composer (2026-12-13)

Added a scoped dark workspace design layer, shared inline decorative SVG icons, a collapsible conversation sidebar with explicit accessible control and new-chat action when collapsed, compact attachment/submit/stop toolbar, bounded attachment previews, an empty-chat introduction, keyboard hints, and reduced-motion handling. The controls retain the existing invocation, consent, budget, identity and approval behavior. No dependencies or network calls were introduced.

Moli fixture assertions cover sidebar collapse/expand, composer availability and accessible descriptions. The editing environment cannot clone the repository or install desktop dependencies; the native application, UI fixture, TypeScript project build, responsive screenshots, clipboard and DPI acceptance have **not** been run. No claim of visual approval is made. Preserve the existing account manager and provider policies.

## V2 course correction — conversation layout and scroll policy (2026-12-13)

Desktop chat uses a flexible available-height layout with one primary transcript viewport, a separate composer and visible approval controls. Technical conversation reports and retained command logs are grouped under a collapsed diagnostics disclosure; live budget/command information remains available. Short windows and expanded secondary panels retain outer scrolling rather than clipping controls. The scroll policy follows growing content only while the reader is near the bottom, and offers a jump-to-latest action; older history pages remain explicit.

Four standalone Node tests for the scroll threshold passed, and strict TypeScript checking of the helper passed. Exact tested Git blobs: ea82dbcf5d353a05ed5e551c41819cdb8ff00a04 and 04f468b2f0e8799925fc320390c614111381c1a6. Added Moli fixture assertions for streamed long content, preserving a reader's position and jump-to-latest. The full desktop build, Moli fixture, Windows resizing, DPI and approval visibility have not been executed in this environment. No backend dispatch or account policy changed.

## V2 course correction — structured chat message rendering (2026-12-13)

Assistant messages (live and saved) now render heading lines and fenced code blocks as React text nodes, with direction-isolated monospaced code and explicit clipboard controls for complete code blocks. Raw HTML, images and links remain literal text and cannot load resources. User prompts remain literal. This is intentionally a small Markdown subset, not full CommonMark compliance; full formatting is still open. No dependency added: registry access was unavailable.

Five standalone Node tests passed with Node 22.16.0 and strict TypeScript checking of the parser passed. Tested exact parser/test blobs: e5c528a0e1fcb39629f28ee0b456b45b0188c473 and 2ba01d67930d27144ac02af281f02154e1b083b9. Added a synthetic Moli scenario for code, headings and hostile image markup; it and the full desktop build remain unexecuted. Windows clipboard and rendering acceptance remain open.

## V2 course correction — active run reattachment (2026-12-13)

When opening a ready project, inspect its own scoped in-memory run before mounting a new composer. Restore active starting/running/stopping runs and correlate the first chat poll by run ID; never restore a terminal run as an active one or issue a new turn. Catalog hydration is deferred until the restored run is no longer active, so it does not compete with the provider's existing writer. Failed lookup is shown with explicit retry. Existing recovery records still handle process restart and ambiguous outcomes.

Updated the synthetic Moli scenario to close/reopen a project with an acknowledged running turn, assert preserved draft and no additional dispatch, and verify run-ID correlation. Tests have not been executed in this editing environment. This is in-process reattachment, not process restart recovery or parallel dispatch. The existing global dispatch guard remains intact.

## V2 course correction — scoped latest-run cache (2026-12-13)

Replaced the global latest-snapshot slot with a bounded in-memory cache of the latest run per project and authorized profile (16 scopes). A later run in a different project no longer replaces the previous project's snapshot immediately. Existing thread ownership remains unchanged, reads validate the stored identity fingerprint and scope, and polling with a known run ID rejects different runs. Stop and approval address the corresponding project/profile and existing run ID. Disabling a profile requests stop for its cached active jobs.

The global single-active-turn dispatch guard remains deliberately enabled. This change does not enable parallel dispatch, auto-retry, native thread migration or quota-based identity substitution. Durable history still uses the existing catalog/native sessions; evicted terminal snapshots are not a persistent store. Added three dependency-free Rust registry tests for isolation, bounded retention and request correlation. They have not been run in the remote editor (no Rust compiler); native Tauri and Windows integration remain unverified. Future concurrency must replace the terminal-cache eviction assumption before relaxing the dispatch gate.

## V2 course correction — automatic conversation catalog (2026-12-13)

When an existing project scope reports ready, Studio requests its first conversation page automatically, without inference or a start-turn request. The authorized account selector collapses into a settings disclosure once ready; account changes remain explicit. Catalog loading/errors are distinct from sign-in state. Requests have a generation guard; pagination uses the last successful query rather than edited but unsubmitted search input. Opening a listed conversation keeps its name.

The synthetic Moli scenario now expects automatic catalog hydration and no dispatch before user input. Tests have been edited but not executed by the remote editor. This increment does not implement native-history migration, quota-based identity reassignment, parallel dispatch, or full chat acceptance. Native Windows verification remains open.

## V2 course correction — composer continuity increment (2026-12-13)

Keep the composer visible during a running turn. Once the native turn is acknowledged and the submitted draft is consumed, reload the correct thread's draft; text and supported attachments can be prepared while sending stays explicitly disabled. Stop remains beside Send. Enter submits only when safe; Shift+Enter and IME composition retain normal input behavior. No queue or steering request is dispatched yet. Do not mark U02 complete.

Added a synthetic UI assertion for drafting while running, blocked duplicate dispatch, and draft restoration on switching away/back. Corrected the project-reopen fixture to locate the project by name rather than stale list order. Native application and Moli tests remain unexecuted in the remote editing environment. A separate in-memory SQLite smoke test of the v7 migration and consent-gated upsert passed with synthetic project/profile rows; it does not establish Rust/Tauri integration or Windows acceptance.

## V2 course correction — project binding increment (2026-12-13)

Implementation: schema v7 introduces a non-secret per-project default linked to an authorized runtime scope. Migration restores only a single previously authorized scope; ambiguous projects still need a one-time choice. Explicit account selection/authorization records the default; reopening reads it without a quota check or identity substitution. Existing thread ownership and official login checks are unchanged.

Added core persistence, migration, consent and thread-isolation tests and a synthetic UI reopen scenario. These tests are **not executed in the remote editing environment**; native Windows build and user acceptance remain open. No live credentials or provider requests were used. The existing account selector remains available for explicit choices; removal from the primary ready-state layout and automatic history hydration are subsequent UX increments.

## V2 Windows GNU Tauri type check — 2026-12-12

On `feat/v2-codex-runtime`, `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --features studio-v2 --target x86_64-pc-windows-gnu --locked` completed successfully in 24m40s. This type-checks the Tauri desktop crate and its Rust dependencies for Windows GNU using the portable toolchain under ignored `target/`.

- No production executable, installer, or VSIX was generated by this check. It does not replace an MSVC build or Windows 10/11 install, upgrade, migration, and uninstall acceptance.
- The portable Rust/MinGW toolchain was kept local to the ignored build area; no system PATH or account data changed.
- Windows installer, standalone executable, VSIX, signatures, checksums, and real-account acceptance remain open release gates.

## V2 Windows GNU core tests — 2026-12-12

Recorded on `feat/v2-codex-runtime`, code commit `8ac9240` (`test(runtime): fix scoped history reply id`). To get executable Windows coverage without Visual Studio C++ Build Tools, Rust 1.100.1 GNU and a portable GCC/MinGW x64 SEH/MSVCRT toolchain were placed under ignored `target/`; no system PATH or account data changed.

- `cargo test -p account-core -p codex-auth -p codex-runtime -p profile-vault -p vscode-ipc -p workspace-core --target x86_64-pc-windows-gnu --locked --offline` passed: 132 tests passed, 9 ignored because they require an installed Codex executable or a specific sandbox. This ran on Windows and included the Windows DPAPI vault tests. Test temp files were placed outside the repository so Git discovery did not contaminate the synthetic project tests.
- The run exposed a stale fake response ID in the direct `verify_current_account_thread` test. The helper sends request ID 1; the fixture now replies to ID 1 and asserts the correlation. No production behavior changed.
- `cargo fmt --all -- --check` and `git diff --check` passed.
- This uses the GNU target only. The MSVC linker/Windows SDK are still absent and C: has no free space. It does not validate Tauri desktop compilation, Windows 10/11 install/upgrade/uninstall, NSIS/standalone/VSIX packaging, real Codex account acceptance, signing, or performance. Those release gates remain open.

## V2 conversation keyboard switching — 2026-12-12

Recorded on `feat/v2-codex-runtime`, code commit `f787b64` (`feat(studio): add conversation keyboard switching`). Conversation tabs now support `Ctrl+PageUp` and `Ctrl+PageDown`, with a visible hint and tab focus movement. The shortcuts do not fire while typing in form fields or during configuration/account work, and they skip native Codex tabs while a Studio turn is active.

- The Moli 1.1.30 `--lazy` UI suite passed all 24 functional scenarios. It verifies normal tab switching, no switching from the composer, and—during an active Studio turn—navigation from a Studio tab adjacent to a native Codex tab directly to the next Studio tab. Native Codex tabs are disabled during that turn. Synthetic fixtures only.
- Desktop, VS Code extension, and shared-types TypeScript checks passed. The desktop JavaScript suite passed all 4 tests. The Vite 6.4.5 production build and `git diff --check` passed.
- The rendered conversation tabs and shortcut hint were visually reviewed in the Moli layout screenshot.
- This UI increment did not run Rust tests, native Tauri compilation, Windows 10/11 installation or upgrade, real-account acceptance, VSIX/standalone packaging, signing, or performance benchmarks. Those release gates remain open.

## V2 interrupted-turn recovery — 2026-12-12

Recorded on `feat/v2-codex-runtime`, code commit `cc43417` (`feat(studio): add scoped interrupted-turn recovery`). This development increment adds a scope-bound review path; it does not complete release acceptance.

- The new Workspace test covers unfinished, active, and completed intents, another profile, another project, and the reviewed marker. The Rust test could not reach compilation: `link.exe` is missing for the installed MSVC target, and the C: drive had no free space. Rust formatting passed, but the new Rust code is not type-checked on this machine yet.
- Desktop, VS Code extension, and shared-types TypeScript checks passed. The desktop JavaScript suite passed all 4 tests. Vite 6.4.5 production build passed.
- Moli 1.1.30 `--lazy` UI verification passed all 23 scenarios, including scoped recovery listing, opening the recorded Studio thread for inspection, explicitly dismissing both notices, and confirming no turn was automatically resent. The recovery scenario used synthetic fixtures.
- `git diff --check` and `cargo fmt --all -- --check` passed. Bilingual recovery guidance was added in `STUDIO_RECOVERY.md` and `STUDIO_RECOVERY.fa.md`.
- Not run: Rust unit tests, Tauri native compilation, real-account or power-loss recovery, migration/uninstall, Windows 10/11 installer acceptance, VSIX/standalone packaging, signing, or performance benchmarks. These release gates remain open.

## V2 development verification — local synthetic checks — 2026-12-12

Recorded on `feat/v2-codex-runtime`, commit `048f9ca` (`feat(studio): browse local Codex conversation history`). This is a development check, not a release or completion of Windows 10/11 acceptance.

- `cargo test -p codex-runtime -p workspace-core --quiet -- --test-threads=1` passed: 37 `codex-runtime` tests and 23 `workspace-core` tests; 9 runtime tests are ignored.
- `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --features studio-v2` and `cargo clippy --manifest-path apps/desktop/src-tauri/Cargo.toml --features studio-v2 -- -D warnings` passed.
- `npm run typecheck`, `npm run test` (4 desktop and 4 companion tests), and `npm run build` passed.
- The Moli `--layout` suite passed all 23 scenarios. It verified same-project Codex history listing and reading, paging, switching between saved Studio conversations, and returning to a conversation while its response remained active. Tests used synthetic fixtures and a local preview.
- Native Codex history is displayed read-only. App Server history does not identify which account originally created each saved conversation, so Studio cannot safely resume an archived native thread under an asserted account. The list is limited to the selected project and is available only when the current Codex home matches the selected profile; no history or credentials are copied.
- Not run in this check: a live authorized Codex or VS Code session, real-account migration, crash/power-loss recovery acceptance, Windows 10/11 installation/upgrade/uninstall, final NSIS/standalone/VSIX packaging, signing, or performance benchmark. These remain release gates.

## V2 account-scoped Codex history follow-up — 2026-12-12

- Rechecked the [Codex 0.177.0 release](https://github.com/openai/codex/releases/tag/rust-v0.177.0) and its conversation-switching changes. The locally installed CLI reports `codex-cli 0.174.0`. Both the [0.174.0](https://github.com/openai/codex/blob/rust-v0.174.0/codex-rs/app-server-protocol/schema/json/v2/ThreadListParams.json) and [0.177.0](https://github.com/openai/codex/blob/rust-v0.177.0/codex-rs/app-server-protocol/schema/json/v2/ThreadListParams.json) schemas define `currentAccountOnly` and `includedThreadIds` for `thread/list`.
- Native-history listing now requests `currentAccountOnly: true`; reading a selected ID checks that it is visible under the same account filter and exact project. The code refuses this feature on App Server versions older than 0.174.0 or with an unrecognized version. Native history remains read-only because there is no writer handoff with an already open Codex or VS Code process.
- `npm run typecheck`, `npm run test`, `npm run build`, and all 23 Moli scenarios passed after the UI update. `cargo fmt --all` passed.
- The updated Rust tests could not run, and `cargo check` could not type-check the crates: MSVC compilation stopped while building dependency build scripts because `link.exe` is missing. Rust 1.100.1 was installed from the official installer after verifying its published SHA-256, but this Windows user session is not an administrator and Visual Studio C++ Build Tools are not installed. No native account history was queried. Rust unit tests and the Windows package build remain unverified for this follow-up.

## V2 conversation tabs — 2026-12-12

- Studio conversation views and read-only Codex app history now have visible in-window tabs. Selecting a Codex entry displays its native transcript without sending a resume or write request. Switching back to a Studio tab reloads its scope-bound thread/draft. Native Codex tabs are disabled while a Studio turn is active.
- The Moli `--layout` suite passed all 23 scenarios, including two synthetic Codex history entries, switching between both native history tabs and a Studio tab, and checking Persian RTL and English LTR tab labels. The rendered tab layout was also visually reviewed for title overflow and selected-state visibility.
- `npm run typecheck`, `npm run test` (4 desktop + 4 companion tests), and `npm run build` passed using the actual Node.js `npm.cmd` executable. An earlier bare `npm` invocation resolved to an empty `System32` command and was discarded as invalid evidence.
- Rust and Windows packaging remain blocked by missing MSVC `link.exe`; `cargo check` and `cargo test -p codex-runtime --lib` stop while compiling dependencies. No real account history was queried, and no EXE, installer, VSIX, or checksum manifest was produced.

## V2 Codex history ownership notice — 2026-12-12

- The global npm CLI reports `codex-cli 0.174.0`; the CLI bundled with the installed VS Code extension reports `codex-cli 0.176.0-alpha.10`. `codex app-server generate-json-schema` from both binaries produced `ThreadListParams` schemas containing `currentAccountOnly` and `includedThreadIds`.
- The latest stable upstream release checked was Codex 0.177.3; its App Server README states that `currentAccountOnly` filters using recorded creator IDs, while threads created before that metadata existed or without creator IDs remain visible across account switches. API-key sessions can see all local history. Thus, list visibility plus `includedThreadIds` verifies that the App Server can find a thread, not which account created it. [Codex 0.177.3 App Server guide](https://github.com/openai/codex/blob/rust-v0.177.3/codex-rs/app-server/README.md#local-history-by-account)
- Updated the Workspace warning and Persian/English history guides to explain this legacy-ownership limitation. Native Codex history remains read-only and Studio does not treat the filter as proof of account ownership.
- `npm run typecheck`, `npm test` (4 tests), `npm run build`, and the Moli 1.1.30 `--lazy` UI suite (23 scenarios) passed. The UI checks assert the account-ownership warning in both Persian and English and switch between two native history tabs and a Studio conversation.
- This change did not exercise a live account, resume native threads, run Rust tests, or package Windows artifacts. Those gates remain open.

## Local Windows update 0.1.8

- The official Codex 0.174.0 CLI renewed a synthetic file-backed session and saved the replacement credentials against a loopback test service. Separate quota checks for two synthetic accounts used only access tokens and made no refresh requests. The same quota checks handled expired access without a network request and classified an explicit unsupported-region response. [Codex 0.174.0](https://github.com/openai/codex/releases/tag/rust-v0.174.0)
- The Windows suite passed 69 Rust tests, including preservation of a refreshed account changed outside the app and recovery of a stale main copy from the isolated home. All 8 JavaScript unit tests passed.
- Moli verified the Persian and English dashboard, day-log access, the regional pause, and the session action opening VS Code for the intended profile. A quota timeout offered no sign-in action.

## Local Windows update 0.1.7

- Compared the published Codex 0.172.0 App Server quota schema with the 0.171.0 schema. Quota reads still use `account/rateLimits/read`. Individual spend-limit details are optional, and their reset time invalidates the cached reading. [Codex 0.172.0 quota schema](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/app-server-protocol/schema/json/v2/GetAccountRateLimitsResponse.json)
- Windows tests verified that a disabled profile retains its position, cannot be selected or polled, and can be enabled again. Disabling the current profile preserves the current Codex login.
- All 65 Rust and 8 JavaScript tests passed. Moli verified the Persian and English dashboard, account controls, and individual spend-limit display.

## Local Windows update 0.1.6

Validated on Windows x64 on 2026-11-20.

- Account usage, workspace matching, and earned-reset details passed through the official Codex App Server with two synthetic accounts and a local test service. Tested with the 0.171.0 stable CLI and the 0.171.0-alpha.13 CLI bundled with the installed VS Code extension. [Codex 0.171.0](https://github.com/openai/codex/releases/tag/rust-v0.171.0)
- The installed desktop app opened and automatically switched to the eligible test account in priority order. The background read fetched the reset-credit count. The detailed read fetched the credit list.
- An isolated VS Code window opened through the launcher. VS Code reported the installed companion at 0.1.6.
- All 63 Rust and 8 JavaScript tests passed. Formatting, Clippy, TypeScript, the source credential scan, and the Persian and English Moli checks passed.
- The NSIS update preserved eight encrypted profiles and the saved settings and SMS key. The installed executable matched the release build after accounting for Tauri's NSIS marker. Checksums were verified for the installer, standalone executable, and VSIX.
- Account switching and SMS were tested with synthetic data and local test services.

## Release acceptance - 0.1.3

The maintainer confirms that the application acceptance tests, including the real account-switch and VS Code launch scenarios, are complete. This statement records the maintainer report; this document does not include per-machine logs or account data. The 0.1.3 source and Windows artifacts are rebuilt and checked for this release.

## Local Windows update — 0.1.2

Updated on Windows x64, 2026-10-27, to upstream commit `61f5ee7420ff67178f8b35e8cc8883319525a8ec`, preserving the local 0.1.1 fixes. The build includes local changes; the upstream SHA alone does not identify its complete source.

- Rust core suite: 47 tests passed, including the three upstream isolated-extension setup tests and the existing launch-environment regressions.
- TypeScript type checking and all 7 desktop/companion tests passed.
- Rust formatting, core Clippy with warnings denied, and the source credential-pattern scan passed.
- Optimized native x64 desktop compilation and NSIS installer generation passed for version 0.1.2.
- Existing account-switch and quota UI behavior was preserved during conflict resolution. No real-account switch or installation of 0.1.2 was performed during this build update.


## Local Windows update — 0.1.1

Validated on Windows x64, 2026-10-26, with Rust 1.99.1, Node 22.20.0, and native Codex CLI 0.162.0-alpha.17.2:

- Reproduced the inherited `ELECTRON_RUN_AS_NODE` / `NODE_OPTIONS` launch failures with Windows child-process tests; both failed before the fix and passed afterward.
- Rust core suite: 44 tests passed, including actual Windows DPAPI, guarded replacement, quota parsing/framing, account association, and named-pipe tests.
- Desktop formatting helpers and companion protocol: 7 tests passed.
- Moli with `--layout`: quota rendering, setup confirmation/cancel, switching, VS Code action, unavailable quota, wrong-account quota, and late-response protection passed using synthetic metadata only.
- Moli did not apply the CDP viewport override to its real layout viewport. Edge was used only for 760px/1120px viewport and visual parity checks; both passed without horizontal overflow or JavaScript errors.
- Real `Code.exe` GUI launch passed using the core launcher, a dedicated user-data directory, and an empty test Codex home. No saved account was selected for that GUI probe.
- The optional official app-server quota read succeeded for the currently registered login. Identity and `config.toml` remained unchanged; no AI turn, login/logout, or quota-reset action was requested. No account identifiers or authentication data are recorded here.
- The locally built NSIS installer upgraded the per-user installation from 0.1.0 to 0.1.1. Both saved profiles and encrypted vault files were preserved; an encrypted-profile/settings backup was taken before replacement. The installed executable matches the source build after normalizing Tauri's three-byte NSIS bundle marker.
- The installed 0.1.1 window was inspected through accessibility: the version, active-account usage panel, weekly limit, reset countdown, and provider-omitted hourly-limit notice were present, with no quota-read error.

This does not establish completed real-account A → B acceptance, concurrent token-rotation behavior, cross-user ACL testing, code signing, or general availability. The companion remains protocol-compatible at 0.1.0.

## Development environment

- Source development: Linux container, 2026-10-26.
- Inspected installed Codex CLI: `0.159.2`; inspected login help and auth/config shape only. No host credentials were printed, copied into this repository, or modified.
- Rust toolchain: stable `1.99.1`; Node/npm managed runtime.
- No interactive Windows desktop, real-account switching, or signed installer testing was performed in this development environment.

## Automated checks

| Check | Result |
| --- | --- |
| Rust core tests on Linux | Passed; 32 tests after atomic-write, auth-mode, and active-profile regression coverage |
| Rust core Clippy with warnings denied | Passed |
| Rust formatting | Passed |
| Windows-target core and complete Tauri desktop compile checks | Passed for `x86_64-pc-windows-gnu`; compile checks only, no desktop launched |
| TypeScript strict type checking | Passed across all workspaces |
| VS Code protocol tests | Passed; 4 tests |
| Vite production frontend build | Passed |
| Companion TypeScript build and VSIX packaging | Passed locally |
| Source credential-pattern scan | Passed; heuristic scan, not a complete security audit |
| Windows core suite | Passed in [Actions run 40307226917](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/40307226917) on commit `12bcc73`: 34 tests, including real DPAPI/tamper checks, guarded replacement, and duplex named-pipe reconnect |
| Cross-user DACL / remote pipe rejection | Requires manual Windows evidence |
| Tauri Windows installer build and VSIX packaging | Passed on commit `12bcc73` in [Actions run 40307226917](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/40307226917); unsigned preview artifacts uploaded |
| Real Codex/VS Code account adoption (0.1.2 record) | Not run in that build; maintainer confirms complete for 0.1.3 (see above) |
| Windows 10/11 installation, upgrade, uninstall (0.1.2 record) | Not run in that build; acceptance tests are complete for 0.1.3 per maintainer |
| Code signing / Marketplace publication | Not configured / not published |

The Linux transaction suite uses an injected test-only protector; Windows uses actual DPAPI for the same scenarios. A successful Windows-target compile does not validate DPAPI runtime semantics or filesystem permissions. Injected interruption tests exercise transaction boundaries and flushed temporary writes; they do not establish physical power-loss durability.

For v0.1.3, the maintainer reports that manual acceptance is complete. This record does not claim an independent security audit, code signing, or Marketplace publication.

The Windows CI run above caught and verified a fix for guarded file replacement: an existing Windows auth destination now uses `ReplaceFileW` rather than a generic move. It also verifies read/write pipe clients can connect to the broadcast-only application protocol. The subsequent auth-mode rejection test increases the expected totals to 32 on Linux and 35 on Windows; its latest CI result must be checked separately.

## Codex Studio workspace refresh — 2026-12-12

- TypeScript type checking passed; desktop test suite passed (4 tests); Vite production build passed.
- Moli `--layout` UI suite passed all 24 scenarios using isolated synthetic fixtures. Account records and credentials were not used.
- Reviewed Persian account and English Codex workspace screenshots at the 1120 px test viewport.
- These checks validate the frontend and fixture flows only. Windows installer, standalone EXE, VSIX, and Windows 10/11 installation acceptance remain separate gates.

## Codex Studio scroll-follow regression — 2026-12-18

- Moli `1.1.30`, served with `--realtime --scrollbars` and the isolated `test/moli-fixture.js`, reproduced a race where layout-generated scroll events disabled follow-latest as a transcript grew. The chat now changes follow mode only after wheel, touch, scroll-key, or scrollbar-pointer input; layout changes keep the latest response in view. The fixture also verifies scrolling away and returning with Jump to latest.
- The complete Moli UI fixture suite passed all 39 reported checkpoints. It uses synthetic project/account data only and does not establish real-account, screenshot, coordinate-input, accessibility, or native-window acceptance.
- `npm.cmd run test`: desktop 76/76 and VS Code extension 4/4 passed. `npm.cmd run typecheck`: all workspaces passed.
- The first complete run exposed an assertion expecting Western digits in the Persian interface; the UI test now expects the rendered Persian digit. No application behavior changed for that correction.

## Windows package status — `af17140`, 2026-12-18

- `npm.cmd run desktop:build` completed the TypeScript/Vite production frontend, with a 504.32 kB JavaScript chunk warning, then stopped because Rust could not find the MSVC linker `link.exe`. No EXE or NSIS installer was produced from `af17140`; the existing Windows artifacts remain from `0af038e` and were not installed.
- The existing EXE is 21,863,936 bytes, SHA-256 `BDD15B03A875D1D584372A0406ABE94ADA19A9E11FD1015FC725746B71CF17DB`. The existing NSIS installer is 5,623,362 bytes, SHA-256 `01CCEB9E11A297056D5C5A50D987422AF786D28C81425E61508AD56BEFADB990`.
- `npm.cmd run extension:package` succeeded from `af17140`; VSIX: `apps/vscode-extension/codex-account-manager-0.1.8.vsix`, 10,854 bytes, SHA-256 `46EDAFD310A5F2E822141BC82A9180CA57AE29EAF41937798F77F3BA91CF8D1B`.
- GitHub Actions [run #26](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50316830196): frontend passed, full-workspace Clippy failed on Ubuntu, Windows core was cancelled, and the Windows preview build was skipped. The public run summary does not contain the Clippy diagnostic; no preview artifact was produced.
- The build tools available in this session lack `link.exe`; no compiler installation or system PATH change was made. A fresh desktop installer build remains blocked until an MSVC linker is available and the CI Clippy failure is resolved.

## Windows V2 preview artifact verification — 2026-12-19

- Source commit: `7d82348607334c7dfd7a522af29d07601a11a248`. GitHub Actions [run #36](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50492514769) passed Ubuntu core, Windows core, frontend, and Windows preview. The Windows `codex-runtime` test binary reported 69 passed and 10 ignored; the complete Windows core job passed.
- The run uploaded artifact `codex-account-manager-windows-preview` (13,645,125 bytes). Its archive SHA-256 is `c40839c18415a735414840edaac851461e4a7104c3a59650f5e824eb4bab5523`. The downloaded archive is retained in the ignored local directory `release-artifacts/run-36-v2-preview-2026-12-19/` with an extracted copy of each file.
- `target/release/codex-account-manager.exe` — 21,874,176 bytes; SHA-256 `dce24e46ca2446dc5ee1e0eb5eccad9aced520f19690d390189059c107a8acff`. The PE machine type is x64 (`0x8664`); file version is `0.1.8`.
- `target/release/bundle/nsis/Codex Account Manager_0.1.8_x64-setup.exe` — 5,625,300 bytes; SHA-256 `0ca6d828819ef7b16875aac21b5d65d60ea029f438b26dd0e95565ad1a20bb2c`. It is the x64 NSIS package; its setup bootstrapper is a 32-bit PE (`0x014C`).
- `apps/vscode-extension/codex-account-manager-0.1.8.vsix` — 10,854 bytes; SHA-256 `e4a668d8de35f994deaffb7044989156426b35a321d805f8eed30eb6c986d114`. The VSIX metadata reports version `0.1.8`, publisher `webtanan`.
- `SHA256SUMS.txt` has three entries. Each listed file was found once in the downloaded archive and its hash independently matched with `Get-FileHash -Algorithm SHA256`. The EXE and installer report `NotSigned` under Authenticode.
- The current machine is Windows 10 Enterprise x64, build 19045, and already has Codex Account Manager `0.1.8` installed. No in-place installation or migration was attempted against its active user profile. Windows 11 installer acceptance, live authorized-account acceptance, upgrade/uninstall data retention, signing, independent security review, and public release remain unverified.

## Scoped command approval and Windows preview artifact verification — 2026-12-20

- Source commit: `72b40169fbd670a4714184f1c25270c3b8b8066c`. GitHub Actions [run 50648266048](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50648266048) passed Linux and Windows core, Clippy, workspace tests, all nine official stable Codex CLI `0.179.0` App Server checks, frontend, Windows preview packaging, and the synthetic install/uninstall preservation smoke. Windows `codex-runtime` reported 73 passed and 10 ignored; Ubuntu reported 71 passed and 9 ignored. The new tests prove exact one-time command allow/deny, fail-closed rejection of sensitive or out-of-project commands, and working-directory revalidation immediately before approval.
- Moli `1.1.30` served with `--realtime --scrollbars`; the complete `node test/moli-ui.mjs` fixture suite passed with file and command allow/deny scenarios. `npm.cmd test` passed 81 desktop tests and 4 extension tests; `npm.cmd run typecheck`, `npm.cmd run build --workspace ./apps/desktop`, and `cargo fmt --all -- --check` passed. The local Rust test command was attempted but could not link because MSVC `link.exe` is unavailable; Windows CI ran the Rust tests successfully.
- Preview artifact `17375213243`: 13,919,656 bytes; archive digest `sha256:5ad17ee0e5fe05533254f2cfe528d847d4a627a91a28303bf030dda2b72298d7`. The extracted files independently match `SHA256SUMS.txt`:
  - `target/release/codex-account-manager.exe` — 22,249,984 bytes, SHA-256 `a7bb4f9660be71c3e39d01a3aaec381d7505c45e5111863218be1e053d842c83`.
  - `target/release/bundle/nsis/Codex Account Manager_0.1.8_x64-setup.exe` — 5,746,284 bytes, SHA-256 `1a2d6ae07921ca2722a548d7d0f109a7f8e5e8a3e2671c1cda70b28da8d6d690`.
  - `apps/vscode-extension/codex-account-manager-0.1.8.vsix` — 10,854 bytes, SHA-256 `b6c8e5f086b6521e5790309aa4d1578a3dfbdc582897661448fe3ce93260e259`; metadata reports version `0.1.8`, publisher `webtanan`.
- The EXE and installer report `NotSigned` under Authenticode. The preview artifact and synthetic preservation smoke do not prove an in-place migration of the installed user's profile. Windows 11 client acceptance, real authorized-account coding acceptance, signing, independent security review, and public release remain open. GitHub Pages deployment [run 50648264650](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50648264650) passed.

## بررسی خروجی preview نسخهٔ V2 — ۲۰۲۶-۱۲-۱۹

- commit منبع `7d82348607334c7dfd7a522af29d07601a11a248` است. اجرای [شمارهٔ ۳۶ Actions](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50492514769) در Ubuntu core، Windows core، فرانت‌اند و ساخت preview ویندوز موفق شد. آزمون‌های `codex-runtime` روی ویندوز ۶۹ موفق و ۱۰ مورد نادیده‌گرفته‌شده داشتند؛ کل job ویندوز نیز موفق بود.
- artifact با نام `codex-account-manager-windows-preview` و اندازهٔ ۱۳٬۶۴۵٬۱۲۵ بایت بارگذاری شد. SHA-256 آرشیو `c40839c18415a735414840edaac851461e4a7104c3a59650f5e824eb4bab5523` است. آرشیو و فایل‌های استخراج‌شده در مسیر محلیِ نادیده‌گرفته‌شدهٔ `release-artifacts/run-36-v2-preview-2026-12-19/` نگهداری می‌شوند.
- `target/release/codex-account-manager.exe` — اندازهٔ ۲۱٬۸۷۴٬۱۷۶ بایت؛ SHA-256 برابر `dce24e46ca2446dc5ee1e0eb5eccad9aced520f19690d390189059c107a8acff`؛ معماری x64 و نسخهٔ فایل `0.1.8`.
- `target/release/bundle/nsis/Codex Account Manager_0.1.8_x64-setup.exe` — اندازهٔ ۵٬۶۲۵٬۳۰۰ بایت؛ SHA-256 برابر `0ca6d828819ef7b16875aac21b5d65d60ea029f438b26dd0e95565ad1a20bb2c`؛ بستهٔ NSIS برای x64 است و bootstrapper آن PE سی‌ودوبیتی است.
- `apps/vscode-extension/codex-account-manager-0.1.8.vsix` — اندازهٔ ۱۰٬۸۵۴ بایت؛ SHA-256 برابر `e4a668d8de35f994deaffb7044989156426b35a321d805f8eed30eb6c986d114`؛ فرادادهٔ افزونه نسخهٔ `0.1.8` و ناشر `webtanan` را نشان می‌دهد.
- فایل `SHA256SUMS.txt` سه مدخل دارد و هش هر سه فایل پس از دانلود با `Get-FileHash -Algorithm SHA256` مستقل تطبیق داده شد. وضعیت Authenticode برای EXE و نصب‌کننده `NotSigned` است.
- این سیستم Windows 10 Enterprise x64 با build `19045` است و نسخهٔ `0.1.8` برنامه از قبل روی آن نصب است؛ نصب یا مهاجرت روی پروفایل فعال انجام نشد. پذیرش نصب Windows 11، حساب مجاز واقعی، نگهداری داده هنگام ارتقا/حذف، امضای فایل، بازبینی مستقل امنیت و انتشار عمومی هنوز تأیید نشده‌اند.

## Project account binding negative acceptance — 2026-12-20

- Added the synthetic `studio-disabled-default` Moli case: project A retains an authorized default binding to disabled account A while account B remains enabled.
- With Moli `1.1.30` (`moli serve --realtime --scrollbars`) and the local Vite preview, `node test/moli-ui.mjs` passed the full UI suite. The new assertion confirms the saved account is reported unavailable, the selector stays blank, and Studio sends no `studio_scope_status`, `authorize_studio_scope`, or `remember_studio_project_profile` command for another identity.
- `npm.cmd test` passed 81/81. No live Codex turn or account was used. This is negative fixture evidence for A02, not C01 native Windows acceptance.
- The run used `target/moli-v2-a02-profile` as its isolated Moli profile. Automatic approval review rejected its recursive removal and returned only “blocked by policy”; the profile directory remains. No alternate deletion method was attempted.
- GitHub Actions [run 50585492540](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50585492540) passed all jobs and uploaded artifact `17349842036` (13,919,980 bytes; archive SHA-256 `81d22c0f40bcac589822bb2a61cd6aa351a461b38057058a36ef00de8a79e5d6`). Downloaded files independently matched `SHA256SUMS.txt`: `target/release/codex-account-manager.exe` — 22,277,632 bytes, `718324364f4f92fbe3359217178d5073e3b2e8698ac0d2e199cdee03b8153979`; `target/release/bundle/nsis/Codex Account Manager_0.1.8_x64-setup.exe` — 5,742,407 bytes, `679a6aba397b420a1c55c060fbf8172adebc15af180a0d3d84bd6f3d4e471486`; `apps/vscode-extension/codex-account-manager-0.1.8.vsix` — 10,854 bytes, `6754e4e1684c508e265c0c1008a727c58654cd811bb8136f8e2cba63d2cc76f3`. The EXE and NSIS installer are `NotSigned`. This was an Actions preview artifact, not a public release.

## تأیید منفی اتصال حساب پروژه و خروجی preview — ۲۰۲۶-۱۲-۲۰

- سناریوی ساختگی `studio-disabled-default` در Moli اضافه شد: پروژهٔ A به حساب مجاز ولی غیرفعال A متصل است و حساب B فعال می‌ماند.
- با Moli `1.1.30` (`moli serve --realtime --scrollbars`) و Vite محلی، دستور `node test/moli-ui.mjs` کل مجموعه را گذراند. assertion تازه تأیید می‌کند حساب ذخیره‌شده در دسترس نیست، انتخابگر خالی می‌ماند و Studio برای هویت دیگر دستورهای `studio_scope_status`، `authorize_studio_scope` یا `remember_studio_project_profile` نمی‌فرستد.
- `npm.cmd test` با نتیجهٔ ۸۱ از ۸۱ موفق شد. هیچ turn یا حساب زندهٔ Codex استفاده نشد. این مدرک fixture منفی برای A02 است و پذیرش بومی ویندوز C01 نیست.
- اجرای GitHub Actions [شمارهٔ 50585492540](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50585492540) همهٔ jobها را گذراند و artifact `17349842036` را بارگذاری کرد (۱۳٬۹۱۹٬۹۸۰ بایت؛ SHA-256 آرشیو `81d22c0f40bcac589822bb2a61cd6aa351a461b38057058a36ef00de8a79e5d6`). فایل‌های دانلودشده با `SHA256SUMS.txt` مستقل تطبیق داده شدند: `target/release/codex-account-manager.exe` — ۲۲٬۲۷۷٬۶۳۲ بایت، `718324364f4f92fbe3359217178d5073e3b2e8698ac0d2e199cdee03b8153979`؛ نصب‌کنندهٔ `target/release/bundle/nsis/Codex Account Manager_0.1.8_x64-setup.exe` — ۵٬۷۴۲٬۴۰۷ بایت، `679a6aba397b420a1c55c060fbf8172adebc15af180a0d3d84bd6f3d4e471486`؛ `apps/vscode-extension/codex-account-manager-0.1.8.vsix` — ۱۰٬۸۵۴ بایت، `6754e4e1684c508e265c0c1008a727c58654cd811bb8136f8e2cba63d2cc76f3`. EXE و نصب‌کننده `NotSigned` هستند. این artifact پیش‌نمایش Actions است، نه انتشار عمومی.

## تأیید فرمان محدود به پروژه و راستی‌آزمایی خروجی Windows — ۲۰۲۶-۱۲-۲۰

- کامیت منبع `72b40169fbd670a4714184f1c25270c3b8b8066c` است. اجرای GitHub Actions [شمارهٔ 50648266048](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50648266048) در core ویندوز و لینوکس، Clippy، آزمون‌های workspace، هر ۹ بررسی App Server با Codex رسمی پایدار CLI `0.179.0`، فرانت‌اند، ساخت بسته‌های ویندوز و smoke حفظ دادهٔ ساختگی هنگام نصب/حذف موفق شد. `codex-runtime` در ویندوز ۷۳ آزمون موفق و ۱۰ مورد نادیده‌گرفته‌شده داشت؛ در Ubuntu نتیجه ۷۱ موفق و ۹ نادیده‌گرفته‌شده بود. آزمون‌های تازه اجازه/رد یک‌بارهٔ فرمان، رد فرمان حساس یا بیرون پروژه و بررسی مجدد مسیر کار درست پیش از تأیید را پوشش می‌دهند.
- با Moli `1.1.30` و گزینه‌های `--realtime --scrollbars`، کل fixture رابط `node test/moli-ui.mjs` با سناریوهای اجازه/رد فرمان و فایل موفق شد. `npm.cmd test` شامل ۸۱ آزمون دسکتاپ و ۴ آزمون افزونه گذشت؛ `npm.cmd run typecheck`، `npm.cmd run build --workspace ./apps/desktop` و `cargo fmt --all -- --check` موفق شدند. اجرای محلی تست Rust به‌دلیل نبود MSVC `link.exe` نتوانست لینک شود؛ CI ویندوز همان تست‌های Rust را با موفقیت اجرا کرد.
- artifact پیش‌نمایش `17375213243`: اندازهٔ ۱۳٬۹۱۹٬۶۵۶ بایت؛ digest آرشیو `sha256:5ad17ee0e5fe05533254f2cfe528d847d4a627a91a28303bf030dda2b72298d7`. فایل‌های استخراج‌شده مستقل با `SHA256SUMS.txt` تطبیق داده شدند:
  - `target/release/codex-account-manager.exe` — ۲۲٬۲۴۹٬۹۸۴ بایت؛ SHA-256 برابر `a7bb4f9660be71c3e39d01a3aaec381d7505c45e5111863218be1e053d842c83`.
  - `target/release/bundle/nsis/Codex Account Manager_0.1.8_x64-setup.exe` — ۵٬۷۴۶٬۲۸۴ بایت؛ SHA-256 برابر `1a2d6ae07921ca2722a548d7d0f109a7f8e5e8a3e2671c1cda70b28da8d6d690`.
  - `apps/vscode-extension/codex-account-manager-0.1.8.vsix` — ۱۰٬۸۵۴ بایت؛ SHA-256 برابر `b6c8e5f086b6521e5790309aa4d1578a3dfbdc582897661448fe3ce93260e259`؛ فراداده نسخهٔ `0.1.8` و ناشر `webtanan` را گزارش می‌دهد.
- وضعیت Authenticode برای EXE و نصب‌کننده `NotSigned` است. artifact پیش‌نمایش و smoke ساختگی، مهاجرت درجا روی پروفایل نصب‌شدهٔ کاربر را اثبات نمی‌کنند. پذیرش Windows 11، کدنویسی با حساب واقعیِ مجاز، امضا، بازبینی مستقل امنیت و انتشار عمومی همچنان باز هستند. استقرار GitHub Pages [اجرای 50648264650](https://github.com/webtanan-sketch/Codex-Switch/actions/runs/50648264650) موفق شد.
