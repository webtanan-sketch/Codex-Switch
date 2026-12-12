import {useEffect, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {Profile, StudioProjectThreads, StudioScopeStatus} from "@codex-manager/shared-types";
import {StudioChat} from "./StudioChat";
import {StudioCompatibility} from "./StudioCompatibility";

type Translate = (message: string) => string;

const notices: Record<StudioScopeStatus, string> = {
  unbound: "برای دیدن نشست‌ها، این حساب را برای پروژه تأیید کنید.",
  "signed-out": "برای استفاده از این حساب در Studio، یک‌بار در پنجرهٔ رسمی Codex وارد شوید.",
  "signing-in": "ورود را در مرورگر کامل کنید، سپس وضعیت ورود را بررسی کنید.",
  "identity-mismatch": "حساب یا فضای کاریِ واردشده با انتخاب شما مطابقت ندارد. دوباره با همین حساب وارد شوید.",
  "invalid-credentials": "اطلاعات ورود Studio خوانده نشد. دوباره وارد شوید.",
  ready: "حساب انتخاب‌شده برای خواندن نشست‌های این پروژه آماده است.",
};

const errors: Record<string, string> = {
  account: "وضعیت ورود تغییر کرده است. وضعیت را دوباره بررسی کنید.",
  busy: "درخواست دیگری در جریان است. کمی بعد دوباره امتحان کنید.",
  connection: "ارتباط با App Server برقرار نشد. مسیر و نسخهٔ Codex را بررسی کنید.",
  folder: "پوشهٔ محلی در دسترس نیست. یک پوشهٔ دیگر انتخاب کنید.",
  login: "پنجرهٔ ورود Codex باز نشد. دوباره امتحان کنید.",
  "login-busy": "یک ورود Codex در جریان است. ابتدا آن را کامل کنید یا پنجره‌اش را ببندید.",
  missing: "فایل اجرایی Codex پیدا نشد. مسیر آن را در تنظیمات بررسی کنید.",
  moved: "مسیر پروژه تغییر کرده است. پوشه را دوباره انتخاب کنید.",
  profile: "حساب انتخاب‌شده در دسترس نیست.",
  scope: "نشست‌های این حساب و پروژه قابل تأیید نبودند.",
  settings: "تنظیمات Codex خوانده نشد. بخش بازیابی را بررسی کنید.",
  storage: "خواندن یا ذخیرهٔ فهرست پروژه‌ها انجام نشد.",
  timeout: "Codex در زمان تعیین‌شده پاسخ نداد. دوباره امتحان کنید.",
  "turn-busy": "گفت‌وگوی این حساب در جریان است. ابتدا آن را کامل یا متوقف کنید.",
  unsupported: "این نسخهٔ Codex از بررسی فهرست نشست‌ها پشتیبانی نمی‌کند.",
};

function scopeError(error: unknown) {
  const code = String(error);
  return Object.hasOwn(errors, code) ? errors[code] : errors.connection;
}

export function StudioSessionScope({projectId, profiles, t}: {
  projectId: string; profiles: readonly Profile[]; t: Translate;
}) {
  const [selectedId, setSelectedId] = useState("");
  const available = profiles.filter(profile => !profile.disabled);
  const profile = available.find(item => item.id === selectedId);

  return <section className="studio-session-scope" aria-labelledby="studio-sessions-title">
    <h3 id="studio-sessions-title">{t("نشست‌های Codex")}</h3>
    <label className="studio-account-select">
      {t("حساب Studio")}
      <select value={profile?.id ?? ""} disabled={available.length === 0}
        onChange={event => setSelectedId(event.target.value)}>
        <option value="">{t("انتخاب حساب")}</option>
        {available.map(item => <option key={item.id} value={item.id} dir="auto">{item.name}</option>)}
      </select>
    </label>
    {available.length === 0 && <p className="hint">{t("ابتدا یک حساب فعال در بخش حساب‌ها اضافه کنید.")}</p>}
    {profile && <StudioProjectSessions key={profile.id} projectId={projectId} profileId={profile.id} t={t}/>}
  </section>;
}

function StudioProjectSessions({projectId, profileId, t}: {
  projectId: string; profileId: string; t: Translate;
}) {
  const [status, setStatus] = useState<StudioScopeStatus>();
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [catalog, setCatalog] = useState<StudioProjectThreads>();
  const [view, setView] = useState<{thread: string | null | undefined; serial: number}>({thread: undefined, serial: 0});
  const [chatBusy, setChatBusy] = useState(false);
  const [configurationBusy, setConfigurationBusy] = useState(false);

  function showConversation(thread: string | null) {
    setView(current => ({thread, serial: current.serial + 1}));
  }

  useEffect(() => {
    let active = true;
    void invoke<StudioScopeStatus>("studio_scope_status", {projectId, profileId}).then(value => {
      if (active) setStatus(value);
    }).catch(problem => {
      if (active) setError(scopeError(problem));
    }).finally(() => {
      if (active) setBusy(false);
    });
    return () => { active = false; };
  }, [projectId, profileId]);

  async function load(command: "studio_scope_status" | "authorize_studio_scope" | "begin_studio_login" | "list_studio_threads", renew = false) {
    setBusy(true);
    setError("");
    setCatalog(undefined);
    try {
      const args = {projectId, profileId};
      if (command === "list_studio_threads") {
        setCatalog(await invoke<StudioProjectThreads>(command, args));
      } else {
        setStatus(await invoke<StudioScopeStatus>(command, command === "begin_studio_login" ? {...args, renew} : args));
      }
    } catch (problem) {
      setError(scopeError(problem));
    } finally {
      setBusy(false);
    }
  }

  const mayLogin = status === "signed-out" || status === "identity-mismatch" || status === "invalid-credentials";
  return <>
    <div role="status">
      {busy ? <p>{t("در حال بررسی نشست‌ها…")}</p> : error
        ? <p className="usage-error">{t(error)}</p>
        : status && <p>{t(notices[status])}</p>}
    </div>
    <div className="studio-project-tabs">
      {status === "unbound" && <button type="button" disabled={busy}
        onClick={() => void load("authorize_studio_scope")}>{t("تأیید حساب برای پروژه")}</button>}
      {mayLogin && <button type="button" disabled={busy}
        onClick={() => void load("begin_studio_login")}>{t("ورود با Codex")}</button>}
      {status === "ready" && <>
        <button type="button" disabled={busy || chatBusy || configurationBusy}
          onClick={() => void load("list_studio_threads")}>{t("خواندن نشست‌های پروژه")}</button>
        <button type="button" disabled={busy || chatBusy || configurationBusy} onClick={() => showConversation(null)}>{t("گفت‌وگوی جدید")}</button>
      </>}
      {status !== "unbound" && <button type="button" disabled={busy || configurationBusy}
        onClick={() => void load("studio_scope_status")}>{t("بررسی وضعیت ورود")}</button>}
    </div>
    {catalog && <div>
      {catalog.threads.length > 0
        ? <ul className="studio-session-list">
          {catalog.threads.map(thread => <li key={thread.id}><button type="button" disabled={busy || chatBusy || configurationBusy}
            aria-pressed={view.thread === thread.id} onClick={() => showConversation(thread.id)}>
            <bdi>{thread.name || t("نشست بدون عنوان")}</bdi>
          </button></li>)}
        </ul>
        : <p>{t("نشستی برای این حساب و پروژه پیدا نشد.")}</p>}
      {catalog.hasMore && <p className="hint">{t("فقط ۲۰ نشست اول نمایش داده شده‌اند.")}</p>}
    </div>}
    {status === "ready" && <>
      <StudioCompatibility projectId={projectId} profileId={profileId}
        disabled={busy || chatBusy} onBusyChange={setConfigurationBusy} t={t}/>
      <StudioChat key={view.serial} projectId={projectId} profileId={profileId}
        selectedThread={view.thread} disabled={configurationBusy} onBusyChange={setChatBusy} t={t}
        onRenew={() => { if (!busy && !configurationBusy) void load("begin_studio_login", true); }}/>
    </>}
  </>;
}
