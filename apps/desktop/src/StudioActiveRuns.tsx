import {useEffect, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {ActiveStudioRun, Profile, RecentStudioProject} from "@codex-manager/shared-types";

const states: Record<ActiveStudioRun["state"], string> = {
  starting: "در حال خواندن وضعیت اجراها…",
  running: "در حال اجرا",
  stopping: "در حال توقف Codex…",
  settling: "در حال ثبت نتیجهٔ دستور تکمیلی",
};

export function StudioActiveRuns({projects, profiles, activeId, disabled, onOpen, t}: {
  projects: readonly RecentStudioProject[];
  profiles: readonly Profile[];
  activeId?: string;
  disabled: boolean;
  onOpen: (id: string) => void;
  t: (value: string) => string;
}) {
  const [runs, setRuns] = useState<ActiveStudioRun[] | null>(null);
  const [error, setError] = useState(false);
  useEffect(() => {
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    async function read() {
      try {
        const result = await invoke<ActiveStudioRun[]>("list_studio_active_runs");
        if (!disposed) {
          setRuns(result);
          setError(false);
        }
      } catch {
        if (!disposed) {
          setRuns(null);
          setError(true);
        }
      }
      if (!disposed) timer = setTimeout(() => void read(), 1200);
    }
    void read();
    return () => { disposed = true; clearTimeout(timer); };
  }, []);
  return <details className="studio-global-activity">
    <summary>{t("فعالیت سراسری پروژه‌ها")} · {runs === null ? "—" : runs.length.toLocaleString()}</summary>
    {error ? <p className="studio-global-activity-error" role="status">{t("وضعیت اجراها در دسترس نیست.")}</p>
      : runs === null ? <p className="hint" role="status">{t("در حال خواندن وضعیت اجراها…")}</p>
      : runs.length === 0 ? <p className="hint">{t("هیچ اجرای فعالی گزارش نشده است.")}</p>
      : <ul className="studio-global-activity-list">
        {runs.map(run => {
          const project = projects.find(item => item.id === run.projectId);
          const profile = profiles.find(item => item.id === run.profileId && !item.disabled);
          return <li key={JSON.stringify([run.projectId, run.profileId, run.id])}>
            <button type="button" disabled={disabled || !project || !profile}
              aria-current={run.projectId === activeId ? "true" : undefined}
              data-run-state={run.state} onClick={() => onOpen(run.projectId)}>
              <span className="studio-global-activity-name">
                <bdi>{project?.name ?? t("پروژهٔ ثبت‌شده")}</bdi>
                {profile && <small><bdi>{profile.name}</bdi></small>}
              </span>
              <span className="studio-global-activity-state">{t(run.awaitingApproval ? "در انتظار تأیید تغییرات" : states[run.state])}</span>
            </button>
          </li>;
        })}
      </ul>}
  </details>;
}
