import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioModelCatalog as Catalog} from "@codex-manager/shared-types";

export function StudioModelCatalog({projectId,profileId,disabled,t}:{
  projectId:string;profileId:string;disabled:boolean;t:(value:string)=>string;
}) {
  const [catalog,setCatalog]=useState<Catalog|null>(null);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState(false);
  const generation=useRef(0);
  useEffect(()=>{
    generation.current++;
    setCatalog(null);setBusy(false);setError(false);
    return ()=>{generation.current++;};
  },[projectId,profileId]);
  async function load() {
    if (busy||disabled) return;
    const request=++generation.current;
    setBusy(true);setError(false);setCatalog(null);
    try {
      const result=await invoke<Catalog>("list_studio_models",{projectId,profileId});
      if (generation.current===request) setCatalog(result);
    } catch {
      if (generation.current===request) setError(true);
    } finally {
      if (generation.current===request) setBusy(false);
    }
  }
  return <section className="studio-model-catalog" aria-label={t("مدل‌ها و سطح استدلال")}>
    <strong>{t("مدل‌ها و سطح استدلال")}</strong>
    <button type="button" disabled={busy||disabled} onClick={()=>void load()}>{t("خواندن مدل‌های Codex")}</button>
    {busy && <p className="hint" role="status">{t("خواندن فهرست مدل‌ها…")}</p>}
    {error && <p className="usage-error" role="status">{t("فهرست مدل‌های این محیط در دسترس نیست.")}</p>}
    {catalog && <>
      {!catalog.complete && <p className="hint">{t("فهرست محدود است؛ ممکن است مدل‌های دیگری وجود داشته باشد.")}</p>}
      {catalog.models.length===0 ? <p className="hint">{t("مدل قابل نمایش گزارش نشده است.")}</p> :
        <ul>{catalog.models.map(model=><li key={model.id}>
          <bdi>{model.displayName}</bdi>
          <small><bdi>{model.model}</bdi>{model.isDefault && <> · {t("پیش‌فرض پیشنهادی")}</>}</small>
          <div className="studio-model-efforts">{model.supportedReasoningEfforts.map(effort=>
            <span key={effort.reasoningEffort} data-default={effort.reasoningEffort===model.defaultReasoningEffort}
              title={effort.description}><bdi>{effort.reasoningEffort}</bdi></span>)}</div>
        </li>)}</ul>}
    </>}
    <p className="hint">{t("فعلاً فقط فهرست قابلیت‌ها نمایش داده می‌شود؛ تنظیمات اجرای پیام تغییر نمی‌کند.")}</p>
  </section>;
}
