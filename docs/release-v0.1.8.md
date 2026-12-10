## Codex Account Manager ۰٫۱٫۸ برای ویندوز

در این نسخه می‌توانید مصرف و باقی‌ماندهٔ همهٔ حساب‌ها را در یک جدول ببینید و هر زمان اولویت تعویض حساب‌ها را تغییر دهید.

### دریافت فایل‌ها

- [نصب‌کنندهٔ Windows x64](https://github.com/webtanan-sketch/Codex-Switch/releases/download/v0.1.8/codex-account-manager-0.1.8-x64-setup.exe)
- [برنامهٔ مستقل EXE](https://github.com/webtanan-sketch/Codex-Switch/releases/download/v0.1.8/codex-account-manager-0.1.8.exe)
- [افزونهٔ همراه VS Code](https://github.com/webtanan-sketch/Codex-Switch/releases/download/v0.1.8/codex-account-manager-0.1.8.vsix)
- [هش‌های SHA-256](https://github.com/webtanan-sketch/Codex-Switch/releases/download/v0.1.8/SHA256SUMS-0.1.8.txt)

### تغییرات

- جدول حساب‌ها بازه‌های مصرف، زمان بازنشانی، سقف هزینه و اعتبار بازنشانی اعلام‌شده از سوی Codex را نمایش می‌دهد.
- می‌توانید حساب‌ها را موقتاً غیرفعال کنید و ترتیب تعویض را تغییر دهید. تعویض خودکار بر اساس سهمیه و اولویت، اعلان ویندوز و پیامک IPPanel از تنظیمات در دسترس‌اند.
- برنامه تازه‌ترین نشست را هنگام همگام‌سازی نگه می‌دارد. دکمهٔ «تلاش برای تمدید نشست در VS Code» پنجرهٔ همان حساب را باز می‌کند تا خود Codex بتواند نشست را هنگام استفاده تمدید کند.
- بررسی سهمیه با Codex 0.174.0 آزموده شد و از اعتبار دسترسی همان حساب استفاده می‌کند. در صورت رد صریح اتصال بر اساس منطقه، بررسی مصرف ۱۵ دقیقه متوقف می‌شود.
- رابط فارسی با فونت وزیرمتن و جدول خواناتر به‌روز شد. گزارش‌های روزانه در بخش «بازیابی» در دسترس‌اند و توکن‌ها در گزارش ثبت نمی‌شوند.

فایل‌های اجرایی امضای دیجیتال ندارند. پیش از اجرا، هش فایل دانلودشده را با فهرست منتشرشده مقایسه کنید. جزئیات آزمون‌ها در [گزارش اعتبارسنجی](https://github.com/webtanan-sketch/Codex-Switch/blob/v0.1.8/docs/VALIDATION.md) آمده است. [صفحهٔ معرفی برنامه](https://webtanan-sketch.github.io/Codex-Switch/)

## English

Version 0.1.8 adds an all-account quota dashboard, editable switching priority, and the option to disable individual accounts. Turn on automatic switching, Windows notifications, or IPPanel SMS alerts in Settings as needed.

Codex Switch preserves the newest saved credentials and opens the corresponding VS Code profile when you choose to try session renewal. Quota checks use each account’s access token and were tested with Codex 0.174.0. An explicit regional rejection pauses quota checks for 15 minutes. Daily diagnostic logs are available in Recovery.

The Windows x64 installer, standalone EXE, VS Code companion VSIX, and SHA-256 manifest are attached below. Windows executables are unsigned.
