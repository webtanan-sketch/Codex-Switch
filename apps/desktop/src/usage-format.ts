import type {Language} from "./i18n";
import type {UsageSnapshot} from "@codex-manager/shared-types";

const accessExpired = "اعتبار دسترسی این حساب پایان یافته است. Codex می‌تواند نشست ذخیره‌شده را هنگام استفاده تمدید کند.";
const accessRejected = "Codex اعتبار دسترسی فعلی را نپذیرفت. ابتدا تمدید نشست را در VS Code امتحان کنید.";

export function isSessionUsageError(error: unknown): boolean {
  return error === accessExpired || error === accessRejected;
}

export function usageErrorMessage(error: unknown): string {
  const message = String(error);
  switch (message) {
    case accessExpired:
    case accessRejected:
    case "OpenAI اتصال از این منطقه را نپذیرفت. بررسی خودکار مصرف موقتاً متوقف شد.":
      return message;
    case "Reading usage limits timed out. Try again shortly.":
      return "زمان انتظار برای دریافت مصرف تمام شد. دوباره تلاش کنید.";
    case "Choose a valid executable installed on this computer.":
      return "مسیر فایل اجرایی Codex را در تنظیمات بررسی کنید.";
    default:
      return "دریافت مصرف ممکن نشد. دوباره تلاش کنید.";
  }
}

export function remainingPercent(used: number): number {
  return Math.max(0, Math.min(100, 100 - used));
}

export function isCurrentUsage(usage: UsageSnapshot, now: number, maxAge = 120): boolean {
  const spendReset = usage.spendLimit?.resetsAt;
  const hasReset = (reset: number | null | undefined) => reset != null && usage.checkedAt < reset && reset <= now;
  return usage.checkedAt <= now && now - usage.checkedAt <= maxAge
    && !hasReset(spendReset) && !usage.windows.some(({resetsAt}) => hasReset(resetsAt));
}

export function isUsageBlocked(usage: UsageSnapshot): boolean {
  return usage.providerBlocked || usage.ordinaryUsageAllowed === false
    || (usage.ordinaryUsageAllowed !== true && usage.windows.some(window => window.usedPercent >= 100));
}

export function windowLabel(minutes: number | null, kind: string, language: Language): string {
  const fa = language === "fa";
  const number = (value: number) => new Intl.NumberFormat(fa ? "fa-IR" : "en-US").format(value);
  if (minutes === 10080) return fa ? "محدودیت هفتگی" : "Weekly limit";
  if (minutes == null) return kind === "primary"
    ? (fa ? "بازهٔ کوتاه‌مدت" : "Short-term window")
    : (fa ? "بازهٔ بلندمدت" : "Long-term window");
  if (minutes % 1440 === 0) return fa ? `بازهٔ ${number(minutes / 1440)} روزه` : `${number(minutes / 1440)}-day window`;
  if (minutes % 60 === 0) return fa ? `بازهٔ ${number(minutes / 60)} ساعته` : `${number(minutes / 60)}-hour window`;
  return fa ? `بازهٔ ${number(minutes)} دقیقه‌ای` : `${number(minutes)}-minute window`;
}

export function resetCountdown(resetsAt: number | null, now: number, language: Language): string {
  const fa = language === "fa";
  if (resetsAt == null) return fa ? "زمان بازنشانی اعلام نشده" : "Reset time not reported";
  let seconds = Math.ceil(resetsAt - now);
  if (seconds <= 0) return fa ? "در انتظار تازه‌سازی از Codex" : "Waiting for a fresh Codex update";
  const parts: string[] = [];
  for (const [size, persian, english] of [[86400,"روز","d"],[3600,"ساعت","h"],[60,"دقیقه","m"],[1,"ثانیه","s"]] as const) {
    const count = Math.floor(seconds / size);
    seconds %= size;
    if (count) parts.push(`${new Intl.NumberFormat(fa ? "fa-IR" : "en-US").format(count)} ${fa ? persian : english}`);
    if (parts.length === 2) break;
  }
  return parts.join(fa ? " و " : " ");
}
