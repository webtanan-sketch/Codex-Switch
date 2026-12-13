import {useCallback, useEffect, useRef, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {listen} from "@tauri-apps/api/event";
import {english, type Language} from "./i18n";
import type {Settings, Snapshot, UsageAlert} from "@codex-manager/shared-types";
import {UsagePanel} from "./UsagePanel";
import {UsageTable} from "./UsageTable";
import {AutomationSettings} from "./AutomationSettings";
import {StudioWorkspace} from "./StudioWorkspace";
import {version} from "../package.json";

function NavigationIcon({name}: {name: string}) {
 const shared = {width:18,height:18,viewBox:"0 0 24 24",fill:"none",stroke:"currentColor",strokeWidth:1.75,strokeLinecap:"round" as const,strokeLinejoin:"round" as const,"aria-hidden":true as const};
 if (name === "workspace") return <svg {...shared}><path d="M3.5 6.5h6l2 2h9v10h-17z"/><path d="M3.5 9h17"/></svg>;
 if (name === "accounts") return <svg {...shared}><circle cx="9" cy="8" r="3"/><path d="M3.5 19v-1a5.5 5.5 0 0 1 11 0v1zM16 5.5a3 3 0 0 1 0 5.8M17 14a5 5 0 0 1 3.5 4.8V19h-4"/></svg>;
 if (name === "settings") return <svg {...shared}><path d="M12 3.5v2M12 18.5v2M3.5 12h2M18.5 12h2M6 6l1.5 1.5M16.5 16.5 18 18M18 6l-1.5 1.5M7.5 16.5 6 18"/><circle cx="12" cy="12" r="5"/></svg>;
 return <svg {...shared}><path d="M3.5 12a8.5 8.5 0 1 0 2.5-6"/><path d="M3.5 4.5v4h4M12 7v5l3 2"/></svg>;
}

export default function App() {
 useEffect(() => {
    function preventNavigation(event: DragEvent) {
      if (event.dataTransfer?.types?.some(type => type === "Files" || type === "text/uri-list")) event.preventDefault();
    }
    window.addEventListener("dragover", preventNavigation);
    window.addEventListener("drop", preventNavigation);
    return () => {
      window.removeEventListener("dragover", preventNavigation);
      window.removeEventListener("drop", preventNavigation);
    };
 }, []);
 const [language,setLanguage] = useState<Language>(() => localStorage.getItem("ui-language") === "en" ? "en" : "fa");
 const t = useCallback((text: string) => language === "en" ? (english[text] ?? text) : text,[language]);
 const date = (seconds: number) => new Intl.DateTimeFormat(language === "fa" ? "fa-IR" : "en-US",{dateStyle:"medium",timeStyle:"short"}).format(seconds*1000);
 useEffect(() => {document.documentElement.lang=language;document.documentElement.dir=language === "fa" ? "rtl" : "ltr";localStorage.setItem("ui-language",language);},[language]);
  const [data,setData] = useState<Snapshot>();
  const [page,setPage] = useState("studio");
  const [busy,setBusy] = useState(false);
  const [error,setError] = useState("");
  const [notice,setNotice] = useState("");
  const [usageAlert,setUsageAlert] = useState<UsageAlert>();
  const [name,setName] = useState("");
  const [login,setLogin] = useState<string>();
  const [codePath,setCodePath] = useState("");
  const [codexPath,setCodexPath] = useState("");
  const [pendingSwitch,setPendingSwitch] = useState<string>();
  const [expandedUsageProfile,setExpandedUsageProfile] = useState<string>();
  const [profileLogins,setProfileLogins] = useState<Record<string,string>>({});
  const storageConfirm = useRef<HTMLButtonElement>(null);
  useEffect(() => { if (pendingSwitch) storageConfirm.current?.focus(); }, [pendingSwitch]);
  const refresh = useCallback(async () => {
    const result = await invoke<Snapshot>("snapshot"); setData(result);
    setCodePath(result.settings.vscodePath ?? "");
    setCodexPath(result.settings.codexPath ?? "");
  },[]);
  useEffect(() => {
    let disposed = false;
    void refresh().catch(() => setError(t("اتصال به برنامه برقرار نشد. نسخهٔ دسکتاپ را اجرا کنید. Desktop connection unavailable.")));
    const registrations = [listen("profiles-updated", () => { void refresh().catch(() => {}); }), listen<string>("operation-error", e => setError(e.payload)), listen<UsageAlert>("usage-alert", e => setUsageAlert(e.payload))];
    void invoke<{lastAlert: UsageAlert | null}>("read_all_profile_usage").then(result => { if (!disposed && result.lastAlert) setUsageAlert(result.lastAlert); }).catch(() => {});
    void Promise.all(registrations).then(stops => { if (disposed) stops.forEach(stop => stop()); });
    return () => { disposed = true; void Promise.all(registrations).then(stops => stops.forEach(stop => stop())); };
  },[refresh,t]);
  async function run(command: string, args?: Record<string,unknown>, success = t("انجام شد")) {
    setBusy(true); setError(""); setNotice("");
    try { await invoke(command,args); await refresh(); setNotice(success); return true; }
    catch(e) { setError(String(e)); return false; } finally { setBusy(false); }
  }
  async function startLogin() {
    setBusy(true); setError(""); try { setLogin(await invoke<string>("begin_login")); setNotice(t("ورود را در مرورگر تکمیل کنید و سپس ذخیرهٔ حساب را بزنید.")); } catch(e) { setError(String(e)); } finally { setBusy(false); }
  }
  async function startProfileLogin(profileId: string) {
    if (busy || profileLogins[profileId]) return;
    setBusy(true); setError(""); setNotice("");
    try {
      const loginId = await invoke<string>("begin_profile_login", {profileId});
      setProfileLogins(current => ({...current,[profileId]:loginId}));
      setExpandedUsageProfile(profileId);
      setNotice(t("پنجرهٔ ورود مجدد باز شد؛ پس از تکمیل ورود، آن را اینجا تأیید کنید."));
    } catch(e) { setError(String(e)); }
    finally { setBusy(false); }
  }
  async function finishProfileLogin(profileId: string) {
    const loginId = profileLogins[profileId];
    if (!loginId) return;
    if (await run("finish_profile_login", {loginId, profileId}, t("ورود مجدد انجام شد؛ اعتبار حساب به‌روزرسانی شد."))) {
      setProfileLogins(current => { const next={...current}; delete next[profileId]; return next; });
    }
  }
  async function cancelProfileLogin(profileId: string) {
    const loginId = profileLogins[profileId];
    if (!loginId) return;
    if (await run("cancel_profile_login", {loginId}, t("انصراف"))) {
      setProfileLogins(current => { const next={...current}; delete next[profileId]; return next; });
    }
  }
  async function switchAccount(id: string) {
    if (data?.diagnostics.storage !== "file") { setPendingSwitch(id); return; }
    await run("switch_profile",{id},t("حساب تغییر کرد. افزونهٔ همراه VS Code را تازه می‌کند."));
  }
  function openVSCode(id: string) {
    void run("open_vscode", {id}, t("پنجرهٔ VS Code برای این حساب باز شد."));
  }
  async function enableAndSwitch() {
    if (!pendingSwitch) return;
    if (data?.diagnostics.storage !== "file" && !await run("configure_file_storage")) return;
    if (await run("switch_profile",{id:pendingSwitch},t("حساب تغییر کرد. افزونهٔ همراه VS Code را تازه می‌کند."))) setPendingSwitch(undefined);
  }
  async function saveAutomation(settings: Settings, apiKey: string | null, clearKey: boolean) {
    return run("save_settings", {settings, smsApiKey: apiKey, clearSmsKey: clearKey}, t("تنظیمات اعلان ذخیره شد."));
  }
  async function setProfileDisabled(id: string, disabled: boolean) {
    if (await run("set_profile_disabled", {id, disabled}, t(disabled ? "حساب غیرفعال شد." : "حساب دوباره فعال شد."))) {
      if (disabled) setExpandedUsageProfile(current => current === id ? undefined : current);
    }
  }
  const state = data?.state;
  useEffect(() => { if (data && !data.studioV2Enabled && page === "studio") setPage("accounts"); },[data,page]);
  const active = state?.profiles.find(p => p.id === state.activeProfileId);
  const previous = state?.profiles.find(p => p.id === state.previousProfileId);
  const navigation: [string,string,string][] = [];
  if (data?.studioV2Enabled !== false) navigation.push(["studio", "workspace", t("فضای کاری")]);
  navigation.push(["accounts", "accounts", t("حساب‌ها")], ["settings", "settings", t("تنظیمات")], ["recovery", "recovery", t("بازیابی")]);
  return <div className="shell">
    <aside className="app-sidebar"><div className="brand"><span className="brand-icon" aria-hidden="true">⇄</span><div dir="ltr">Codex Switch</div></div>
      <nav className="app-navigation" aria-label={t("منوی اصلی")}>{navigation.map(([id,icon,label]) => <button key={id} aria-current={page === id || (id === "accounts" && page === "add") ? "page" : undefined} onClick={() => setPage(id)}><NavigationIcon name={icon}/><span>{label}</span></button>)}</nav>
      <div className="privacy"><span className="dot"/>{t("ذخیره‌سازی محلی")}<small>{t("رمزگذاری با حساب ویندوز · DPAPI")}</small></div>
    </aside>
    <main className={page === "studio" ? "app-main app-main-studio" : "app-main"} aria-busy={busy}><header><h1>{page === "accounts" || page === "add" ? t("مدیریت حساب‌های Codex") : page === "settings" ? t("تنظیمات و بررسی سیستم") : page === "studio" ? t("فضای کاری") : t("بازیابی حساب‌ها")}</h1><div className="header-controls"><select aria-label="Language / زبان" value={language} onChange={e => setLanguage(e.target.value as Language)}><option value="fa">فارسی</option><option value="en">English</option></select><span className="version" dir="ltr">v{version}</span></div></header>
      {error && <div className="alert error" role="alert"><b>{t("عملیات تکمیل نشد")}</b><span dir="auto">{t(error)}</span></div>}
      {notice && <div className="alert success" role="status">{notice}</div>}
      {usageAlert && <div className="alert error" role="status"><p>{t("سهمیهٔ حساب «{account}» تمام شد. زمان بازنشانی را در جدول مصرف ببینید.").replace("{account}", () => usageAlert.profileName)}</p>{usageAlert.smsStatus !== "disabled" && <p>{t(usageAlert.smsStatus === "sent" ? "پیامک در IPPanel پذیرفته شد." : "ارسال پیامک انجام نشد؛ تنظیمات پیامک را بررسی کنید.")}</p>}{usageAlert.notificationStatus === "failed" && <p>{t("نمایش اعلان ویندوز انجام نشد؛ تنظیمات اعلان ویندوز را بررسی کنید.")}</p>}<button onClick={() => setUsageAlert(undefined)}>{t("بستن اعلان")}</button></div>}
      {pendingSwitch && <section className="alert storage-prompt" aria-label={t("آماده‌سازی تعویض حساب")}>
        <h2>{t("آماده‌سازی تعویض حساب")}</h2>
        <p>{t("حساب مقصد:")} <strong>{state?.profiles.find(profile => profile.id === pendingSwitch)?.name}</strong></p>
        <p>{t("تعویض حساب به ذخیره‌سازی فایل‌محور نیاز دارد. ابتدا از تنظیمات Codex نسخهٔ پشتیبان می‌گیریم، سپس حالت فایل‌محور را فعال و حساب انتخاب‌شده را جایگزین می‌کنیم.")}</p>
        <div className="actions"><button ref={storageConfirm} className="primary" disabled={busy} onClick={() => void enableAndSwitch()}>{t("فعال‌سازی و تعویض حساب")}</button><button disabled={busy} onClick={() => setPendingSwitch(undefined)}>{t("انصراف")}</button></div>
      </section>}
      {data?.diagnostics.recoveryPending && <div className="alert error">{t("یک تعویض ناتمام شناسایی شد. از بخش بازیابی استفاده کنید.")}</div>}
      {page === "accounts" && <>
        <section className="active-banner"><span className="active-symbol" aria-hidden="true">⇄</span><div><small>{t("حساب فعال")}</small><h2><bdi>{active?.name ?? t("هنوز حسابی انتخاب نشده")}</bdi></h2><p>{active ? t("حساب انتخاب‌شده برای محیط اصلی Codex") : t("حساب فعلی را وارد یا حساب جدیدی اضافه کنید.")}</p></div>{active?.identity.plan && <span className="badge" dir="auto">{active.identity.plan}</span>}</section>
        {active?.disabled && <p className="hint">{t("این حساب هنوز در نشست جاری Codex باز است. می‌توانید از فهرست به حساب دیگری بروید.")}</p>}
        {state && state.profiles.length > 0 && <UsageTable state={state} language={language} t={t} busy={busy} onMove={(id,direction) => void run("move_profile",{id,direction},t("اولویت حساب‌ها ذخیره شد."))} onRenew={openVSCode} onRelogin={id => void startProfileLogin(id)}/>}
        <div className="section-title"><h2>{t("حساب‌های ذخیره‌شده")} <span>{state?.profiles.length ?? 0}</span></h2><button className="primary" disabled={busy} onClick={() => { setPage("add"); setName(""); }}>{t("＋ افزودن حساب")}</button></div>
        <div className="grid">{state?.profiles.map((p,i) => <article className={`card ${p.id === state.activeProfileId ? "selected" : ""}`} key={p.id}>
          <div className="card-head"><span className={`avatar color-${i%3}`} aria-hidden="true">{[...p.name][0]}</span><div><h3>{p.name}</h3>{p.identity.email && <span className="email"><bdi>{p.identity.email}</bdi></span>}</div>{p.id === state.activeProfileId && <span className="dot" aria-hidden="true"/>}</div>
          <div className="card-meta"><span dir="auto">{p.identity.plan ?? "ChatGPT"}</span>{p.disabled && <span className="quota-status unknown">{t("غیرفعال در برنامه")}</span>}</div>
          <small className="sync">{t("آخرین همگام‌سازی:")} {date(p.lastSyncedAt)}</small>
          <div className="card-actions">
            <button disabled={busy || p.disabled || p.id === state.activeProfileId} onClick={() => void switchAccount(p.id)}>{p.id === state.activeProfileId ? t("حساب فعال") : t("تعویض حساب")}</button>
            <button disabled={busy || p.disabled} onClick={() => openVSCode(p.id)}>{t("باز کردن VS Code ↗")}</button>
            <button disabled={busy || p.disabled} aria-expanded={!p.disabled && expandedUsageProfile === p.id} onClick={() => setExpandedUsageProfile(current => current === p.id ? undefined : p.id)}>{t(!p.disabled && expandedUsageProfile === p.id ? "بستن مصرف" : "مشاهدهٔ مصرف")}</button>
            <button disabled={busy} onClick={() => void setProfileDisabled(p.id, !p.disabled)}>{t(p.disabled ? "فعال‌سازی دوباره" : "غیرفعال‌کردن حساب")}</button>
          </div>
          {!p.disabled && expandedUsageProfile === p.id && <UsagePanel key={`usage-${p.id}`} profileId={p.id} language={language} t={t} compact onRenew={() => openVSCode(p.id)} onRelogin={() => void startProfileLogin(p.id)}/>}
          {profileLogins[p.id] && <div className="login-state" role="status">
            <p>{t("ورود را در پنجرهٔ بازشده کامل کنید؛ سپس اینجا «تأیید ورود» را بزنید.")}</p>
            <div className="actions">
              <button className="primary" disabled={busy || p.disabled} onClick={() => void finishProfileLogin(p.id)}>{t("تأیید ورود")}</button>
              <button disabled={busy} onClick={() => void cancelProfileLogin(p.id)}>{t("لغو ورود مجدد")}</button>
            </div>
          </div>}
        </article>)}</div>
        {!state?.profiles.length && <section className="empty"><h2>{t("اولین حساب را اضافه کنید")}</h2><p>{t("برای استفاده از حساب فعلی، «وارد کردن حساب فعلی» را انتخاب کنید.")}</p><button disabled={busy} onClick={() => setPage("add")}>{t("شروع کنید ←")}</button></section>}
        <div className="hint">{t("پنجرهٔ مستقل VS Code برای هر حساب با مسیر داده و محیط جدا باز می‌شود.")}</div>
      </>}
      {page === "add" && <section className="panel"><h2>{t("افزودن حساب · Add account")}</h2><p>{t("ورود جدید در مسیر جدا انجام می‌شود؛ حساب اصلی شما حفظ می‌شود.")}</p><label>{t("نام حساب")}<input value={name} maxLength={80} onChange={e => setName(e.target.value)} placeholder={t("مثلاً وب‌تنان یا شخصی")} /></label><div className="actions"><button className="primary" disabled={busy || !name.trim() || Boolean(login)} onClick={() => void startLogin()}>{t("ورود با ChatGPT")}</button><button disabled={busy || !name.trim()} onClick={() => void run("import_current",{name},t("حساب فعلی با موفقیت ذخیره شد."))}>{t("وارد کردن حساب فعلی")}</button></div>{login && <div className="login-state"><p>{t("ورود را در مرورگر/پنجرهٔ Codex تکمیل کنید. سپس:")}</p><button className="primary" disabled={busy || !name.trim()} onClick={() => void run("finish_login",{id:login,name},t("حساب ذخیره شد؛ اکنون می‌توانید آن را انتخاب کنید.")).then(ok => { if(ok) { setLogin(undefined); setPage("accounts"); } })}>{t("ذخیرهٔ حساب")}</button></div>}<button className="text-button" onClick={() => setPage("accounts")}>{t("بازگشت به حساب‌ها")}</button></section>}
      {page === "settings" && <section className="panel"><h2>{t("بررسی سیستم · System check")}</h2><div className="checks">{[["Windows 10/11",data?.diagnostics.windows],["VS Code",Boolean(data?.diagnostics.vscodePath)],["Codex CLI",Boolean(data?.diagnostics.codexPath)],["auth.json",data?.diagnostics.authPresent],["File authentication",data?.diagnostics.storage === "file"],["Local IPC",data?.ipcReady]].map(([label,ok]) => <div key={String(label)}><span className={ok ? "ok" : "warn"}>{ok ? "✓" : "○"}</span><span dir="ltr">{label}</span></div>)}</div><label>{t("مسیر اصلی Codex")}<input dir="ltr" readOnly value={data?.diagnostics.home ?? ""}/></label>{data?.diagnostics.storage !== "file" && <div className="alert"><p>{t("روش ذخیرهٔ اعتبارنامه:")} <b>{data?.diagnostics.storage}</b>{t(". تعویض حساب به حالت فایل نیاز دارد. یک نسخهٔ پشتیبان از تنظیمات ساخته می‌شود؛ سیاست مدیر سازمان ممکن است این تغییر را نپذیرد.")}</p><button disabled={busy} onClick={() => { if(window.confirm(t("ذخیرهٔ فایل‌محور فعال شود؟ سایر تنظیمات Codex حفظ می‌شوند."))) void run("configure_file_storage"); }}>{t("فعال‌سازی ذخیرهٔ فایل‌محور")}</button></div>}<label>{t("مسیر Code.exe")}<input dir="ltr" value={codePath} onChange={e => setCodePath(e.target.value)} placeholder="C:\...\Code.exe"/></label><label>{t("مسیر codex.exe (باینری اصلی)")}<input dir="ltr" value={codexPath} onChange={e => setCodexPath(e.target.value)} placeholder="C:\...\codex.exe"/></label><button className="primary" disabled={busy} onClick={() => void run("save_settings",{settings:{...data?.settings,vscodePath:codePath || null,codexPath:codexPath || null}})}>{t("ذخیرهٔ تنظیمات")}</button>{data?.diagnostics.legacyMaintenancePresent && <p className="hint">{t("پوشهٔ maintenance/v1 مربوط به نگهداری است و برای یافتن حساب‌ها جستجو نمی‌شود.")}</p>}{data?.diagnostics.legacyProfilesPresent && <p className="hint">{t("پروفایل‌های قدیمی پیدا شدند. قالب آن‌ها هنوز تأیید نشده است؛ هر حساب را در ابزار قبلی فعال و سپس حساب فعلی را وارد کنید.")}</p>}</section>}
      {page === "settings" && data && <AutomationSettings key={JSON.stringify(data.settings)} settings={data.settings} busy={busy} t={t} onSave={saveAutomation} onTestSms={() => void run("send_test_sms",undefined,t("پیامک آزمایشی در IPPanel پذیرفته شد."))} onTestNotification={() => void run("test_notification",undefined,t("اعلان آزمایشی ارسال شد."))}/>}
      {page === "recovery" && <section className="panel"><h2>{t("بازیابی امن · Recovery")}</h2><p>{t("فایل احراز هویت Codex با بازنشانی وضعیت برنامه حذف نمی‌شود.")}</p><div className="recovery-actions"><button disabled={busy} onClick={() => void run("open_logs")}>{t("باز کردن پوشهٔ گزارش‌ها")}</button><button disabled={busy || !previous || previous.disabled} onClick={() => void run("restore_previous")}>{t("بازگشت به حساب قبلی")}</button><button disabled={busy} onClick={() => void run("recover")}>{t("بازیابی تراکنش ناتمام")}</button><button disabled={busy} onClick={() => void run("repair")}>{t("ترمیم فایل احراز هویت فعال")}</button><button disabled={busy} onClick={() => setPage("add")}>{t("وارد کردن دوبارهٔ حساب فعلی")}</button><button disabled={busy} onClick={() => { if(window.confirm(t("وضعیت انتخاب حساب بازنشانی شود؟ حساب‌های ذخیره‌شده و ورود Codex حفظ می‌شوند."))) void run("reset_state"); }}>{t("بازنشانی وضعیت برنامه")}</button></div></section>}
      {page === "studio" && data?.studioV2Enabled && <StudioWorkspace language={language} profiles={data.state.profiles} t={t}/>}
      <footer><span className={`dot ${data?.ipcReady ? "" : "offline"}`}/>{data?.ipcReady ? t("ارتباط محلی آماده است") : t("در انتظار ارتباط محلی")}<span dir="ltr">Built by Webtanan · Local by design</span></footer>
    </main>
  </div>;
}
