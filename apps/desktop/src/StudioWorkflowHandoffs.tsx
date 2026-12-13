import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {formatHandoffContext,handoffContext,validReport,REPORT_LIMITS,type HandoffInput,type WorkflowHandoff} from "./studio-handoff";
import type {WorkflowTask} from "./studio-workflow";

const labels:Record<keyof HandoffInput,string>={
  summary:"خلاصهٔ تحویل",files:"ارجاع فایل‌ها",checks:"شواهد بررسی و تست",limitations:"محدودیت‌ها و موارد باز",
};
const empty=():HandoffInput=>({summary:"",files:"",checks:"",limitations:""});

export function StudioWorkflowHandoffs({projectId,revision,task,t}:{
  projectId:string;revision:number;task:WorkflowTask;t:(value:string)=>string;
}) {
  const [reports,setReports]=useState<WorkflowHandoff[]|null>(null);
  const [report,setReport]=useState<HandoffInput>(empty);
  const [reload,setReload]=useState(0);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState("");
  const pending=useRef(false);
  useEffect(()=>{
    let active=true;
    setReports(null);setError("");
    void invoke<WorkflowHandoff[]>("list_studio_workflow_handoffs",{projectId,revision})
      .then(rows=>{if(active)setReports(rows);})
      .catch(()=>{if(active)setError("خواندن گزارش‌های تحویل انجام نشد.");});
    return ()=>{active=false;};
  },[projectId,revision,reload]);
  const context=reports?handoffContext(task,reports):null;
  const packet=reports?formatHandoffContext(revision,task,reports):null;
  const ready=!!context&&!context.own&&!context.missing.length&&!!task.title.trim()&&!!task.objective.trim();
  async function record() {
    if(pending.current||!ready||!validReport(report))return;
    pending.current=true;setBusy(true);setError("");
    try {
      await invoke("record_studio_workflow_handoff",{projectId,revision,taskId:task.id,report});
      setReports(null);setReport(empty());setReload(n=>n+1);
    } catch(problem) {
      setError(String(problem)==="attachment-limit"?"ظرفیت ۹۶ گزارش پروژه تکمیل شده است."
        :String(problem)==="draft-conflict"?"گزارش یا نسخهٔ طرح تغییر کرده یا پیش‌نیاز موجود نیست؛ بازخوانی کنید."
        :"ثبت گزارش انجام نشد؛ متن محلی حفظ شده است.");
    } finally {pending.current=false;setBusy(false);}
  }
  return <section className="studio-handoff">
    <h3>{t("تحویل وظیفه")} <small><bdi>v{revision}</bdi></small></h3>
    <p className="hint">{t("گزارش دستی، تغییرناپذیر و تأییدنشده است. پیش از تغییر وظیفه متن را ثبت کنید.")}</p>
    <button type="button" disabled={busy} onClick={()=>{setReports(null);setReload(n=>n+1);}}>{t("بازخوانی گزارش‌ها")}</button>
    {error&&<p className="usage-error" role="alert">{t(error)}</p>}
    {reports===null&&!error&&<p className="hint" role="status">{t("در حال خواندن گزارش‌ها…")}</p>}
    {reports!==null&&!context&&<p className="usage-error">{t("خواندن گزارش‌های تحویل انجام نشد.")}</p>}
    {context&&<>
      {context.missing.length>0&&<p className="hint">{t("پیش‌نیاز بدون گزارش")}: <bdi>{context.missing.join(", ")}</bdi></p>}
      {packet&&context.sources.length>0&&<details className="studio-role-brief">
        <summary>{t("بستهٔ تحویل پیش‌نیازها")}</summary>
        <textarea readOnly dir="ltr" rows={8} value={packet} aria-label={t("بستهٔ تحویل پیش‌نیازها")} onFocus={event=>event.currentTarget.select()}/>
      </details>}
      {context.own?<div className="studio-handoff-record">
        <strong>{t("گزارش ثبت‌شده")}</strong>
        {(Object.keys(labels) as (keyof HandoffInput)[]).map(key=><div key={key}>
          <small>{t(labels[key])}</small><p dir="auto">{context.own!.report[key]||"—"}</p>
        </div>)}
      </div>:<fieldset disabled={busy||!ready} className="studio-handoff-fields">
        {(Object.keys(labels) as (keyof HandoffInput)[]).map(key=><label key={key}>{t(labels[key])}
          <textarea dir="auto" rows={2} maxLength={REPORT_LIMITS[key]} value={report[key]}
            onChange={event=>setReport(value=>({...value,[key]:event.target.value}))}/>
        </label>)}
        <button type="button" className="primary" disabled={!validReport(report)} onClick={()=>void record()}>{t("ثبت قطعی گزارش تحویل")}</button>
      </fieldset>}
    </>}
    <p className="hint">{t("گزارش‌های نسخه‌های قدیمی حفظ می‌شوند ولی در نسخهٔ جدید قابل استفاده نیستند. ظرفیت کل پروژه ۹۶ گزارش است.")}</p>
  </section>;
}
