import {useEffect, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {OpenedStudioProject, Profile, RecentStudioProject} from "@codex-manager/shared-types";
import type {Language} from "./i18n";
import {StudioSessionScope} from "./StudioSessionScope";
import {StudioGitReview} from "./StudioGitReview";
import {StudioProjectSearch} from "./StudioProjectSearch";
import {StudioActiveRuns} from "./StudioActiveRuns";
import {StudioResources} from "./StudioResources";
import {StudioWorkflowStudio} from "./StudioWorkflowStudio";
import {StudioProjectMemory} from "./StudioProjectMemory";
import type {WorkflowTransfer} from "./studio-workflow-transfer";

const errors: Record<string, string> = {
  busy: "پنجرهٔ انتخاب پوشه باز است.",
  folder: "پوشهٔ محلی در دسترس نیست. یک پوشهٔ دیگر انتخاب کنید.",
  moved: "مسیر پروژه تغییر کرده است. پوشه را دوباره انتخاب کنید.",
  unknown: "پروژه در فهرست محلی پیدا نشد.",
  schema: "فهرست پروژه‌ها با نسخهٔ جدیدتری از برنامه ساخته شده است.",
  storage: "خواندن یا ذخیرهٔ فهرست پروژه‌ها انجام نشد.",
};

function projectError(error: unknown) {
  const key = String(error);
  return Object.hasOwn(errors, key) ? errors[key] : errors.storage;
}

export function StudioProjects({language, profiles, t}: {
  language: Language; profiles: readonly Profile[]; t: (value: string) => string;
}) {
  const [recent, setRecent] = useState<RecentStudioProject[]>([]);
  const [opened, setOpened] = useState<OpenedStudioProject[]>([]);
  const [activeId, setActiveId] = useState<string>();
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [workflowOpen,setWorkflowOpen]=useState(false);
  const [memoryOpen,setMemoryOpen]=useState(false);
  const [transfer,setTransfer]=useState<WorkflowTransfer|null>(null);

  useEffect(() => {
    let active = true;
    void invoke<RecentStudioProject[]>("list_studio_projects").then(projects => {
      if (active) setRecent(projects);
    }).catch(problem => {
      if (active) setError(projectError(problem));
    }).finally(() => {
      if (active) setBusy(false);
    });
    return () => { active = false; };
  }, []);

  async function openProject(choice: () => Promise<OpenedStudioProject | null>) {
    setBusy(true);
    setError("");
    try {
      const selected = await choice();
      if (!selected) return;
      const {id} = selected.project;
      setWorkflowOpen(false);
      setMemoryOpen(false);
      setRecent(projects => [selected.project, ...projects.filter(project => project.id !== id)].slice(0, 32));
      setOpened(projects => projects.some(value => value.project.id === id)
        ? projects.map(value => value.project.id === id ? selected : value)
        : [...projects, selected]);
      setActiveId(id);
    } catch (problem) {
      setError(projectError(problem));
    } finally {
      setBusy(false);
    }
  }

  const current = opened.find(value => value.project.id === activeId);

  function closeProject() {
    setWorkflowOpen(false);
    setMemoryOpen(false);
    const remaining = opened.filter(value => value.project.id !== activeId);
    setOpened(remaining);
    setActiveId(remaining.at(-1)?.project.id);
  }

  return <section className="studio-projects" aria-label={t("پروژه‌ها")}>
    <header className="studio-project-heading">
      <div className="studio-project-current">
        <small>{t("پوشهٔ فعال")}</small>
        {opened.length > 1 ? <select aria-label={t("پروژه‌های باز")} value={activeId ?? ""}
          onChange={event => setActiveId(event.target.value)}>
          {opened.map(({project}) => <option key={project.id} value={project.id}>{project.name}</option>)}
        </select> : <h2>{current ? <bdi>{current.project.name}</bdi> : t("هنوز پروژه‌ای باز نشده است.")}</h2>}
        {current && <small className="studio-project-location" title={current.project.path}>
          <bdi>{current.git?.branch ?? current.project.path}</bdi>
        </small>}
      </div>
      <div className="studio-project-actions">
        <button className="primary" type="button" disabled={busy} onClick={() => void openProject(
          () => invoke<OpenedStudioProject | null>("choose_studio_project", {language}),
        )}>{t("انتخاب پوشهٔ پروژه")}</button>
        {current && <button type="button" className="studio-workflow-launch"
          disabled={busy}
          onClick={()=>setWorkflowOpen(true)}>{t("استودیو گردش کار ایجنت‌ها")}</button>}
        {current && <button type="button" disabled={busy} onClick={()=>setMemoryOpen(true)}>{t("حافظهٔ پروژه و ایجنت‌ها")}</button>}
        {current && <button type="button" disabled={busy} onClick={closeProject}>{t("بستن پروژهٔ فعال")}</button>}
      </div>
    </header>
    {error && <p className="usage-error" role="status">{t(error)}</p>}
    <StudioActiveRuns projects={recent} profiles={profiles} activeId={activeId} disabled={busy}
      onOpen={id => void openProject(() => invoke<OpenedStudioProject>("open_studio_project", {id}))} t={t}/>
    <StudioResources t={t}/>
    {current && <StudioProjectMemory key={current.project.id} open={memoryOpen}
      projectId={current.project.id} projectName={current.project.name} onDismiss={()=>setMemoryOpen(false)} t={t}/>}
    {current && <StudioWorkflowStudio key={current.project.id} open={workflowOpen}
      projectId={current.project.id} projectName={current.project.name}
      transferPending={transfer!==null} onTransfer={value=>{setTransfer(previous=>previous??value);setWorkflowOpen(false);}}
      onDismiss={()=>setWorkflowOpen(false)} t={t}/>}
    {current && <details className="studio-project-context">
      <summary>{t("جزئیات پروژه")}</summary>
      <dl className="studio-project-detail">
        <dt>{t("پوشهٔ فعال")}</dt><dd><bdi>{current.project.path}</bdi></dd>
        {current.git ? <>
          <dt>{t("ریشهٔ Git")}</dt><dd><bdi>{current.git.root}</bdi></dd>
          {current.git.linked && <><dt>Git worktree</dt><dd>{t("فضای کاری پیوندشده")}</dd></>}
          <dt>{t("شاخهٔ Git")}</dt><dd>{current.git.branch
            ? <bdi>{current.git.branch}</bdi>
            : t("اطلاعات شاخه در دسترس نیست.")}</dd>
        </> : <><dt>Git</dt><dd>{t("مخزن Git پیدا نشد.")}</dd></>}
        <dt>{t("مجوز اجرای فرمان")}</dt><dd>{t("داده نشده")}</dd>
      </dl>
    </details>}
    {transfer&&<section className="studio-workflow-transfer" aria-label={t("دستور گردش کار در انتظار انتقال")}>
      <div><strong>{t("دستور گردش کار در انتظار انتقال")}</strong> · <bdi>{transfer.projectName} / {transfer.source.taskId} / v{transfer.source.planRevision}</bdi></div>
      <p className="hint">{t("در همان پروژه، حساب مقصد و گفت‌وگوی جدید را انتخاب کنید. هنوز هیچ پیامی ارسال نشده است.")}</p>
      <button type="button" onClick={()=>setTransfer(null)}>{t("لغو انتقال دستور")}</button>
    </section>}
    {current ? <StudioSessionScope key={current.project.id} projectId={current.project.id} profiles={profiles}
      workflowTransfer={transfer?.source.projectId===current.project.id?transfer:null}
      onWorkflowImported={value=>setTransfer(previous=>previous===value?null:previous)} t={t}/>
      : <section className="studio-workspace-empty">
        <div className="studio-empty-mark" aria-hidden="true">⌘</div>
        <h2>{t("پروژه‌ای برای شروع انتخاب کن")}</h2>
        <p>{t("پوشهٔ پروژه را باز کن تا گفت‌وگوها و تغییرات همان پروژه را یک‌جا ببینی.")}</p>
        <button className="primary" type="button" disabled={busy} onClick={() => void openProject(
          () => invoke<OpenedStudioProject | null>("choose_studio_project", {language}),
        )}>{t("انتخاب پوشهٔ پروژه")}</button>
      </section>}
    {current && <details className="studio-project-tools">
      <summary>{t("ابزارهای پروژه")}</summary>
      {current.git && <StudioGitReview key={`git-${current.project.id}`} projectId={current.project.id} t={t}/>}
      <StudioProjectSearch key={`search-${current.project.id}`} projectId={current.project.id} t={t}/>
    </details>}
    {recent.length > 0 && <details className="studio-project-recents">
      <summary>{t("پروژه‌های اخیر")} <span>{recent.length}</span></summary>
      <ul className="studio-project-list">
        {recent.map(project => <li key={project.id}>
          <button type="button" disabled={busy} aria-current={project.id === activeId ? "true" : undefined}
            onClick={() => void openProject(() => invoke<OpenedStudioProject>("open_studio_project", {id: project.id}))}>
            <strong><bdi>{project.name}</bdi></strong>
            <small><bdi>{project.path}</bdi></small>
          </button>
        </li>)}
      </ul>
    </details>}
  </section>;
}
