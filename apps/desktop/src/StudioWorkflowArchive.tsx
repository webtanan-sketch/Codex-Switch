import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {archivePreview,historicalEntries,validArchive,type ArchiveIndex} from "./studio-workflow-archive";
import type {WorkflowHandoff} from "./studio-handoff";

export function StudioWorkflowArchive({projectId,revision,onBusyChange,t}:{
  projectId:string;revision:number;onBusyChange:(value:boolean)=>void;t:(value:string)=>string;
}) {
  const [open,setOpen]=useState(false);
  const [reload,setReload]=useState(0);
  const [index,setIndex]=useState<ArchiveIndex|null>(null);
  const [selected,setSelected]=useState<number|null>(null);
  const [preview,setPreview]=useState<{revision:number;text:string}|null>(null);
  const [error,setError]=useState("");
  const [previewError,setPreviewError]=useState(false);
  const [confirm,setConfirm]=useState(false);
  const [busy,setBusy]=useState(false);
  const pending=useRef(false);
  const entries=index?historicalEntries(index,revision):[];
  const entry=entries.find(row=>row.revision===selected);
  const text=entry&&preview?.revision===entry.revision?preview.text:null;
  function refresh() {
    setIndex(null);setSelected(null);setPreview(null);setConfirm(false);
    setError("");setPreviewError(false);setReload(n=>n+1);
  }
  useEffect(()=>{
    if(!open)return;
    let active=true;
    void invoke<ArchiveIndex>("list_studio_workflow_archive",{projectId,revision})
      .then(value=>{if(active){
        if(!validArchive(value,revision))throw Error("invalid index");
        setIndex(value);
      }}).catch(problem=>{if(active)setError(String(problem)==="draft-conflict"
        ?"نسخهٔ طرح تغییر کرده است؛ طراح را بازخوانی کنید.":"خواندن آرشیو انجام نشد.");});
    return ()=>{active=false;};
  },[open,projectId,revision,reload]);
  useEffect(()=>{
    if(!open||!entry)return;
    let active=true;
    void invoke<WorkflowHandoff[]>("list_studio_workflow_handoffs",{projectId,revision:entry.revision})
      .then(rows=>{
        if(!active)return;
        const packet=archivePreview(projectId,revision,entry,rows);
        if(packet===null)throw Error("invalid archive");
        setPreview({revision:entry.revision,text:packet});
      }).catch(()=>{if(active)setPreviewError(true);});
    return ()=>{active=false;};
  },[open,projectId,revision,entry?.revision,entry?.count,reload]);
  async function prune() {
    if(!entry||!text||!confirm||pending.current)return;
    pending.current=true;setBusy(true);onBusyChange(true);setError("");
    try {
      const removed=await invoke<number>("prune_studio_workflow_archive",
        {projectId,revision,archived:entry.revision,expectedCount:entry.count});
      if(removed!==entry.count)throw Error("unexpected count");
      refresh();
    } catch {
      setConfirm(false);setPreview(null);setPreviewError(true);
      setError("حذف آرشیو تأیید نشد؛ پیش از تلاش مجدد بازخوانی کنید.");
    } finally {pending.current=false;setBusy(false);onBusyChange(false);}
  }
  return <section className="studio-workflow-archive">
    <button type="button" aria-expanded={open} disabled={busy} onClick={()=>{
      if(pending.current)return;
      refresh();setOpen(value=>!value);
    }}>{t(open?"بستن آرشیو گزارش‌ها":"تاریخچه و آرشیو گزارش‌ها")}</button>
    {open&&<>
      <p className="hint">{t("فقط گزارش‌های تاریخی قابل بازیابی هستند؛ طرح کامل نسخه‌های گذشته ذخیره نشده است.")}</p>
      <button type="button" disabled={busy} onClick={refresh}>{t("بازخوانی آرشیو")}</button>
      {error&&<p className="usage-error" role="alert">{t(error)}</p>}
      {!index&&!error&&<p role="status" className="hint">{t("در حال خواندن گزارش‌ها…")}</p>}
      {index&&<>
        <div className="studio-archive-capacity"><strong><bdi>{index.total} / {index.capacity}</bdi></strong>
          <span>{t("ظرفیت گزارش‌های پروژه")}</span></div>
        <progress value={index.total} max={index.capacity} aria-label={t("ظرفیت گزارش‌های پروژه")}/>
        <p className="hint">{t("نسخهٔ فعال از حذف محافظت می‌شود. هیچ حذف خودکاری انجام نمی‌شود.")}</p>
        {!entries.length?<p className="hint">{t("گزارش تاریخی موجود نیست.")}</p>:<div className="studio-archive-revisions">
          {entries.map(row=><button type="button" data-archive-revision={row.revision} key={row.revision}
            disabled={busy} aria-pressed={selected===row.revision} onClick={()=>{
              setConfirm(false);setPreview(null);setPreviewError(false);setSelected(row.revision===selected?null:row.revision);
            }}><bdi>v{row.revision} · {row.count}</bdi></button>)}
        </div>}
        {entry&&<div className="studio-archive-preview">
          <strong><bdi>v{entry.revision}</bdi> · {t("گزارش تاریخی")}</strong>
          {previewError?<p className="usage-error" role="alert">{t("خواندن گزارش‌های تحویل انجام نشد.")}</p>
            :text===null?<p className="hint" role="status">{t("در حال خواندن گزارش‌ها…")}</p>
            :<>
              <p className="hint">{t("در صورت نیاز، پیش از حذف متن را در جای امن کپی کنید؛ این خروجی وارد زمان‌بند نمی‌شود.")}</p>
              <textarea readOnly dir="ltr" rows={10} value={text} aria-label={t("متن گزارش تاریخی")} onFocus={event=>event.currentTarget.select()}/>
              {!confirm?<button type="button" disabled={busy} onClick={()=>setConfirm(true)}>{t("حذف نسخهٔ تاریخی")}</button>
                :<div className="studio-archive-confirm">
                  <p>{t("همهٔ گزارش‌های این نسخه از آرشیو حذف می‌شوند و از این برنامه قابل بازیابی نیستند.")} <bdi>v{entry.revision} · {entry.count}</bdi></p>
                  <button type="button" disabled={busy} onClick={()=>setConfirm(false)}>{t("انصراف")}</button>
                  <button type="button" disabled={busy} onClick={()=>void prune()}>{t("تأیید حذف گزارش‌های تاریخی")}</button>
                </div>}
            </>}
        </div>}
      </>}
    </>}
  </section>;
}
