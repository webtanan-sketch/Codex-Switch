import {useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {Profile} from "@codex-manager/shared-types";
import {StudioProjects} from "./StudioProjects";
import type {Language} from "./i18n";

const resultMessages = {
  ready: "اتصال به Codex و خواندن فهرست نشست‌های آزمایشی تأیید شد.",
  busy: "یک بررسی اتصال در جریان است. کمی بعد دوباره امتحان کنید.",
  missing: "فایل اجرایی Codex پیدا نشد. مسیر آن را در تنظیمات بررسی کنید.",
  settings: "تنظیمات Codex خوانده نشد. بخش بازیابی را بررسی کنید.",
  unsupported: "این نسخهٔ Codex از بررسی فهرست نشست‌ها پشتیبانی نمی‌کند.",
  timeout: "Codex در زمان تعیین‌شده پاسخ نداد. دوباره امتحان کنید.",
  connection: "ارتباط با App Server برقرار نشد. مسیر و نسخهٔ Codex را بررسی کنید.",
};

export function StudioWorkspace({language, profiles, t}: {
  language: Language; profiles: readonly Profile[]; t: (value: string) => string;
}) {
  const [checking, setChecking] = useState(false);
  const [result, setResult] = useState("");

  async function checkRuntime() {
    setChecking(true);
    setResult("");
    try {
      await invoke("check_studio_runtime");
      setResult(resultMessages.ready);
    } catch (error) {
      const code = String(error);
      setResult(Object.hasOwn(resultMessages, code)
        ? resultMessages[code as keyof typeof resultMessages]
        : resultMessages.connection);
    } finally {
      setChecking(false);
    }
  }

  return <>
  <StudioProjects language={language} profiles={profiles} t={t}/>
  <details className="studio-runtime-check">
    <summary>{t("سازگاری Codex")}</summary>
    <div className="studio-runtime-check-content">
      <p>{t("این بررسی App Server را در یک پوشهٔ موقت باز می‌کند و فهرست نشست‌های همان پوشه را می‌خواند.")}</p>
      <button className="primary" type="button" disabled={checking} onClick={() => void checkRuntime()}>
        {t("بررسی اتصال Codex")}
      </button>
      <div role="status">
        {checking ? <p>{t("در حال بررسی اتصال…")}</p> : result && <p>{t(result)}</p>}
      </div>
    </div>
  </details>
  </>;
}
