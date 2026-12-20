import {useEffect, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioCommandLogPage, StudioStoredCommandLog} from "@codex-manager/shared-types";
import {groupCommandLogsByLocalDay} from "./studio-command-log-groups";

type Props = {
  projectId: string;
  profileId: string;
  threadId: string;
  finishedTurn?: string;
  t: (message: string) => string;
};

export function StudioCommandLogs({projectId, profileId, threadId, finishedTurn, t}: Props) {
  const [open, setOpen] = useState(false);
  const [logs, setLogs] = useState<StudioStoredCommandLog[]>();
  const [error, setError] = useState(false);
  const [selected, setSelected] = useState<StudioStoredCommandLog>();

  useEffect(() => {
    if (!open) return;
    let active = true;
    setError(false);
    setLogs(undefined);
    setSelected(undefined);
    void invoke<StudioStoredCommandLog[]>("list_studio_command_logs", {projectId, profileId, threadId})
      .then(result => { if (active) setLogs(result); })
      .catch(() => { if (active) setError(true); });
    return () => { active = false; };
  }, [open, projectId, profileId, threadId, finishedTurn]);

  return <details className="studio-command-archive" onToggle={event => setOpen(event.currentTarget.open)}>
    <summary>{t("لاگ‌های ذخیره‌شدهٔ این گفت‌وگو")}</summary>
    <div role="status">
      {open && !logs && !error && t("در حال خواندن لاگ‌ها…")}
      {error && <p className="usage-error">{t("خواندن لاگ ذخیره‌شده انجام نشد.")}</p>}
      {logs?.length === 0 && <p>{t("برای این گفت‌وگو لاگی ذخیره نشده است.")}</p>}
    </div>
    {logs && groupCommandLogsByLocalDay(logs).map(day => <section className="studio-command-log-day" key={day.key}>
      <h5>{new Intl.DateTimeFormat(document.documentElement.lang || undefined, {dateStyle: "full"}).format(day.date)}</h5>
      <ul>
        {day.logs.map(log => <li key={JSON.stringify([log.intent, log.id])}>
          <button type="button" aria-pressed={selected === log} onClick={() => setSelected(log)}>
            <bdi dir="auto">{log.name ?? t("فرمان")}</bdi>
          </button>
          <time dateTime={new Date(log.capturedAt * 1000).toISOString()}>
            {new Date(log.capturedAt * 1000).toLocaleTimeString(document.documentElement.lang || undefined)}
          </time>
        </li>)}
      </ul>
    </section>)}
    {selected && <CommandLogView key={JSON.stringify([selected.intent, selected.id])}
      {...{projectId, profileId, threadId, t}} log={selected}/>}
  </details>;
}

function CommandLogView({projectId, profileId, threadId, t, log}: Props & {log: StudioStoredCommandLog}) {
  const [offsets, setOffsets] = useState([0]);
  const [page, setPage] = useState<StudioCommandLogPage>();
  const [error, setError] = useState(false);
  const offset = offsets[offsets.length - 1];

  useEffect(() => {
    let active = true;
    setPage(undefined);
    setError(false);
    void invoke<StudioCommandLogPage>("read_studio_command_log", {
      projectId, profileId, request: {threadId, intent: log.intent, commandId: log.id, offset},
    }).then(result => { if (active) setPage(result); })
      .catch(() => { if (active) setError(true); });
    return () => { active = false; };
  }, [projectId, profileId, threadId, log, offset]);

  return <section aria-label={t("خروجی فرمان")}>
    {log.exitCode !== null && <p>{t("کد خروج")} <bdi>{log.exitCode}</bdi></p>}
    {log.partial && <p className="hint">{t("این لاگ بخشی از خروجی فرمان را دارد.")}</p>}
    {log.redacted && <p className="hint">{t("بخش‌هایی از خروجی به دلیل احتمال وجود اطلاعات حساس پنهان شدند.")}</p>}
    {error && <p role="status" className="usage-error">{t("خواندن لاگ ذخیره‌شده انجام نشد.")}</p>}
    {page && <pre dir="auto" tabIndex={0}>{page.text || t("خروجی متنی ثبت نشد.")}</pre>}
    <button type="button" disabled={offsets.length <= 1 || (!page && !error)}
      onClick={() => setOffsets(history => history.slice(0, -1))}>{t("صفحهٔ قبلی لاگ")}</button>
    <button type="button" disabled={page?.nextOffset == null}
      onClick={() => { if (page?.nextOffset != null) setOffsets([...offsets, page.nextOffset]); }}>
      {t("صفحهٔ بعدی لاگ")}
    </button>
  </section>;
}
