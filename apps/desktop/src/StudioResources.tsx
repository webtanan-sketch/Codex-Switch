import {useEffect, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioHostResources} from "@codex-manager/shared-types";

function memory(mib: number | null) {
  return mib === null ? "—" : (mib / 1024).toLocaleString(undefined, {maximumFractionDigits:1}) + " GiB";
}

export function StudioResources({t}: {t:(value:string)=>string}) {
  const [open, setOpen] = useState(false);
  const [sample, setSample] = useState<StudioHostResources | null>(null);
  const [error, setError] = useState(false);
  useEffect(() => {
    if (!open) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    setSample(null);
    setError(false);
    async function read() {
      try {
        const value = await invoke<StudioHostResources>("read_studio_resources");
        if (!disposed) {setSample(value); setError(false);}
      } catch {
        if (!disposed) {setSample(null); setError(true);}
      }
      if (!disposed) timer = setTimeout(() => void read(), 5000);
    }
    void read();
    return () => {disposed = true; clearTimeout(timer);};
  }, [open]);
  return <details className="studio-resources" onToggle={event => setOpen(event.currentTarget.open)}>
    <summary>{t("منابع سیستم")}</summary>
    {error ? <p className="usage-error" role="status">{t("خواندن منابع سیستم ناموفق بود.")}</p>
      : !sample ? <p className="hint" role="status">{t("در حال خواندن منابع سیستم…")}</p>
      : <>
        <dl className="studio-resource-grid">
          <div><dt>{t("پردازش موازی قابل دسترس")}</dt><dd><bdi>{sample.logicalParallelism ?? "—"}</bdi></dd></div>
          <div><dt>{t("حافظهٔ فیزیکی آزاد / کل")}</dt><dd><bdi dir="ltr">{memory(sample.availableMemoryMib)} / {memory(sample.totalMemoryMib)}</bdi></dd></div>
          <div><dt>{t("ظرفیت اشغال‌شدهٔ اجرا")}</dt><dd data-resource="slots"><bdi>{sample.occupiedRunSlots} / {sample.currentDispatchLimit}</bdi></dd></div>
          <div><dt>{t("اتصال‌های App Server تحت مدیریت")}</dt><dd data-resource="connections"><bdi>{sample.managedConnections ?? "—"} / {sample.managedConnectionLimit}</bdi></dd></div>
          <div><dt>{t("برآورد کارگر محلی اضافه")}</dt><dd><bdi>{sample.additionalWorkerHint ?? "—"}</bdi></dd></div>
        </dl>
        <p className="hint">{t("اتصال‌ها شامل خواندن تاریخچه و بررسی تنظیمات نیز هستند؛ ظرفیت اجرای گفتگو جداگانه نمایش داده می‌شود.")}</p>
        <p className="hint">{t("برآورد فقط برای برنامه‌ریزی است: دو گیبی‌بایت ذخیرهٔ سیستم، دو گیبی‌بایت برای هر کارگر و حداکثر چهار کارگر. این عدد محدودیت اجرایی نیست و مصرف CPU را نشان نمی‌دهد.")}</p>
      </>}
  </details>;
}
