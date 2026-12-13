import {useEffect, useRef, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioDeferredDraft} from "@codex-manager/shared-types";

export function StudioDeferredQueue({projectId,profileId,refresh,disabled,onOpen,t}: {
  projectId:string; profileId:string; refresh:number; disabled:boolean;
  onOpen:(thread:string|null)=>void; t:(message:string)=>string;
}) {
  const [open,setOpen]=useState(false);
  const [items,setItems]=useState<StudioDeferredDraft[]|null>(null);
  const [error,setError]=useState(false);
  const [mutating,setMutating]=useState(false);
  const [reload,setReload]=useState(0);
  const mutation=useRef(false);
  const scope={projectId,profileId};

  useEffect(()=>{
    if (!open || mutating) return;
    let disposed=false;
    let timer: ReturnType<typeof setTimeout>;
    async function read() {
      try {
        const result=await invoke<StudioDeferredDraft[]>("list_studio_deferred_drafts",{projectId,profileId});
        if (!disposed) {setItems(result);setError(false);}
      } catch {
        if (!disposed) {setItems(null);setError(true);}
      }
      if (!disposed) timer=setTimeout(()=>void read(),2000);
    }
    void read();
    return ()=>{disposed=true;clearTimeout(timer);};
  },[open,projectId,profileId,refresh,reload,mutating]);

  async function remove(id:string) {
    if (disabled || mutation.current) return;
    mutation.current=true;
    setMutating(true);
    setError(false);
    try {
      await invoke<boolean>("cancel_studio_deferred_draft",{...scope,id});
      setItems(current=>current?.filter(item=>item.id!==id)??null);
    } catch {setError(true);}
    finally {
      mutation.current=false;
      setMutating(false);
      setReload(value=>value+1);
    }
  }

  return <details className="studio-deferred-queue" onToggle={event=>setOpen(event.currentTarget.open)}>
    <summary>{t("صف پیش‌نویس‌ها")}</summary>
    {open && <>
      <p className="hint">{t("صف فقط برای بررسی است. ارسال خودکار انجام نمی‌شود.")}</p>
      {error && <p className="usage-error" role="status">{t("خواندن یا تغییر صف انجام نشد.")}</p>}
      <button type="button" disabled={mutating} onClick={()=>setReload(value=>value+1)}>{t("به‌روزرسانی")}</button>
      {items===null ? !error && <p className="hint" role="status">{t("در حال خواندن صف…")}</p>
        : items.length===0 ? <p className="hint">{t("صف پیش‌نویس خالی است.")}</p>
        : <ul>{items.map(item=>{
          const blocked=!item.unchangedTextOnly || item.scopeHasUnfinishedTurn || item.threadHasUnresolvedSteering;
          return <li key={item.id} data-blocked={blocked}>
            <bdi>{item.threadId ?? t("گفت‌وگوی تازه")}</bdi>
            <small>#{item.id} · rev {item.draftRevision}</small>
            {!item.unchangedTextOnly && <small>{t("پیش‌نویس تغییر کرده است")}</small>}
            {item.scopeHasUnfinishedTurn && <small>{t("اجرای ناتمام در محیط")}</small>}
            {item.threadHasUnresolvedSteering && <small>{t("دستور تکمیلی نیازمند بررسی")}</small>}
            {!blocked && <small>{t("آمادهٔ بررسی دستی")}</small>}
            <div className="studio-queue-actions">
              <button type="button" disabled={disabled||mutating} onClick={()=>onOpen(item.threadId)}>{t("باز کردن پیش‌نویس")}</button>
              <button type="button" disabled={disabled||mutating} onClick={()=>void remove(item.id)}>{t("حذف از صف")}</button>
            </div>
          </li>;
        })}</ul>}
    </>}
  </details>;
}
