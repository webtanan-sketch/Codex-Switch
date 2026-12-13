import {useCallback, useEffect, useRef, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {Profile, StudioChatSnapshot, StudioProjectThreads, StudioRecoveryIntent, StudioScopeStatus} from "@codex-manager/shared-types";
import {StudioChat} from "./StudioChat";
import {StudioCompatibility} from "./StudioCompatibility";
import {StudioCodexHistory} from "./StudioCodexHistory";
import {StudioIcon} from "./StudioIcon";
import {StudioDeferredQueue} from "./StudioDeferredQueue";
import type {WorkflowTransfer} from "./studio-workflow-transfer";

type Translate = (message: string) => string;
type ConversationView = {key: string; thread: string | null; native: boolean; title?: string};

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
  "turn-intent": "اجرای ناتمام برای این حساب و پروژه پیدا نشد.",
};

function scopeError(error: unknown) {
  const code = String(error);
  return Object.hasOwn(errors, code) ? errors[code] : errors.connection;
}

function recoveryDate(createdAt: number) {
  const date = new Date(createdAt * 1000);
  return Number.isFinite(date.getTime()) ? date : null;
}

export function StudioSessionScope({projectId, profiles, workflowTransfer, onWorkflowImported, t}: {
  projectId: string; profiles: readonly Profile[]; t: Translate;
  workflowTransfer:WorkflowTransfer|null;onWorkflowImported:(value:WorkflowTransfer)=>void;
}) {
  const [selectedId, setSelectedId] = useState("");
  const [bindingLoading, setBindingLoading] = useState(true);
  const [bindingError, setBindingError] = useState("");
  const [selectingProfile, setSelectingProfile] = useState(false);
  const [retryBinding, setRetryBinding] = useState(0);
  const available = profiles.filter(profile => !profile.disabled);
  const profile = available.find(item => item.id === selectedId);

  useEffect(() => {
    let active = true;
    setBindingLoading(true);
    setBindingError("");
    void invoke<string | null>("read_studio_project_profile", {projectId})
      .then(id => { if (active) setSelectedId(id ?? ""); })
      .catch(problem => { if (active) setBindingError(scopeError(problem)); })
      .finally(() => { if (active) setBindingLoading(false); });
    return () => { active = false; };
  }, [projectId, retryBinding]);

  async function chooseProfile(id: string) {
    if (bindingLoading || selectingProfile || !available.some(item => item.id === id)) return;
    setSelectingProfile(true);
    setBindingError("");
    try {
      // False means explicit first-time authorization is still required.
      // Never infer consent from an available profile or from its quota.
      await invoke<boolean>("remember_studio_project_profile", {projectId, profileId:id});
      setSelectedId(id);
    } catch (problem) {
      setBindingError(scopeError(problem));
    } finally {
      setSelectingProfile(false);
    }
  }

  return <section className="studio-session-scope" aria-label={t("نشست‌های Codex")}>
    {bindingError && <p className="usage-error" role="status">{t(bindingError)}{" "}
      <button type="button" disabled={bindingLoading || selectingProfile}
        onClick={() => setRetryBinding(value => value + 1)}>{t("به‌روزرسانی")}</button></p>}
    {bindingLoading ? <p role="status">{t("در حال بررسی نشست‌ها…")}</p> :
    profile ? <StudioProjectSessions key={profile.id} projectId={projectId} profileId={profile.id}
      profiles={available} selectedId={selectedId} selectingProfile={selectingProfile}
      workflowTransfer={workflowTransfer} onWorkflowImported={onWorkflowImported}
      onSelectProfile={id => void chooseProfile(id)} t={t}/> :
      <div className="studio-session-layout">
        <div className="studio-thread-sidebar">
          <h3>{t("گفت‌وگوها")}</h3>
          <label className="studio-account-select">
            {t("حساب Studio")}
            <select value="" disabled={available.length === 0 || selectingProfile} onChange={event => void chooseProfile(event.target.value)}>
              <option value="">{t("انتخاب حساب")}</option>
              {available.map(item => <option key={item.id} value={item.id} dir="auto">{item.name}</option>)}
            </select>
          </label>
          {selectedId && !profile && <p className="usage-error" role="status">{t("حساب انتخاب‌شده در دسترس نیست.")}</p>}
          {available.length === 0 && <p className="hint">{t("ابتدا یک حساب فعال در بخش حساب‌ها اضافه کنید.")}</p>}
        </div>
        <section className="studio-workspace-empty">
          <h2>{t(available.length === 0 ? "برای شروع یک حساب Codex اضافه کن" : "یک حساب را برای این پروژه انتخاب کن")}</h2>
          <p>{t("گفت‌وگوها در همین پروژه و با حساب انتخاب‌شده باز می‌شوند.")}</p>
        </section>
      </div>}
  </section>;
}

function StudioProjectSessions({projectId, profileId, profiles, selectedId, selectingProfile, onSelectProfile, workflowTransfer, onWorkflowImported, t}: {
  projectId: string; profileId: string; profiles: readonly Profile[]; selectedId: string; selectingProfile: boolean;
  onSelectProfile: (id: string) => void; t: Translate;
  workflowTransfer:WorkflowTransfer|null;onWorkflowImported:(value:WorkflowTransfer)=>void;
}) {
  const [status, setStatus] = useState<StudioScopeStatus>();
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [catalog, setCatalog] = useState<StudioProjectThreads>();
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogError, setCatalogError] = useState("");
  const catalogRequest = useRef(0);
  const [catalogQuery, setCatalogQuery] = useState("");
  const [threadQuery, setThreadQuery] = useState("");
  const [recoveries, setRecoveries] = useState<StudioRecoveryIntent[]>([]);
  const [recoveryLoading, setRecoveryLoading] = useState(false);
  const [recoveryError, setRecoveryError] = useState("");
  const [reviewingRecovery, setReviewingRecovery] = useState<string | null>(null);
  const [recoveryRefresh, setRecoveryRefresh] = useState(0);
  const viewCounter = useRef(0);
  const conversationTabRefs = useRef(new Map<string, HTMLButtonElement>());
  const [views, setViews] = useState<ConversationView[]>([{key:"studio:new:0",thread:null,native:false}]);
  const [selectedViewKey, setSelectedViewKey] = useState("studio:new:0");
  const selectedView = views.find(item => item.key === selectedViewKey) ?? views[0];
  const [activeRun, setActiveRun] = useState<{viewKey:string; id:string | null; thread:string | null} | null>(null);
  const [runLookup, setRunLookup] = useState<"pending" | "ready" | "failed">("pending");
  const [runLookupError, setRunLookupError] = useState("");
  const [runLookupRetry, setRunLookupRetry] = useState(0);
  const [localChatBusy, setLocalChatBusy] = useState(false);
  const chatBusy = localChatBusy || Boolean(activeRun);
  const [configurationBusy, setConfigurationBusy] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [queueRefresh, setQueueRefresh] = useState(0);
  const onDeferred = useCallback(() => setQueueRefresh(value => value + 1), []);

  const onChatBusyChange = useCallback((busyNow: boolean, running: boolean, id: string | null, thread: string | null) => {
    if (running) {
      setLocalChatBusy(false);
      setActiveRun(current => current?.viewKey === selectedView.key && current.id === id && current.thread === thread
        ? current : {viewKey:selectedView.key,id,thread});
    } else if (busyNow) {
      setLocalChatBusy(true);
    } else {
      setLocalChatBusy(false);
      setActiveRun(current => current?.viewKey === selectedView.key ? null : current);
    }
    if (thread && thread !== selectedView.thread) {
      setViews(current => current.map(item => item.key === selectedView.key ? {...item,thread} : item));
    }
  }, [selectedView.key, selectedView.thread]);

  function showConversation(thread: string | null, native = false, title?: string) {
    // A project/profile has one persisted unsent draft target. Reuse its
    // existing view instead of creating multiple tabs that edit the same draft.
    const existing = views.find(item => item.thread === thread && item.native === native);
    const view = existing ?? {
      key: thread ? `${native ? "codex" : "studio"}:${thread}` : `studio:new:${++viewCounter.current}`,
      thread,
      native,
      title: title?.trim() || undefined,
    };
    if (!existing) setViews(current => [...current, view]);
    else if (title?.trim() && !existing.title) {
      setViews(current => current.map(item => item.key === existing.key ? {...item, title: title.trim()} : item));
    }
    setSelectedViewKey(view.key);
  }

  function closeConversation(key: string) {
    if (activeRun?.viewKey === key || (chatBusy && selectedView.key === key)) return;
    const index = views.findIndex(item => item.key === key);
    const remaining = views.filter(item => item.key !== key);
    if (remaining.length === 0) {
      const fresh = {key:`studio:new:${++viewCounter.current}`,thread:null,native:false};
      setViews([fresh]);
      setSelectedViewKey(fresh.key);
      return;
    }
    setViews(remaining);
    if (selectedViewKey === key) setSelectedViewKey(remaining[Math.min(index, remaining.length - 1)].key);
  }

  // View lifetime is independent of the worker. Before creating a new
  // composer on a reopened scope, attach only to its existing active run.
  useEffect(() => {
    if (status !== "ready") {
      setRunLookup("pending");
      return;
    }
    let disposed = false;
    setRunLookup("pending");
    setRunLookupError("");
    void invoke<StudioChatSnapshot | null>("read_studio_chat", {
      projectId, profileId, threadId:null, knownId:null, knownRevision:null,
    }).then(value => {
      if (disposed) return;
      if (value && ["starting","running","stopping"].includes(value.state)) {
        const key = value.threadId ? `studio:${value.threadId}` : "studio:new:0";
        setViews(current => current.some(view => view.key === key)
          ? current : [...current, {key,thread:value.threadId,native:false}]);
        setSelectedViewKey(key);
        setActiveRun({viewKey:key,id:value.id,thread:value.threadId});
      }
      setRunLookup("ready");
    }).catch(problem => {
      if (disposed) return;
      setRunLookupError(scopeError(problem));
      setRunLookup("failed");
    });
    return () => { disposed = true; };
  }, [status, projectId, profileId, runLookupRetry]);

  useEffect(() => {
    if (!activeRun?.id) return;
    let active = true;
    const poll = async () => {
      try {
        const snapshot = await invoke<{state:string} | null>("read_studio_chat", {
          projectId, profileId, threadId:null, knownId:activeRun.id, knownRevision:null,
        });
        if (active && snapshot && !["starting","running","stopping"].includes(snapshot.state)) setActiveRun(null);
      } catch { /* The selected chat reports its own error when opened. */ }
    };
    const timer = setInterval(() => void poll(), 1200);
    return () => { active = false; clearInterval(timer); };
  }, [activeRun?.id, projectId, profileId]);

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

  useEffect(() => {
    if (status !== "ready") {
      setRecoveries([]);
      setRecoveryError("");
      setRecoveryLoading(false);
      return;
    }
    let active = true;
    setRecoveryLoading(true);
    setRecoveryError("");
    void invoke<StudioRecoveryIntent[]>("list_studio_recoveries", {projectId, profileId})
      .then(items => { if (active) setRecoveries(items); })
      .catch(problem => { if (active) setRecoveryError(scopeError(problem)); })
      .finally(() => { if (active) setRecoveryLoading(false); });
    return () => { active = false; };
  }, [projectId, profileId, status, recoveryRefresh]);

  useEffect(() => {
    function switchConversation(event: KeyboardEvent) {
      if (!event.ctrlKey || event.altKey || event.metaKey || event.shiftKey || event.isComposing || event.repeat) return;
      if (event.key !== "PageUp" && event.key !== "PageDown") return;
      const target = event.target;
      if (target instanceof HTMLElement && (target.isContentEditable || target.closest("input, textarea, select, [contenteditable=\"true\"]"))) return;
      if (busy || configurationBusy) return;
      const availableViews = views.filter(item => !activeRun || !item.native);
      if (availableViews.length < 2) return;
      const currentIndex = availableViews.findIndex(item => item.key === selectedViewKey);
      if (currentIndex < 0) return;
      const step = event.key === "PageUp" ? -1 : 1;
      const next = availableViews[(currentIndex + step + availableViews.length) % availableViews.length];
      if (!next) return;
      event.preventDefault();
      setSelectedViewKey(next.key);
      requestAnimationFrame(() => conversationTabRefs.current.get(next.key)?.focus());
    }
    document.addEventListener("keydown", switchConversation);
    return () => document.removeEventListener("keydown", switchConversation);
  }, [activeRun, busy, configurationBusy, selectedViewKey, views]);

  async function load(command: "studio_scope_status" | "authorize_studio_scope" | "begin_studio_login", renew = false) {
    setBusy(true);
    setError("");
    ++catalogRequest.current;
    setCatalogLoading(false);
    setCatalogError("");
    setCatalog(undefined);
    setRunLookup("pending");
    setStatus(undefined);
    try {
      const args = {projectId, profileId};
      setStatus(await invoke<StudioScopeStatus>(command, command === "begin_studio_login" ? {...args, renew} : args));
    } catch (problem) {
      setError(scopeError(problem));
    } finally {
      setBusy(false);
    }
  }

  const loadThreads = useCallback(async (cursor: string | null, query: string) => {
    const request = ++catalogRequest.current;
    setCatalogLoading(true);
    setCatalogError("");
    try {
      const page = await invoke<StudioProjectThreads>("list_studio_threads", {
        projectId, profileId, cursor, searchTerm: query.trim() || null,
      });
      if (request !== catalogRequest.current) return;
      setCatalog(current => cursor && current
        ? {...page, threads: [...current.threads, ...page.threads.filter(item => !current.threads.some(old => old.id === item.id))]}
        : page);
      setCatalogQuery(query.trim());
    } catch (problem) {
      if (request === catalogRequest.current) setCatalogError(scopeError(problem));
    } finally {
      if (request === catalogRequest.current) setCatalogLoading(false);
    }
  }, [projectId, profileId]);

  // A ready authorized project loads its own existing conversations once.
  // Never start a turn, authorize an account, or select an identity here.
  const catalogInitialized = useRef(false);
  useEffect(() => {
    if (status !== "ready") {
      catalogInitialized.current = false;
      ++catalogRequest.current;
      setCatalogLoading(false);
      setCatalog(undefined);
      setCatalogError("");
      return;
    }
    // A native read process must not compete with an active scope runtime.
    if (runLookup === "ready" && !activeRun && !catalogInitialized.current) {
      catalogInitialized.current = true;
      void loadThreads(null, "");
    }
  }, [status, runLookup, activeRun, loadThreads]);
  useEffect(() => () => { ++catalogRequest.current; }, []);

  async function markRecoveryReviewed(intentId: string) {
    setReviewingRecovery(intentId);
    setRecoveryError("");
    try {
      await invoke("mark_studio_recovery_reviewed", {projectId, profileId, intentId});
      setRecoveryRefresh(value => value + 1);
    } catch (problem) {
      setRecoveryError(scopeError(problem));
    } finally {
      setReviewingRecovery(null);
    }
  }

  const mayLogin = status === "signed-out" || status === "identity-mismatch" || status === "invalid-credentials";
  const statusText = busy ? t("در حال بررسی نشست‌ها…") : error ? t(error) : status ? t(notices[status]) : "";
  const openStudioThreads = new Set(views.filter(view => !view.native && view.thread).map(view => view.thread));
  const unopenedThreads = catalog?.threads.filter(thread => !openStudioThreads.has(thread.id)) ?? [];
  function viewLabel(view: ConversationView) {
    const catalogTitle = !view.native && view.thread
      ? catalog?.threads.find(thread => thread.id === view.thread)?.name?.trim() : undefined;
    return view.title || catalogTitle || (view.thread ? t("گفت‌وگوی ذخیره‌شده") : t("گفت‌وگوی تازه"));
  }
  const selectedLabel = viewLabel(selectedView);
  const selectedType = t(selectedView.native ? "گفت‌وگوی Codex" : "گفت‌وگوی Studio");
  const compact = sidebarCollapsed && status === "ready" && runLookup === "ready";
  return <div className={`studio-session-layout${compact ? " is-sidebar-collapsed" : ""}`}>
    <aside className="studio-thread-sidebar" id="studio-conversation-sidebar" hidden={compact} aria-labelledby="studio-sessions-title">
      <h3 id="studio-sessions-title">{t("گفت‌وگوها")}</h3>
      <details className="studio-account-settings" open={status !== "ready" || Boolean(error)}>
        <summary>{t("حساب Studio")} · <bdi>{profiles.find(item => item.id === selectedId)?.name}</bdi></summary>
        <label className="studio-account-select">
          {t("حساب Studio")}
          <select value={selectedId} disabled={profiles.length === 0 || busy || chatBusy || catalogLoading || selectingProfile}
            onChange={event => onSelectProfile(event.target.value)}>
            {profiles.map(item => <option key={item.id} value={item.id} dir="auto">{item.name}</option>)}
          </select>
        </label>
        {statusText && <p className={`studio-scope-status ${error ? "is-error" : ""}`} role="status">{statusText}</p>}
      </details>
      {status === "unbound" && <button type="button" disabled={busy}
        onClick={() => void load("authorize_studio_scope")}>{t("تأیید حساب برای پروژه")}</button>}
      {mayLogin && <button className="primary" type="button" disabled={busy}
        onClick={() => void load("begin_studio_login")}>{t("ورود با Codex")}</button>}
      {status !== "ready" && status !== "unbound" && <button type="button" disabled={busy || configurationBusy}
        onClick={() => void load("studio_scope_status")}>{t("بررسی وضعیت ورود")}</button>}
      {status === "ready" && runLookup === "ready" && <>
        <div className="studio-sidebar-actions">
          <button className="primary" type="button" disabled={busy || localChatBusy || configurationBusy}
            onClick={() => showConversation(null)}><StudioIcon name="plus"/>{t("گفت‌وگوی جدید")}</button>
          <button type="button" disabled={busy || chatBusy || configurationBusy || catalogLoading}
            onClick={() => void loadThreads(null, threadQuery)}><StudioIcon name="refresh"/>{t("به‌روزرسانی")}</button>
        </div>
        <form className="studio-thread-search" role="search" onSubmit={event => {
          event.preventDefault();
          if (!catalogLoading && !chatBusy) void loadThreads(null, threadQuery);
        }}>
          <label className="studio-account-select">
            {t("جست‌وجو در عنوان گفتگوها")}
            <input value={threadQuery} maxLength={200} onChange={event => setThreadQuery(event.target.value)} />
          </label>
          <button type="submit" disabled={busy || chatBusy || configurationBusy || catalogLoading}>{t("جست‌وجو")}</button>
        </form>
        <nav className="studio-conversation-nav" aria-label={t("گفت‌وگوهای باز")}>
          <h4>{t("گفت‌وگوهای باز")}</h4>
          <ul>{views.map(view => {
            const label = viewLabel(view);
            const type = t(view.native ? "گفت‌وگوی Codex" : "گفت‌وگوی Studio");
            return <li key={view.key}>
              <div className="studio-open-view">
                <button className="studio-open-view-select" data-conversation-select="true"
                  ref={element => {
                    if (element) conversationTabRefs.current.set(view.key, element);
                    else conversationTabRefs.current.delete(view.key);
                  }} type="button" title={`${type}: ${label}`}
                  aria-label={`${type}: ${label}`} aria-current={selectedView.key === view.key ? "page" : undefined}
                  aria-keyshortcuts="Control+PageUp Control+PageDown"
                  disabled={busy || configurationBusy || (view.native && Boolean(activeRun))}
                  onClick={() => setSelectedViewKey(view.key)}>
                  <span>{type}</span><bdi>{label}</bdi>
                </button>
                <button className="studio-open-view-close" data-close-conversation="true" type="button"
                  aria-label={`${t("بستن گفت‌وگو")} ${label}`}
                  disabled={activeRun?.viewKey === view.key || (chatBusy && selectedView.key === view.key)}
                  onClick={() => closeConversation(view.key)}>×</button>
              </div>
            </li>;
          })}</ul>
        </nav>
        {catalogLoading && <p className="hint" role="status">{t("در حال خواندن گفتگوهای پروژه…")}</p>}
        {catalogError && <p className="usage-error" role="status">{t(catalogError)}</p>}
        {catalog && <section className="studio-catalog" aria-label={t("نشست‌های Codex")}>
          <h4>{t("نشست‌های پروژه")}</h4>
          {unopenedThreads.length > 0 ? <ul className="studio-session-list">
            {unopenedThreads.map(thread => <li key={thread.id}><button type="button" disabled={busy || localChatBusy || configurationBusy}
              aria-current={selectedView.thread === thread.id && !selectedView.native ? "page" : undefined}
              onClick={() => showConversation(thread.id, false, thread.name ?? undefined)}>
              <StudioIcon name="message"/><bdi>{thread.name || t("نشست بدون عنوان")}</bdi>
            </button></li>)}
          </ul> : <p className="hint">{t(catalog.threads.length ? "همهٔ گفتگوهای این فهرست باز هستند." : "نشستی برای این حساب و پروژه پیدا نشد.")}</p>}
          {catalog.nextCursor && <button type="button" disabled={busy || chatBusy || configurationBusy || catalogLoading}
            onClick={() => void loadThreads(catalog.nextCursor, catalogQuery)}>{t("گفتگوهای بیشتر")}</button>}
        </section>}
        {views.length > 1 && <p className="hint studio-shortcut-help">
          {t("میان‌بر جابه‌جایی بین گفت‌وگوها:")} <kbd dir="ltr">Ctrl+PageUp</kbd> / <kbd dir="ltr">Ctrl+PageDown</kbd>
        </p>}
        <StudioDeferredQueue projectId={projectId} profileId={profileId} refresh={queueRefresh}
          disabled={busy || localChatBusy || configurationBusy || catalogLoading}
          onOpen={thread => showConversation(thread)} t={t}/>
        <details className="studio-sidebar-extra">
          <summary>{t("سازگاری و ابزارها")}</summary>
          <StudioCompatibility projectId={projectId} profileId={profileId}
            disabled={busy || chatBusy} onBusyChange={setConfigurationBusy} t={t}/>
        </details>
      </>}
    </aside>
    <section className="studio-chat-main" aria-label={selectedLabel}>
      {status !== "ready" ? <div className="studio-workspace-empty">
        <h2>{t("این پروژه برای گفت‌وگو آماده نیست")}</h2>
        <p>{statusText || t("در حال بررسی نشست‌ها…")}</p>
      </div> : runLookup !== "ready" ? <div className="studio-workspace-empty">
        <h2>{t("در حال بازیابی وضعیت گفتگو…")}</h2>
        {runLookup === "failed" && <>
          <p className="usage-error" role="status">{t(runLookupError)}</p>
          <button type="button" onClick={() => setRunLookupRetry(value => value + 1)}>{t("به‌روزرسانی")}</button>
        </>}
      </div> : <>
        <header className="studio-chat-header">
          <button className="studio-sidebar-toggle" type="button"
            aria-expanded={!compact} aria-controls="studio-conversation-sidebar"
            aria-label={t(compact ? "نمایش نوار گفتگوها" : "جمع کردن نوار گفتگوها")}
            title={t(compact ? "نمایش نوار گفتگوها" : "جمع کردن نوار گفتگوها")}
            onClick={() => setSidebarCollapsed(value => !value)}><StudioIcon name="panel"/></button>
          <div className="studio-chat-heading-text"><small>{selectedType}</small><h2><bdi>{selectedLabel}</bdi></h2></div>
          {selectedView.native && <span className="studio-read-only">{t("فقط‌خواندنی")}</span>}
          {compact && <button className="studio-header-new" type="button" disabled={busy || localChatBusy || configurationBusy}
            onClick={() => showConversation(null)}><StudioIcon name="plus"/>{t("گفت‌وگوی جدید")}</button>}
        </header>
        {status === "ready" && (recoveryLoading || recoveryError || recoveries.length > 0) && <section className="studio-recovery-alert" aria-labelledby="studio-recovery-title">
          <div className="studio-recovery-heading">
            <h4 id="studio-recovery-title">{t("بررسی اجرای ناتمام")}</h4>
            <button type="button" disabled={recoveryLoading || reviewingRecovery !== null}
              onClick={() => setRecoveryRefresh(value => value + 1)}>{t("به‌روزرسانی")}</button>
          </div>
          <p>{t("نتیجهٔ اجرای قبلی ثبت نشده و ممکن است درخواست به Codex رسیده باشد. پیش از ارسال دوباره، گفت‌وگو و تغییرات فایل‌ها را بررسی کنید؛ Studio هیچ کاری را خودکار تکرار نمی‌کند.")}</p>
          {recoveryError && <p className="usage-error" role="status">{t(recoveryError)}</p>}
          {recoveryLoading ? <p role="status">{t("در حال بررسی اجراهای ناتمام…")}</p> : recoveries.length > 0 && <ul className="studio-recovery-list">
            {recoveries.map(item => <li key={item.intentId}>
              <div className="studio-recovery-details">
                <time dateTime={recoveryDate(item.createdAt)?.toISOString()}>
                  {recoveryDate(item.createdAt)?.toLocaleString() ?? t("زمان ثبت نامعتبر است.")}
                </time>
                <span>{item.nativeThreadId
                  ? t("شناسهٔ گفت‌وگو ثبت شده است.")
                  : t("شناسهٔ گفت‌وگو ثبت نشده؛ فهرست نشست‌های Codex و تغییرات فایل‌ها را بررسی کنید.")}</span>
              </div>
              <div className="studio-project-tabs">
                {item.nativeThreadId && <button type="button" disabled={reviewingRecovery !== null}
                  onClick={() => showConversation(item.nativeThreadId!, false, t("اجرای ناتمام"))}>{t("باز کردن گفت‌وگو برای بررسی")}</button>}
                <button type="button" disabled={reviewingRecovery !== null}
                  onClick={() => void markRecoveryReviewed(item.intentId)}>
                  {reviewingRecovery === item.intentId ? t("در حال ثبت بررسی…") : t("بررسی شد؛ پاک‌کردن هشدار")}
                </button>
              </div>
            </li>)}
          </ul>}
        </section>}
        {activeRun && activeRun.viewKey !== selectedView.key && <p className="studio-active-run" role="status">
          {t("پاسخ در گفت‌وگوی دیگری در حال اجراست.")} <button type="button"
            onClick={() => setSelectedViewKey(activeRun.viewKey)}>{t("بازگشت به گفت‌وگوی در حال اجرا")}</button>
        </p>}
        <StudioCodexHistory projectId={projectId} profileId={profileId} disabled={chatBusy}
          activeThread={selectedView.native ? selectedView.thread : null}
          onOpenThread={(thread, title) => showConversation(thread, true, title)} t={t}/>
        {!selectedView.native && (
          <StudioChat key={selectedView.key} projectId={projectId} profileId={profileId}
            selectedThread={selectedView.thread} disabled={configurationBusy || catalogLoading || Boolean(activeRun && activeRun.viewKey !== selectedView.key)}
            workflowTransfer={workflowTransfer} onWorkflowImported={onWorkflowImported}
            workflowDestination={profiles.find(profile=>profile.id===profileId)?.name??profileId}
            onBusyChange={onChatBusyChange} onDeferred={onDeferred} restoreActiveRun={activeRun?.viewKey === selectedView.key}
            restoreRunId={activeRun?.viewKey === selectedView.key ? activeRun.id : null} t={t}
            onRenew={() => { if (!busy && !configurationBusy) void load("begin_studio_login", true); }}/>
        )}
      </>}
    </section>
  </div>;
}
