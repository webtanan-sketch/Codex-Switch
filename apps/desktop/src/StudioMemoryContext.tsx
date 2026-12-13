import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {MEMORY_FIELDS,validMemory,type MemoryField,type ProjectMemory} from "./studio-project-memory";
import {recommendMemoryFields,sameMemory,selectMemory,type MemorySelection} from "./studio-memory-context";
const labels:Record<MemoryField,string>={
  architecture:"تصمیمات معماری",constraints:"محدودیت‌های پروژه",evidence:"شواهد و نتایج بررسی",openIssues:"مسائل باز",
};
export function StudioMemoryContext({projectId,revision,taskId,role,disabled,onApply,t}:{
  projectId:string;revision:number;taskId:string;role:string;disabled:boolean;
  onApply:(value:MemorySelection|null)=>void;t:(value:string)=>string;
}){
  const [memory,setMemory]=useState<ProjectMemory|null>(null);
  const [fields,setFields]=useState<MemoryField[]>([]);
  const [applied,setApplied]=useState(false);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState("");
  const live=useRef(false);
  const pending=useRef(false);
  useEffect(()=>{live.current=true;return ()=>{live.current=false;};},[]);
  function clearApplied(){setApplied(false);onApply(null);}
  async function read(apply:boolean){
    if(disabled||pending.current||(apply&&(!memory||!fields.length)))return;
    pending.current=true;setBusy(true);setError("");clearApplied();
    if(!apply){setMemory(null);setFields([]);}
    try{
      const fresh=await invoke<ProjectMemory>("read_studio_project_memory",{projectId});
      if(!live.current)return;
      if(!validMemory(fresh))throw Error("invalid memory");
      if(!apply){setMemory(fresh);return;}
      if(!memory||!sameMemory(memory,fresh)){
        setMemory(fresh);setFields([]);setError("حافظه تغییر کرده است؛ یادداشت‌های جدید را دوباره بررسی کنید.");return;
      }
      const selection=selectMemory(projectId,revision,taskId,fresh,fields);
      if(!selection)throw Error("invalid selection");
      onApply(selection);setApplied(true);
    }catch{
      if(live.current)setError("خواندن حافظهٔ پروژه انجام نشد.");
    }finally{
      pending.current=false;if(live.current)setBusy(false);
    }
  }
  const recommended=memory?recommendMemoryFields(role,memory):[];
  const available=memory?MEMORY_FIELDS.filter(key=>!!memory.notes[key].trim()):[];
  return <section className="studio-memory-context" aria-label={t("انتخاب حافظه برای وظیفه")}>
    <strong>{t("انتخاب حافظه برای وظیفه")}</strong>
    <p className="hint">{t("پیشنهادها بر اساس نقش هستند؛ هیچ یادداشتی بدون انتخاب و بررسی شما وارد دستور نمی‌شود. یادداشت‌ها ممکن است قدیمی یا تأییدنشده باشند.")}</p>
    <button type="button" disabled={disabled||busy} onClick={()=>void read(false)}>{t(memory?"بازخوانی حافظه":"خواندن حافظه برای این وظیفه")}</button>
    {busy&&<p role="status" className="hint">{t("در حال خواندن حافظه…")}</p>}
    {error&&<p role="alert" className="usage-error">{t(error)}</p>}
    {memory&&<>
      <small><bdi>Memory v{memory.revision}</bdi></small>
      {!available.length?<p className="hint">{t("یادداشت ذخیره‌شده‌ای موجود نیست.")}</p>:
        <fieldset disabled={disabled||busy} className="studio-memory-context-fields">
          {available.map(key=><label key={key}>
            <span><input type="checkbox" data-context-memory-field={key} checked={fields.includes(key)} onChange={event=>{
              clearApplied();setFields(previous=>event.target.checked?[...previous,key]:previous.filter(field=>field!==key));}}/>
              {t(labels[key])} {recommended.includes(key)&&<small>· {t("پیشنهاد برای نقش")}</small>}</span>
            <pre dir="auto">{memory.notes[key]}</pre>
          </label>)}
          <button type="button" disabled={!fields.length} onClick={()=>void read(true)}>{t("افزودن یادداشت‌های منتخب به دستور")}</button>
          {applied&&<button type="button" onClick={()=>{clearApplied();setFields([]);}}>{t("حذف حافظه از دستور")}</button>}
          {applied&&<p className="hint" role="status">{t("یادداشت‌های منتخب در پیش‌نمایش دستور قرار گرفتند؛ هنوز ارسال نشده‌اند.")}</p>}
        </fieldset>}
    </>}
  </section>;
}
