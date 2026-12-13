import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioModelCatalog as Catalog, StudioModelChoice} from "@codex-manager/shared-types";
import type {ModelPolicy, Preset} from "./studio-model-policy";

export function StudioModelCatalog({projectId,profileId,disabled,choice,onChange,catalog,onCatalog,busy,onLoading,policy,onPolicy,preset,effective,t}:{
  projectId:string;profileId:string;disabled:boolean;choice:StudioModelChoice|null;
  onChange:(value:StudioModelChoice|null)=>void;catalog:Catalog|null;onCatalog:(value:Catalog|null)=>void;
  busy:boolean;onLoading:(value:boolean)=>void;policy:ModelPolicy;onPolicy:(value:ModelPolicy)=>void;
  preset:Preset|null;effective:StudioModelChoice|null;t:(value:string)=>string;
}) {
  const [error,setError]=useState(false);
  const generation=useRef(0);
  useEffect(()=>{
    generation.current++;
    onCatalog(null);onLoading(false);setError(false);
    onChange(null);onPolicy("manual");
    return ()=>{generation.current++;};
  },[projectId,profileId]);
  async function load() {
    if (busy||disabled) return;
    const request=++generation.current;
    // Keep an explicit model preference through refresh. A changed catalog
    // must not silently revert an explicit selection to the native default.
    onLoading(true);setError(false);onCatalog(null);
    try {
      const result=await invoke<Catalog>("list_studio_models",{projectId,profileId});
      if (generation.current===request) onCatalog(result);
    } catch {
      if (generation.current===request) setError(true);
    } finally {
      if (generation.current===request) onLoading(false);
    }
  }
  const selected=catalog?.models.find(model=>model.model===choice?.model);
  return <section className="studio-model-catalog" aria-label={t("مدل‌ها و سطح استدلال")}>
    <strong>{t("مدل‌ها و سطح استدلال")}</strong>
    <button type="button" disabled={busy||disabled} onClick={()=>void load()}>{t("خواندن مدل‌های Codex")}</button>
    <label className="studio-model-policy">{t("سیاست انتخاب استدلال")}
      <select id="studio-model-policy" disabled={disabled||busy} value={policy} onChange={event=>onPolicy(event.target.value as ModelPolicy)}>
        <option value="manual">{t("انتخاب دستی")}</option>
        <option value="auto">{t("Auto — پیشنهاد محلی بر اساس وظیفه")}</option>
        <option value="eco">Eco</option><option value="balanced">Balanced</option><option value="deep">Deep</option>
      </select>
    </label>
    {preset && <div className="studio-route-preview" role="status">
      <bdi>{preset.toUpperCase()}</bdi>
      {effective ? <span><bdi>{effective.model} · {effective.effort}</bdi></span>
        : <span>{t("مدل یا سطح مناسب پیدا نشد؛ فهرست را بخوانید، مدل را انتخاب کنید یا به حالت دستی برگردید.")}</span>}
    </div>}
    {(choice || policy!=="manual") && <button type="button" disabled={disabled||busy} onClick={()=>{onPolicy("manual");onChange(null);}}>
      {t("بازگشت به پیش‌فرض Codex")}
    </button>}
    <p className="hint">{t("پیشنهاد محلی تقریبی است؛ کاهش مصرف یا کیفیت بالاتر تضمین نمی‌شود. حساب و سقف توکن تغییر نمی‌کند.")}</p>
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
            {choice && !selected && <option value={choice.model}>{choice.model} ({t("مدل موجود نیست")})</option>}
            {catalog.models.map(model=><option key={model.id} value={model.model}>{model.displayName}</option>)}
          </select>
        </label>
        {policy==="manual" && selected && choice && <label>{t("سطح استدلال پیام")}
          <select disabled={disabled||busy} value={choice.effort} onChange={event=>onChange({...choice,effort:event.target.value})}>
            {!selected.supportedReasoningEfforts.some(effort=>effort.reasoningEffort===choice.effort) &&
              <option value={choice.effort}>{choice.effort} ({t("مدل موجود نیست")})</option>}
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
