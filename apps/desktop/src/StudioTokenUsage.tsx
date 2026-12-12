import {useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioTokenCounts, StudioTokenLedger, StudioTurnUsage, StudioUsageTotals} from "@codex-manager/shared-types";

type Translate = (message: string) => string;

const categories: [keyof StudioTokenCounts, string][] = [
  ["inputTokens", "توکن ورودی"],
  ["cachedInputTokens", "ورودی از کش"],
  ["cacheWriteInputTokens", "ورودی نوشته‌شده در کش"],
  ["outputTokens", "توکن خروجی"],
  ["reasoningOutputTokens", "بخش استدلال از خروجی"],
];

function count(value: number | null, t: Translate) {
  return value === null ? t("نامشخص") : value.toLocaleString();
}

export function StudioTokenUsage({usage, budget, storageProblem, t}: {
  usage: StudioTurnUsage | null; budget: number | null; storageProblem: boolean; t: Translate;
}) {
  if (!usage && budget === null && !storageProblem) return null;
  return <section className="studio-token-usage" aria-label={t("توکن‌های گزارش‌شده توسط Codex")}>
    <dl className="studio-compat-summary">
      <div><dt>{t("توکن این پیام")}</dt><dd>{count(usage?.turn?.totalTokens ?? null, t)}</dd></div>
      {usage && <div><dt>{t("مجموع توکن نشست")}</dt><dd>{count(usage.thread.totalTokens, t)}</dd></div>}
      {usage?.modelContextWindow != null && <div><dt>{t("اندازهٔ پنجرهٔ زمینه")}</dt><dd>{count(usage.modelContextWindow, t)}</dd></div>}
      {budget !== null && <div><dt>{t("سقف این پیام")}</dt><dd>{count(budget, t)}</dd></div>}
    </dl>
    {usage && <details>
      <summary>{t(usage.turn ? "جزئیات توکن این پیام" : "جزئیات آخرین گزارش مدل")}</summary>
      <dl className="studio-compat-summary">{categories.map(([key, label]) => {
        const value = (usage.turn ?? usage.latest)[key];
        return value !== null && <div key={key}><dt>{t(label)}</dt><dd>{count(value, t)}</dd></div>;
      })}</dl>
    </details>}
    {usage && !usage.turn && <p className="hint">{t("مقدار آغازین این پیام از Codex قابل تأیید نبود.")}</p>}
    {usage?.budgetReached && <p role="status" className="usage-error">{t("مصرف گزارش‌شده به سقف این پیام رسید.")}</p>}
    {storageProblem && <p role="status" className="usage-error">{t("ذخیرهٔ گزارش توکن روی این دستگاه انجام نشد.")}</p>}
  </section>;
}

function UsageTotal({value, label, t}: {value: StudioUsageTotals; label: string; t: Translate}) {
  return <p>{t(label)} · <bdi>{count(value.totalTokens, t)}</bdi> · {t("پیام‌های دارای شمارش")} <bdi>{value.measuredTurns}</bdi> / <bdi>{value.recordedTurns}</bdi></p>;
}

export function StudioTokenHistory({projectId, profileId, threadId, t}: {
  projectId: string; profileId: string; threadId: string | null; t: Translate;
}) {
  const [expanded, setExpanded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState(false);
  const [ledger, setLedger] = useState<StudioTokenLedger>();

  async function load() {
    setExpanded(true);
    setBusy(true);
    setProblem(false);
    try {
      setLedger(await invoke<StudioTokenLedger>("read_studio_token_ledger", {projectId, profileId, threadId}));
    } catch {
      setLedger(undefined);
      setProblem(true);
    } finally {
      setBusy(false);
    }
  }

  return <section className="studio-token-history" aria-label={t("گزارش توکن Studio")}>
    <button type="button" aria-expanded={expanded} aria-controls="studio-token-ledger" disabled={busy}
      onClick={() => expanded ? setExpanded(false) : void load()}>{t("گزارش توکن Studio")}</button>
    <div id="studio-token-ledger" hidden={!expanded}>
      {busy && <p role="status">{t("در حال خواندن گزارش توکن…")}</p>}
      {problem && <p role="status" className="usage-error">{t("گزارش محلی توکن خوانده نشد.")}</p>}
      {!busy && <button type="button" onClick={() => void load()}>{t("تازه‌سازی گزارش توکن")}</button>}
      {ledger && <>
        <UsageTotal value={ledger.project} label="توکن ثبت‌شده برای پروژه و حساب انتخاب‌شده" t={t}/>
        {ledger.thread && <UsageTotal value={ledger.thread} label="توکن ثبت‌شده برای این نشست در Studio" t={t}/>}
        {ledger.recent.length > 0 ? <div className="studio-token-table">
          <table>
            <caption>{t("آخرین گزارش‌های ثبت‌شده")}</caption>
            <thead><tr>{["زمان ثبت", "مدل", "توکن این پیام", "مجموع توکن نشست", "سقف این پیام"].map(label =>
              <th scope="col" key={label}>{t(label)}</th>)}</tr></thead>
            <tbody>{ledger.recent.map((sample, index) => <tr key={index}>
              <td><bdi>{new Date(sample.recordedAt * 1000).toLocaleString()}</bdi></td>
              <td><bdi>{sample.provider}/{sample.model}</bdi></td>
              <td>{count(sample.turn?.totalTokens ?? null, t)}</td>
              <td>{count(sample.threadTokens, t)}</td>
              <td>{sample.budgetTokens === null ? "—" : count(sample.budgetTokens, t)}</td>
            </tr>)}</tbody>
          </table>
        </div> : <p>{t("برای این محدوده هنوز گزارشی ثبت نشده است.")}</p>}
      </>}
    </div>
  </section>;
}
