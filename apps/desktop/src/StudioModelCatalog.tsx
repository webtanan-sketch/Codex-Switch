import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioModelCatalog as Catalog, StudioModelChoice} from "@codex-manager/shared-types";

export function StudioModelCatalog({projectId,profileId,disabled,choice,onChange,t}:{
  projectId:string;profileId:string;disabled:boolean;choice:StudioModelChoice|null;
  onChange:(value:StudioModelChoice|null)=>void;t:(value:string)=>string;
}) {
  const [catalog,setCatalog]=useState<Catalog|null>(null);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState(false);
  const generation=useRef(0);
  useEffect(()=>{
    generation.current++;
    setCatalog(null);setBusy(false);setError(false);
    onChange(null);
    return ()=>{generation.current++;};
  },[projectId,profileId]);
  async function load() {
    if (busy||disabled) return;
    const request=++generation.current;
    setBusy(true);setError(false);setCatalog(null);onChange(null);
    try {
      const result=await invoke<Catalog>("list_studio_models",{projectId,profileId});
      if (generation.current===request) setCatalog(result);
    } catch {
      if (generation.current===request) setError(true);
    } finally {
      if (generation.current===request) setBusy(false);
    }
  }
  const selected=catalog?.models.find(model=>model.model===choice?.model);
  return <section className="studio-model-catalog" aria-label={t("مدل‌ها و سطح استدلال")}>
    <strong>{t("مدل‌ها و سطح استدلال")}</strong>
    <button type="button" disabled={busy||disabled} onClick={()=>void load()}>{t("خواندن مدل‌های Codex")}</button>
    {busy && <p className="hint" role="status">{t("خواندن فهرست مدل‌ها…")}</p>}
    {error && <p className="usage-error" role="status">{t("فهرست مدل‌های این محیط در دسترس نیست.")}</p>}
    {catalog && <>
      {!catalog.complete && <p className="hint">{t("فهرست محدود است؛ ممکن است مدل‌های دیگری وجود داشته باشد.")}</p>}
      {catalog.models.length>0 && <div className="studio-model-controls">
        <label>{t("مدل پیام")}
          <select disabled={disabled||busy} value={choice?.model??""} onChange={event=>{
            const model=catalog.models.find(row=>row.model===event.target.value);
            onChange(model?{model:model.model,effort:model.defaultReasoningEffort}:null);
          }}>
            <option value="">{t("پیش‌فرض محیط Codex")}</option>
            {catalog.models.map(model=><option key={model.id} value={model.model}>{model.displayName}</option>)}
          </select>
        </label>
        {selected && choice && <label>{t("سطح استدلال پیام")}
          <select disabled={disabled||busy} value={choice.effort} onChange={event=>onChange({...choice,effort:event.target.value})}>
            {selected.supportedReasoningEfforts.map(effort=><option key={effort.reasoningEffort} value={effort.reasoningEffort}>{effort.reasoningEffort}</option>)}
          </select>
        </label>}
      </div>}
      {catalog.models.length===0 ? <p className="hint">{t("مدل قابل نمایش گزارش نشده است.")}</p> :
        <ul>{catalog.models.map(model=><li key={model.id}>
          <bdi>{model.displayName}</bdi>
          <small><bdi>{model.model}</bdi>{model.isDefault && <> · {t("پیش‌فرض پیشنهادی")}</>}</small>
          <div className="studio-model-efforts">{model.supportedReasoningEfforts.map(effort=>
            <span key={effort.reasoningEffort} data-default={effort.reasoningEffort===model.defaultReasoningEffort}
              title={effort.description}><bdi>{effort.reasoningEffort}</bdi></span>)}</div>
        </li>)}</ul>}
    </>}
    <p className="hint">{t("انتخاب مدل و استدلال برای پیام جدید است و ممکن است پیش‌فرض همان گفتگو را تغییر دهد. دستور تکمیلی اجرای فعال را تغییر نمی‌دهد.")}</p>
  </section>;
}
