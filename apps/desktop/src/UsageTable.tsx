import {useCallback, useEffect, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {listen} from "@tauri-apps/api/event";
import type {ManagerState, ProfileUsageRecord, UsageDashboard, UsageWindow} from "@codex-manager/shared-types";
import type {Language} from "./i18n";
import {isCurrentUsage, isSessionUsageError, isUsageBlocked, remainingPercent, resetCountdown, usageErrorMessage, windowLabel} from "./usage-format";

interface Props {
  state: ManagerState;
  language: Language;
  t: (value: string) => string;
  busy: boolean;
  onMove: (id: string, direction: "up" | "down") => void;
  onRenew: (id: string) => void;
  onRelogin: (id: string) => void;
}

export function UsageTable({state, language, t, busy, onMove, onRenew, onRelogin}: Props) {
  const [dashboard, setDashboard] = useState<UsageDashboard>();
  const [error, setError] = useState("");
  const [now, setNow] = useState(() => Date.now() / 1000);
  const [requesting, setRequesting] = useState(false);
  const profileIds = state.profiles.map(profile => profile.id).sort().join(",");
  const load = useCallback(async () => {
    setError(""); setRequesting(true);
    try { setDashboard(await invoke<UsageDashboard>("read_all_profile_usage")); }
    catch { setError(t("دریافت جدول مصرف ممکن نشد. دوباره تلاش کنید.")); }
    finally { setRequesting(false); }
  }, [t]);
  useEffect(() => {
    let disposed = false;
    const registrations = Promise.all([
      listen<UsageDashboard>("usage-updated", event => { if (!disposed) setDashboard(event.payload); }),
      listen("profiles-updated", () => { if (!disposed) void load(); }),
    ]);
    void registrations.then(() => { if (!disposed) void load(); });
    const timer = setInterval(() => setNow(Date.now() / 1000), 1000);
    return () => { disposed = true; clearInterval(timer); void registrations.then(stops => stops.forEach(stop => stop())); };
  }, [load, profileIds]);

  const locale = language === "fa" ? "fa-IR" : "en-US";
  const percent = (value: number) => new Intl.NumberFormat(locale, {style: "percent", maximumFractionDigits: 1}).format(value / 100);
  const date = (seconds: number) => new Intl.DateTimeFormat(locale, {dateStyle: "short", timeStyle: "short"}).format(seconds * 1000);
  const windowCell = (window: UsageWindow | undefined) => window ? <div className="quota-cell">
    <span>{windowLabel(window.durationMins, window.kind, language)}</span>
    <strong>{percent(remainingPercent(window.usedPercent))} {t("باقی‌مانده")}</strong>
    <small>{percent(Math.min(100, window.usedPercent))} {t("مصرف‌شده")}</small>
    <progress max={100} value={remainingPercent(window.usedPercent)} aria-label={`${windowLabel(window.durationMins, window.kind, language)} ${t("باقی‌مانده")}`}/>
    <small>{t("تا بازنشانی:")} {resetCountdown(window.resetsAt, now, language)}</small>
    {window.resetsAt != null && <time dateTime={new Date(window.resetsAt * 1000).toISOString()}>{date(window.resetsAt)}</time>}
  </div> : <span className="muted">{t("اعلام نشده")}</span>;
  const recordFor = (id: string): ProfileUsageRecord | undefined => dashboard?.records.find(record => record.profileId === id);
  const refreshing = requesting || dashboard?.refreshing;
  const paused = (dashboard?.networkPausedUntil ?? 0) > now;
  return <section className="usage-dashboard" aria-labelledby="all-usage-title" aria-busy={refreshing}>
    <div className="usage-heading"><div><h2 id="all-usage-title">{t("مصرف همهٔ حساب‌ها")}</h2><p className="hint">{t("حساب با اولویت ۱ زودتر انتخاب می‌شود. ترتیب را هر زمان با پیکان‌ها تغییر دهید.")}</p></div>
      <button disabled={Boolean(refreshing) || paused} onClick={() => void load()}>{refreshing ? t("در حال دریافت…") : t("تازه‌سازی همه")}</button>
    </div>
    {paused && dashboard?.networkPausedUntil && <p className="usage-error" role="status">{t("OpenAI اتصال از این منطقه را نپذیرفت. بررسی خودکار مصرف موقتاً متوقف شد.")} {t("زمان بررسی بعدی:")} {date(dashboard.networkPausedUntil)}</p>}
    {error && <p role="alert" className="usage-error">{error}</p>}
    <div className="usage-table-scroll" tabIndex={0} role="region" aria-label={t("جدول مصرف و اولویت حساب‌ها")}>
      <table className="usage-table"><caption className="sr-only">{t("جدول مصرف و اولویت حساب‌ها")}</caption><thead><tr>
        <th scope="col">{t("اولویت")}</th><th scope="col">{t("حساب")}</th><th scope="col">{t("بازهٔ اصلی")}</th><th scope="col">{t("بازهٔ دوم")}</th><th scope="col">{t("وضعیت")}</th>
      </tr></thead><tbody>{state.profiles.map((profile, index) => {
        const record = profile.disabled ? undefined : recordFor(profile.id);
        const usage = record?.usage?.profileId === profile.id ? record.usage : null;
        const stale = usage !== null && !isCurrentUsage(usage, now);
        const exhausted = usage !== null && isUsageBlocked(usage);
        const unavailable = !usage || Boolean(record?.error) || stale
          || (!exhausted && usage.ordinaryUsageAllowed !== true && usage.windows.length === 0);
        return <tr key={profile.id} className={profile.id === state.activeProfileId ? "is-active" : ""}>
          <td><div className="priority-controls"><strong>{new Intl.NumberFormat(locale).format(index + 1)}</strong><div>
            <button aria-label={`${t("افزایش اولویت")} ${profile.name}`} title={t("افزایش اولویت")} disabled={busy || index === 0} onClick={() => onMove(profile.id, "up")}>↑</button>
            <button aria-label={`${t("کاهش اولویت")} ${profile.name}`} title={t("کاهش اولویت")} disabled={busy || index === state.profiles.length - 1} onClick={() => onMove(profile.id, "down")}>↓</button>
          </div></div></td>
          <th scope="row"><span className="account-table-name">{profile.name}</span>{profile.id === state.activeProfileId && <small className="table-active">{t("فعال")}</small>}</th>
          <td>{windowCell(usage?.windows.find(window => window.kind === "primary"))}</td>
          <td>{windowCell(usage?.windows.find(window => window.kind === "secondary"))}</td>
          <td><span className={`quota-status ${unavailable ? "unknown" : exhausted ? "exhausted" : "available"}`}>{t(profile.disabled ? "غیرفعال در برنامه" : unavailable ? "نامشخص" : exhausted ? "سهمیه تمام شده" : "قابل استفاده")}</span>
            {usage?.spendLimit && <small className="table-checked">{t("سقف هزینهٔ فردی")} · {percent(usage.spendLimit.remainingPercent)} {t("باقی‌مانده")}</small>}
            {usage?.resetCreditsAvailable != null && <small className="table-checked">{t("اعتبار بازنشانی موجود")} <bdi>{new Intl.NumberFormat(locale).format(usage.resetCreditsAvailable)}</bdi></small>}
            {usage && <small className="table-checked">{t("آخرین بررسی:")} {date(usage.checkedAt)}</small>}
            {stale && <small className="table-checked">{t("اطلاعات قدیمی است")}</small>}
            {record?.error && <small className="table-checked">{t(usageErrorMessage(record.error))}</small>}
            {isSessionUsageError(record?.error) && <div className="actions">
              <button className="primary" disabled={busy} onClick={() => onRenew(profile.id)}>{t("تلاش برای تمدید نشست در VS Code")}</button>
              <button disabled={busy} onClick={() => onRelogin(profile.id)}>{t("ورود مجدد به این حساب")}</button>
            </div>}
          </td>
        </tr>;
      })}</tbody></table>
    </div>
    <p className="usage-meta">{t("بررسی خودکار هر یک دقیقه، تا وقتی برنامه کنار ساعت فعال است.")}{dashboard?.lastCheckedAt && <> {t("آخرین بررسی:")} {date(dashboard.lastCheckedAt)}</>}</p>
  </section>;
}
