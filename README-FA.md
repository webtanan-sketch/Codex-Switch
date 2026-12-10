# مدیریت حساب‌های Codex در ویندوز

با این برنامه می‌توانید حساب‌های ChatGPT/Codex خود را نگه‌داری کنید، حساب فعال را تغییر دهید یا برای هر حساب یک محیط جداگانهٔ VS Code باز کنید.

**نسخهٔ ۰٫۱٫۸ برای ویندوز ۶۴ بیتی**

[دانلود نصب‌کننده](https://github.com/webtanan-sketch/Codex-Switch/releases/download/v0.1.8/codex-account-manager-0.1.8-x64-setup.exe) · [دانلود EXE مستقل](https://github.com/webtanan-sketch/Codex-Switch/releases/download/v0.1.8/codex-account-manager-0.1.8.exe) · [افزونهٔ همراه VS Code](https://github.com/webtanan-sketch/Codex-Switch/releases/download/v0.1.8/codex-account-manager-0.1.8.vsix) · [جزئیات و هش SHA-256](https://github.com/webtanan-sketch/Codex-Switch/releases/tag/v0.1.8) · [صفحهٔ معرفی برنامه](https://webtanan-sketch.github.io/Codex-Switch/)

[راهنمای انگلیسی](README.md) · [گزارش اعتبارسنجی](docs/VALIDATION.md) · [معماری](docs/ARCHITECTURE.md) · [بازیابی](docs/RECOVERY.md) · [امنیت](SECURITY.md)

## قابلیت‌ها

- ذخیرهٔ چند حساب و تعویض حساب فعال Codex با تأیید کاربر.
- بازکردن محیط‌های جداگانهٔ VS Code با مسیر داده و `CODEX_HOME` مستقل برای هر حساب.
- جدول مصرف و باقی‌ماندهٔ همهٔ حساب‌ها با زمان بازنشانی و سقف هزینهٔ اعلام‌شده از سوی Codex.
- تنظیم اولویت، غیرفعال‌کردن حساب و تعویض خودکار با اعلان ویندوز یا پیامک IPPanel.
- همگام‌سازی نشست‌های تمدیدشده و گزارش‌های روزانه در بخش «بازیابی».
- رمزگذاری اطلاعات حساب‌های ذخیره‌شده با DPAPI ویندوز.
- رابط فارسی راست‌به‌چپ، تاریخ شمسی و راهنمای بازیابی محلی.

این برنامه دسترسی یا اشتراک Codex فراهم نمی‌کند و سهمیهٔ بیشتری ایجاد نمی‌کند. هر حساب باید متعلق به خود کاربر باشد و ورود به Codex طبق روش رسمی آن انجام می‌شود.

## نصب و شروع کار

۱. [نصب‌کنندهٔ نسخهٔ ۰٫۱٫۸](https://github.com/webtanan-sketch/Codex-Switch/releases/download/v0.1.8/codex-account-manager-0.1.8-x64-setup.exe) را دریافت و اجرا کنید. این نسخه برای Windows 10/11 نسخهٔ ۶۴ بیتی است و برای نصب به دسترسی سرپرست نیاز ندارد.

۲. برنامه را باز کنید و در بخش «تنظیمات»، مسیرهای VS Code و Codex CLI (`Code.exe` و `codex.exe`) را بررسی کنید.

۳. اگر Codex از روش ذخیره‌سازی `keyring` یا `auto` استفاده می‌کند، فقط در صورت نیاز گزینهٔ ذخیره‌سازی فایل‌محور را در خود برنامه فعال کنید. پیش از تغییر `config.toml` نسخهٔ پشتیبان ساخته می‌شود؛ این کار اطلاعات ورود را از Keyring استخراج نمی‌کند و ممکن است لازم باشد دوباره وارد Codex شوید.

۴. در بخش «افزودن حساب»، نام دلخواهی بنویسید و «وارد کردن حساب فعلی» را انتخاب کنید. برای افزودن حساب دیگر، «ورود با ChatGPT» را بزنید، ورود رسمی Codex را در مرورگر کامل کنید و سپس حساب را ذخیره کنید.

۵. برای تغییر حساب فعال، به صفحهٔ حساب‌ها بروید و «تعویض حساب» را بزنید. پیش از تعویض، کارهای جاری خود را ذخیره کنید.

۶. برای کار هم‌زمان با چند حساب، «بازکردن VS Code» را انتخاب کنید. پنجرهٔ VS Code ابتدا باز می‌شود و نصب افزونهٔ رسمی Codex سپس در پس‌زمینه تلاش می‌شود؛ اگر Marketplace یا نصب افزونه در دسترس نباشد، بازشدن VS Code متوقف نمی‌شود. برای نصب آفلاین، راهنمای [ساخت و نصب ویندوز](docs/BUILD-WINDOWS.md#codex-missing-from-an-accounts-vs-code-window) را ببینید.

## محدودیت مصرف و حریم خصوصی

جدول اصلی بازه‌های مصرف و زمان بازنشانی را برای همهٔ حساب‌های فعال در برنامه نشان می‌دهد. در کارت هر حساب می‌توانید جزئیات همان حساب را ببینید. سهمیه بر اساس پاسخ Codex نمایش داده می‌شود. در صورت رد صریح اتصال بر اساس منطقه، بررسی مصرف ۱۵ دقیقه متوقف می‌شود. راهنمای تنظیم اولویت، تمدید نشست و پیامک در [راهنمای فارسی برنامه](docs/AUTOMATION-FA.md) آمده است.

اطلاعات حساب‌های ذخیره‌شده با DPAPI حساب ویندوز رمزگذاری می‌شوند. فایل ورود حساب فعال برای استفادهٔ Codex روی رایانه می‌ماند. درخواست بررسی مصرف از اعتبار دسترسی همان حساب استفاده می‌کند. اگر پیامک را فعال کنید، متن اعلان و شماره‌های پیامک برای IPPanel ارسال می‌شوند.

## وضعیت نسخهٔ منتشرشده

فایل‌های اجرایی امضای دیجیتال ندارند؛ بنابراین Windows SmartScreen ممکن است دربارهٔ ناشناخته‌بودن ناشر هشدار دهد. پیش از اجرا، هش `SHA-256` را در [صفحهٔ انتشار نسخهٔ ۰٫۱٫۸](https://github.com/webtanan-sketch/Codex-Switch/releases/tag/v0.1.8) بررسی کنید.

تست‌های ویندوز و سازگاری با Codex 0.174.0 در [گزارش اعتبارسنجی](docs/VALIDATION.md#local-windows-update-018) ثبت شده‌اند.

## ساخت از سورس

نیازمندی‌ها: Node.js ۲۲ یا بالاتر، Rust پایدار، ابزارهای C++ ویژوال استودیو و `WebView2`.

```powershell
git clone https://github.com/webtanan-sketch/Codex-Switch.git
cd Codex-Switch
npm ci
cargo test --workspace --exclude codex-account-manager
npm run typecheck
npm test
npm run desktop:build
npm run extension:package
```

نصب‌کننده در `target/release/bundle/nsis` و افزونهٔ VS Code با پسوند `.vsix` در `apps/vscode-extension` ساخته می‌شود. راهنمای جزئی‌تر ساخت ویندوز در [BUILD-WINDOWS.md](docs/BUILD-WINDOWS.md) آمده است.

## مجوز و ارتباط

این پروژه با مجوز [Apache License `2.0`](LICENSE) منتشر می‌شود و مستقل از OpenAI و Microsoft است.
