import {useEffect, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {UsageResetCredit, UsageSnapshot, UsageWindow} from "@codex-manager/shared-types";
import type {Language} from "./i18n";
import {isCurrentUsage, isSessionUsageError, isUsageBlocked, remainingPercent, resetCountdown, usageErrorMessage, windowLabel} from "./usage-format";

const resetStatus: Record<UsageResetCredit["status"], string> = {
  available: "آمادهٔ استفاده",
  redeeming: "در حال اعمال",
  redeemed: "استفاده‌شده",
  unknown: "نامشخص",
};

interface UsagePanelProps {
  profileId: string;
  language: Language;
  t: (value: string) => string;
  onRenew: () => void;
  onRelogin?: () => void;
  compact?: boolean;
}

export function UsagePanel({profileId, language, t, onRenew, onRelogin, compact = false}: UsagePanelProps) {
  const [usage, setUsage] = useState<UsageSnapshot>();
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [refreshTick, setRefreshTick] = useState(0);
  const [now, setNow] = useState(() => Date.now() / 1000);

  useEffect(() => {
    let disposed = false;
    setLoading(true);
    setError("");
    void invoke<UsageSnapshot>("read_profile_usage", {profileId}).then(value => {
      if (disposed) return;
      if (value.profileId !== profileId) {
        setError("حساب مصرف خوانده‌شده با این کارت یکسان نیست. دوباره حساب را بررسی کنید.");
        return;
      }
      setUsage(value);
    }).catch(error => {
      if (!disposed) setError(usageErrorMessage(error));
    }).finally(() => {
      if (!disposed) setLoading(false);
    });
    return () => { disposed = true; };
  }, [profileId, refreshTick]);

  useEffect(() => {
    const clock = setInterval(() => setNow(Date.now() / 1000), 1000);
    const poll = setInterval(() => setRefreshTick(value => value + 1), 300_000);
    return () => { clearInterval(clock); clearInterval(poll); };
  }, []);

  const locale = language === "fa" ? "fa-IR" : "en-US";
  const date = (seconds: number) => new Intl.DateTimeFormat(locale, {
    dateStyle: "medium", timeStyle: "short",
  }).format(seconds * 1000);
  const number = new Intl.NumberFormat(locale);
  const percent = new Intl.NumberFormat(locale, {maximumFractionDigits: 1, style: "percent"});
  const coolingDown = usage !== undefined && isCurrentUsage(usage, now, 55);
  const titleId = `usage-title-${profileId}`;
  const renderWindows = (windows: UsageWindow[]) => <div className="usage-windows">
    {windows.map(window => {
      const remaining = remainingPercent(window.usedPercent);
      const label = windowLabel(window.durationMins, window.kind, language);
      return <div className="usage-window" key={window.kind}>
        <div className="usage-window-label">{label}</div>
        <strong>{percent.format(remaining / 100)} <small>{t("باقی‌مانده")}</small></strong>
        <progress max={100} value={remaining} aria-label={`${label} ${t("باقی‌مانده")}`}/>
        <p>{t("تا بازنشانی:")} {resetCountdown(window.resetsAt, now, language)}</p>
        {window.resetsAt != null && <small>{t("بازنشانی در:")} {date(window.resetsAt)}</small>}
      </div>;
    })}
  </div>;

  return <section className={`usage-panel${compact ? " usage-panel-compact" : ""}`} aria-labelledby={titleId} aria-busy={loading}>
    <div className="usage-heading">
      <h2 id={titleId}>{t(compact ? "محدودیت مصرف این حساب" : "محدودیت مصرف حساب فعال")}</h2>
      <button disabled={loading || coolingDown} onClick={() => setRefreshTick(value => value + 1)}>
        {loading ? t("در حال دریافت…") : t("تازه‌سازی مصرف")}
      </button>
    </div>
    {error && <div className="usage-error" role="status">
      <p>{t(error)}</p>
      {isSessionUsageError(error) && <div className="actions">
        <button className="primary" disabled={loading} onClick={onRenew}>{t("تلاش برای تمدید نشست در VS Code")}</button>
        {onRelogin && <button disabled={loading} onClick={onRelogin}>{t("ورود مجدد به این حساب")}</button>}
      </div>}
    </div>}
    {!usage && !error && <p role="status">{t("در حال دریافت اطلاعات از Codex…")}</p>}
    {usage && <>
      {isUsageBlocked(usage) && <p className="usage-error">{t(usage.spendLimitReached ? "سقف هزینهٔ حساب به پایان رسیده است." : "Codex در حال حاضر محدودیت مصرف این حساب را اعلام کرده است.")}</p>}
      {usage.windows.length > 0 && renderWindows(usage.windows)}
      {usage.spendLimit && <div className="usage-detail">
        <h3>{t("سقف هزینهٔ فردی")}</h3>
        <p>{percent.format(usage.spendLimit.remainingPercent / 100)} {t("باقی‌مانده")}</p>
        <p className="usage-meta">{t("تا بازنشانی:")} {resetCountdown(usage.spendLimit.resetsAt, now, language)}</p>
      </div>}
      {usage.resetCreditsAvailable !== null && <div className="usage-detail">
        <h3>{t("اعتبار بازنشانی موجود")} <bdi>{number.format(usage.resetCreditsAvailable)}</bdi></h3>
        {usage.resetCredits && usage.resetCredits.length > 0 && <ul className="reset-credit-list">
          {usage.resetCredits.map((credit, index) => <li key={index}>
            <bdi>{credit.title ?? t("اعتبار بازنشانی")}</bdi>
            <small>{t(resetStatus[credit.status])}{credit.expiresAt != null && <> · {t("پایان اعتبار")} {date(credit.expiresAt)}</>}</small>
          </li>)}
        </ul>}
      </div>}
      {usage.additionalLimits.length > 0 && <details className="usage-detail">
        <summary>{t("سهمیه‌های جداگانهٔ مدل‌ها")}</summary>
        {usage.additionalLimits.map(bucket => <div className="usage-bucket" key={bucket.id}>
          <h3><bdi>{bucket.name}</bdi></h3>
          {renderWindows(bucket.windows)}
        </div>)}
      </details>}
      <p className="usage-meta">{t("آخرین بررسی:")} {date(usage.checkedAt)} · {t("تازه‌سازی خودکار هر پنج دقیقه")}</p>
      {usage.windows.length > 0 && usage.windows.every(window => window.durationMins != null && window.durationMins >= 1440) &&
        <p className="usage-meta">{t("Codex در این پاسخ، محدودیت ساعتی جداگانه‌ای اعلام نکرده است.")}</p>}
    </>}
  </section>;
}
