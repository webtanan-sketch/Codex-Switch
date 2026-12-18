import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {emptyNotes,sameNotes,validMemory,validNotes,MEMORY_FIELDS,MEMORY_FIELD_LIMIT,type MemoryField,type ProjectMemory} from "./studio-project-memory";
const labels:Record<MemoryField,string>={
  architecture:"تصمیمات معماری",constraints:"محدودیت‌های پروژه",evidence:"شواهد و نتایج بررسی",openIssues:"مسائل باز",
};
export function StudioProjectMemory({open,projectId,projectName,onDismiss,t}:{
  open:boolean;
  projectId:string;projectName:string;onDismiss:()=>void;t:(value:string)=>string;
}){
  const dialog=useRef<HTMLDialogElement>(null);
  const pending=useRef(false);
  const [saved,setSaved]=useState<ProjectMemory|null>(null);
  const [notes,setNotes]=useState(emptyNotes);
  const [busy,setBusy]=useState(false);
  const [conflict,setConflict]=useState(false);
  const [error,setError]=useState("");
  const [reload,setReload]=useState(0);
  const [confirm,setConfirm]=useState<"close"|"reload"|null>(null);
  const dirty=saved!==null&&!sameNotes(saved.notes,notes);
  useEffect(()=>{
    const el=dialog.current;
    if(open&&el&&!el.open)el.showModal();
    else if(!open&&el?.open)el.close();
    return ()=>{if(el?.open)el.close();};
  },[open]);
  useEffect(()=>{
    if(!open)return;
    let active=true;setSaved(null);setError("");setConflict(false);
    void invoke<ProjectMemory>("read_studio_project_memory",{projectId}).then(value=>{
      if(!active)return;
      if(!validMemory(value))throw Error("invalid memory");
      setSaved(value);setNotes(value.notes);setConfirm(null);
    }).catch(()=>{if(active)setError("خواندن حافظهٔ پروژه انجام نشد.");});
    return ()=>{active=false;};
  },[open,projectId,reload]);
  async function save(){
    if(!saved||!dirty||conflict||pending.current||!validNotes(notes))return;
    pending.current=true;setBusy(true);setError("");
    try{
      const next=await invoke<number>("save_studio_project_memory",{projectId,revision:saved.revision,notes});
      if(next!==saved.revision+1)throw Error("invalid revision");
      setSaved({revision:next,notes});setConfirm(null);
    }catch(problem){
      const stale=String(problem)==="draft-conflict";
      setConflict(stale);setError(stale?"نسخهٔ جدیدتری از حافظه موجود است؛ متن محلی حفظ شد.":"ذخیرهٔ حافظه انجام نشد؛ متن محلی حفظ شد.");
    }finally{pending.current=false;setBusy(false);}
  }
  function request(action:"close"|"reload"){
    if(pending.current)return;
    if(dirty){setConfirm(action);return;}
    if(action==="close"){
      if(dialog.current?.open)dialog.current.close();
      onDismiss();
    }else setReload(n=>n+1);
  }
  return <dialog ref={dialog} className="studio-workflow-dialog studio-project-memory" aria-labelledby="studio-memory-title"
    onCancel={event=>{event.preventDefault();request("close");}}>
    <header className="studio-workflow-header">
      <div><small><bdi>{projectName}</bdi></small><h2 id="studio-memory-title">{t("حافظهٔ پروژه و ایجنت‌ها")}</h2></div>
      <button type="button" disabled={busy} onClick={()=>request("close")}>{t("بستن حافظه")}</button>
    </header>
    <p className="studio-workflow-notice">{t("یادداشت‌های دستی پروژه، رمزنگاری‌شده روی دستگاه. اطلاعات تأییدنشده‌اند و خودکار به مدل یا حساب دیگری ارسال نمی‌شوند. رمز و کلید دسترسی وارد نکنید.")}</p>
    {error&&<p className="usage-error" role="alert">{t(error)}</p>}
    <div className="studio-memory-toolbar">
      <button type="button" className="primary" disabled={!saved||!dirty||conflict||busy||!!confirm}
        onClick={()=>void save()}>{t("ذخیرهٔ حافظه")}</button>
      <button type="button" disabled={busy||!!confirm} onClick={()=>request("reload")}>{t("بازخوانی حافظه")}</button>
      <span role="status">{saved?<><bdi>v{saved.revision}</bdi> · {t(dirty?"تغییرات ذخیره نشده":"حافظه به‌روز است")}</>:t("در حال خواندن حافظه…")}</span>
    </div>
    {confirm&&<div className="studio-archive-confirm">
      <p>{t("تغییرات ذخیره‌نشده کنار گذاشته شوند؟")}</p>
      <button type="button" onClick={()=>setConfirm(null)}>{t("ادامهٔ ویرایش")}</button>
      <button type="button" onClick={()=>{if(confirm==="close"){if(dialog.current?.open)dialog.current.close();onDismiss();}else{setConfirm(null);setReload(n=>n+1);}}}>
        {t(confirm==="close"?"خروج بدون ذخیره":"کنار گذاشتن تغییرات و بازخوانی")}
      </button>
    </div>}
    {saved&&<fieldset className="studio-memory-fields" disabled={busy||!!confirm}>
      {MEMORY_FIELDS.map(key=><label key={key}>
        <span>{t(labels[key])}</span>
        <textarea data-memory-field={key} dir="auto" rows={5} maxLength={MEMORY_FIELD_LIMIT} value={notes[key]}
          onChange={event=>setNotes(previous=>({...previous,[key]:event.target.value}))}/>
        <small><bdi>{notes[key].length} / {MEMORY_FIELD_LIMIT}</bdi></small>
      </label>)}
    </fieldset>}
    <p className="hint">{t("برای پاک کردن یادداشت‌ها، متن را خالی و ذخیره کنید؛ شماره نسخه حفظ می‌شود.")}</p>
  </dialog>;
}
