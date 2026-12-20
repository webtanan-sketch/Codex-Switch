import {useEffect, useLayoutEffect, useRef, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioChatSnapshot, StudioCommandActivity, StudioMcpStartup, StudioSteerReply, StudioSteeringIntent, StudioSubmissionOptions, StudioThreadHistory} from "@codex-manager/shared-types";
import {StudioDraftComposer, studioDraftError} from "./StudioDraftComposer";
import {StudioTokenHistory, StudioTokenUsage} from "./StudioTokenUsage";
import {StudioTestResults} from "./StudioTestResults";
import {StudioCommandLogs} from "./StudioCommandLogs";
import {StudioMessageBody} from "./StudioMessageBody";
import {isNearConversationEnd} from "./studio-scroll";
import {StudioIcon} from "./StudioIcon";
import {StudioDiffView} from "./StudioDiffView";

const operations = {add: "افزودن", update: "ویرایش", delete: "حذف"};
const commandStates: Record<StudioCommandActivity["state"], string> = {
  inProgress: "در حال اجرا",
  completed: "اجرا کامل شد",
  failed: "اجرا ناموفق بود",
  declined: "درخواست اجرا رد شد",
  interrupted: "اجرا متوقف شد",
  unavailable: "نتیجهٔ اجرا در دسترس نیست",
};
const mcpStates: Record<StudioMcpStartup["state"], string> = {
  starting: "در حال راه‌اندازی",
  ready: "آماده",
  failed: "راه‌اندازی ناموفق",
  cancelled: "راه‌اندازی لغو شد",
};

const states: Record<StudioChatSnapshot["state"], string> = {
  starting: "در حال شروع گفت‌وگو…",
  running: "Codex در حال پاسخ دادن است…",
  stopping: "در حال توقف Codex…",
  completed: "پاسخ کامل شد.",
  interrupted: "پاسخ متوقف شد.",
  failed: "Codex نتوانست پاسخ را کامل کند.",
  quota: "سهمیهٔ این حساب تمام شده و اجرای پیام متوقف شد.",
  "sign-in-required": "ورود این حساب در Studio باید تمدید شود.",
  "review-required": "اتصال قطع شد. نشست ذخیره‌شده را پیش از ارسال دوباره بررسی کنید.",
};

const problems: Record<string, string> = {
  account: "وضعیت ورود تغییر کرده است. وضعیت را دوباره بررسی کنید.",
  busy: "درخواست دیگری در جریان است. کمی بعد دوباره امتحان کنید.",
  checkpoint: "وضعیت گفت‌وگو در فهرست محلی ذخیره نشد.",
  connection: "ارتباط با App Server برقرار نشد. مسیر و نسخهٔ Codex را بررسی کنید.",
  input: "یک پیام کوتاه‌تر وارد کنید.",
  "login-busy": "یک ورود Codex در جریان است. ابتدا آن را کامل کنید یا پنجره‌اش را ببندید.",
  missing: "فایل اجرایی Codex پیدا نشد. مسیر آن را در تنظیمات بررسی کنید.",
  policy: "Codex سطح دسترسی درخواست‌شده را تأیید نکرد. تنظیمات یا سیاست سازمانی را بررسی کنید.",
  profile: "حساب انتخاب‌شده در دسترس نیست.",
  scope: "نشست‌های این حساب و پروژه قابل تأیید نبودند.",
  timeout: "Codex در زمان تعیین‌شده پاسخ نداد. دوباره امتحان کنید.",
  "turn-busy": "Codex در پروژهٔ دیگری مشغول است. آن گفت‌وگو را کامل یا متوقف کنید.",
  "project-conflict": "پوشهٔ این پروژه با محیط اجرای فعال مشترک یا تو‌در‌تو است. ابتدا اجرای قبلی را تمام کنید.",
  "exclusive-access": "اجرای دارای دسترسی نوشتن یا Full Access به ظرفیت اختصاصی نیاز دارد. ابتدا اجرای فعال را تمام کنید.",
  unsupported: "این نسخهٔ Codex از اجرای گفت‌وگو پشتیبانی نمی‌کند.",
  "approval-stale": "این درخواست تأیید دیگر فعال نیست.",
  "skill-unavailable": "مهارت انتخاب‌شده تغییر کرده یا در دسترس نیست. فهرست مهارت‌ها را تازه‌سازی کنید.",
  "skill-consent": "پیش از ارسال، اشتراک‌گذاری مهارت‌های بیرون از پروژه را تأیید کنید.",
  "model-unavailable": "مدل یا سطح استدلال انتخاب‌شده دیگر قابل استفاده نیست. فهرست مدل‌ها را تازه‌سازی کنید.",
  "queue-invalid": "نسخهٔ ثبت‌شده در صف تغییر کرده یا اجرای قبلی نیازمند بررسی است. پیش‌نویس حفظ می‌شود.",
  "workflow-run-conflict": "اجرای وظیفه ثبت نشد؛ طرح، حافظه، پیش‌نیازها یا پیش‌نویس تغییر کرده‌اند، یا این وظیفه قبلاً اجرا شده است. اجرای مجدد خودکار انجام نمی‌شود.",
  "steering-unavailable": "اجرای فعلی آمادهٔ دریافت دستور تکمیلی نیست.",
  "steering-blocked": "ابتدا وضعیت دستور تکمیلی قبلی را در تاریخچه بررسی کنید.",
  "steering-input": "دستور تکمیلی باید متنی و بدون پیوست باشد.",
  "steering-unknown": "نتیجهٔ ارسال دستور تکمیلی نامشخص است؛ تاریخچه را بررسی کنید.",
};

function problemText(error: unknown) {
  const code = String(error);
  return studioDraftError(error) ?? (Object.hasOwn(problems, code) ? problems[code] : problems.connection);
}

export function StudioChat({projectId, profileId, selectedThread, disabled, onBusyChange, onRenew, onDeferred, t, restoreActiveRun, restoreRunId,workflowTransfer,workflowDestination,onWorkflowImported}: {
  projectId: string; profileId: string; selectedThread: string | null | undefined;
  disabled: boolean; restoreActiveRun?: boolean; restoreRunId?: string | null;
  onBusyChange: (busy: boolean, running: boolean, id: string | null, thread: string | null) => void;
  onRenew: () => void; onDeferred: () => void; t: (message: string) => string;
  workflowTransfer:import("./studio-workflow-transfer").WorkflowTransfer|null;workflowDestination:string;
  onWorkflowImported:(value:import("./studio-workflow-transfer").WorkflowTransfer)=>void;
}) {
  const [snapshot, setSnapshot] = useState<StudioChatSnapshot>();
  const [initializing, setInitializing] = useState(selectedThread !== null || restoreActiveRun === true);
  const [busy, setBusy] = useState(false);
  const [composerBusy, setComposerBusy] = useState(false);
  // Deliberately not persisted. A new/remounted conversation is read-only
  // until the user explicitly opts in again. Never inherit a prior run's grant.
  const [fullAccess, setFullAccess] = useState(false);
  const [workspaceWrite, setWorkspaceWrite] = useState(false);
  const [error, setError] = useState("");
  const [history, setHistory] = useState<StudioThreadHistory>();
  const [historyError, setHistoryError] = useState("");
  const [historyBusy, setHistoryBusy] = useState(false);
  const [pageCursor, setPageCursor] = useState<string | null>(null);
  const [acceptedThread, setAcceptedThread] = useState<string>();
  const [acknowledgedTurn, setAcknowledgedTurn] = useState("");
  const cursor = useRef<StudioChatSnapshot | undefined>(undefined);
  const initialRun = useRef(restoreRunId ?? null);
  const stopButton = useRef<HTMLButtonElement>(null);
  const scrollViewport = useRef<HTMLDivElement>(null);
  const scrollContent = useRef<HTMLDivElement>(null);
  const followLatest = useRef(true);
  const userScrollIntent = useRef(false);
  const userScrollIntentTimer = useRef<number | null>(null);
  const scrollbarPointer = useRef(false);
  const [following, setFollowing] = useState(true);
  const [steeringCheck, setSteeringCheck] = useState<{thread:string; items:StudioSteeringIntent[]; error?:string} | null>(null);
  const [steeringRefresh, setSteeringRefresh] = useState(0);
  const [steeringNotice, setSteeringNotice] = useState("");
  const [steeringSending, setSteeringSending] = useState(false);
  const [steeringUnsupportedRun, setSteeringUnsupportedRun] = useState<string | null>(null);

  function jumpToLatest() {
    followLatest.current = true;
    setFollowing(true);
    if (pageCursor !== null) {
      setPageCursor(null);
    } else if (scrollViewport.current) {
      scrollViewport.current.scrollTop = scrollViewport.current.scrollHeight;
    }
  }

  function showOlder(cursor: string) {
    followLatest.current = false;
    setFollowing(false);
    setPageCursor(cursor);
  }

  function scheduleScrollIntentReset() {
    if (userScrollIntentTimer.current !== null) window.clearTimeout(userScrollIntentTimer.current);
    userScrollIntentTimer.current = window.setTimeout(() => {
      userScrollIntent.current = false;
      userScrollIntentTimer.current = null;
    }, 180);
  }

  function noteUserScrollIntent() {
    userScrollIntent.current = true;
    scheduleScrollIntentReset();
  }

  function trackScroll() {
    const viewport = scrollViewport.current;
    if (!viewport || pageCursor !== null) return;
    // Layout changes can emit scroll events while a response grows. Only user
    // input may turn off follow mode; otherwise keep the viewport at the end.
    if (!userScrollIntent.current) {
      if (followLatest.current) viewport.scrollTop = viewport.scrollHeight;
      return;
    }
    const near = isNearConversationEnd(viewport.scrollTop, viewport.clientHeight, viewport.scrollHeight);
    followLatest.current = near;
    setFollowing(near);
    scheduleScrollIntentReset();
  }

  useLayoutEffect(() => {
    const viewport = scrollViewport.current;
    const content = scrollContent.current;
    if (!viewport || !content) return;
    const follow = () => {
      if (followLatest.current && pageCursor === null) viewport.scrollTop = viewport.scrollHeight;
    };
    follow();
    const observer = new ResizeObserver(follow);
    observer.observe(viewport);
    observer.observe(content);
    return () => {
      observer.disconnect();
      if (userScrollIntentTimer.current !== null) window.clearTimeout(userScrollIntentTimer.current);
      userScrollIntentTimer.current = null;
      userScrollIntent.current = false;
    };
  }, [pageCursor]);

  useLayoutEffect(() => {
    if (pageCursor !== null && history && scrollViewport.current) scrollViewport.current.scrollTop = 0;
  }, [pageCursor, history]);
  const running = snapshot?.state === "starting" || snapshot?.state === "running" || snapshot?.state === "stopping";
  const threadId = acceptedThread ?? selectedThread ?? null;
  const finishedTurn = !running ? snapshot?.id : undefined;
  const recovery = steeringCheck?.thread === threadId ? steeringCheck : null;
  const steeringBlocked = Boolean(threadId && (!recovery || recovery.error || recovery.items.length));
  const canSteer = Boolean(!disabled && !busy && !initializing && !steeringSending && !steeringBlocked
    && threadId && snapshot?.state === "running" && snapshot.turnId && !snapshot.reviewChanges
    && !snapshot.approval && !snapshot.usage?.budgetReached && (snapshot.steeredMessages?.length ?? 0) < 16
    && steeringUnsupportedRun !== snapshot.id);

  useEffect(() => {
    if (!threadId) return;
    let active = true;
    setSteeringCheck(null);
    void invoke<StudioSteeringIntent[]>("list_studio_steering", {projectId, profileId, threadId})
      .then(items => { if (active) setSteeringCheck({thread:threadId,items}); })
      .catch(problem => { if (active) setSteeringCheck({thread:threadId,items:[],error:problemText(problem)}); });
    return () => { active = false; };
  }, [projectId, profileId, threadId, finishedTurn, steeringRefresh]);

  useEffect(() => {
    onBusyChange(Boolean(initializing || running || busy || historyBusy || composerBusy), Boolean(running), snapshot?.id ?? null, snapshot?.threadId ?? threadId);
  }, [busy, composerBusy, historyBusy, initializing, onBusyChange, running, snapshot?.id, snapshot?.threadId, threadId]);

  useEffect(() => {
    if (initializing || !threadId || running) return;
    let active = true;
    setHistoryBusy(true);
    setHistoryError("");
    void invoke<StudioThreadHistory>("studio_thread_history", {projectId, profileId, threadId, cursor: pageCursor})
      .then(value => { if (active) setHistory(value); })
      .catch(problem => { if (active) setHistoryError(problemText(problem)); })
      .finally(() => { if (active) setHistoryBusy(false); });
    return () => { active = false; };
  }, [finishedTurn, initializing, pageCursor, profileId, projectId, running, threadId]);

  function apply(value: StudioChatSnapshot) {
    if (cursor.current?.id === value.id && cursor.current.revision >= value.revision) return;
    cursor.current = value;
    if (value.turnId && value.threadId) {
      setAcceptedThread(value.threadId);
      setAcknowledgedTurn(value.turnId);
    }
    setSnapshot(value);
  }

  useEffect(() => {
    if (!initializing && !running) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    async function read() {
      try {
        const value = await invoke<StudioChatSnapshot | null>("read_studio_chat", {
          projectId, profileId, threadId: selectedThread ?? null, knownId: cursor.current?.id ?? initialRun.current,
          knownRevision: cursor.current?.revision ?? null,
        });
        if (disposed) return;
        if (value) apply(value);
      } catch (problem) {
        if (disposed) return;
        setError(problemText(problem));
      }
      if (initializing) setInitializing(false);
      else timer = setTimeout(() => void read(), 300);
    }
    void read();
    return () => { disposed = true; clearTimeout(timer); };
  }, [initializing, running, projectId, profileId, selectedThread]);

  async function send(prompt: string, options: StudioSubmissionOptions) {
    if (steeringBlocked) {
      setError(problems["steering-blocked"]);
      return false;
    }
    if (disabled || busy || historyBusy || running) {
      setError(problems.busy);
      return false;
    }
    setBusy(true);
    setError("");
    try {
      apply(await invoke<StudioChatSnapshot>("start_studio_chat", {
        projectId, profileId, threadId, prompt, options,
      }));
      followLatest.current = true;
      setFollowing(true);
      setPageCursor(null);
      return true;
    } catch (problem) {
      setError(problemText(problem));
      if (String(problem) === "steering-blocked") {
        setSteeringCheck(null);
        setSteeringRefresh(value => value + 1);
      }
      return false;
    } finally {
      setBusy(false);
    }
  }

  async function steer(revision: number) {
    if (!canSteer || !snapshot?.turnId || !threadId) return;
    setSteeringSending(true);
    setSteeringNotice("در حال ارسال دستور تکمیلی…");
    try {
      const result = await invoke<StudioSteerReply>("steer_studio_chat", {
        projectId, profileId, id:snapshot.id, threadId, turnId:snapshot.turnId, revision,
      });
      const notices: Record<StudioSteerReply["status"], string> = {
        accepted: "دستور تکمیلی توسط Codex پذیرفته شد.",
        rejected: "Codex دستور تکمیلی را رد کرد؛ پیش‌نویس باقی مانده است.",
        unsupported: "این نسخهٔ Codex ارسال تکمیلی را پشتیبانی نمی‌کند؛ پیش‌نویس باقی مانده است.",
        "not-sent": "دستور تکمیلی ارسال نشد؛ پیش‌نویس باقی مانده است.",
        unknown: problems["steering-unknown"],
      };
      if (result.status === "unsupported") setSteeringUnsupportedRun(snapshot.id);
      setSteeringNotice(notices[result.status]);
    } catch (problem) {
      const code = String(problem);
      setSteeringNotice(Object.hasOwn(problems, code) || studioDraftError(problem)
        ? problemText(problem) : problems["steering-unknown"]);
    } finally {
      setSteeringCheck(null);
      setSteeringRefresh(value => value + 1);
      setSteeringSending(false);
    }
  }

  async function reviewSteering(intentId: string) {
    if (!threadId || running || busy || historyBusy || steeringSending) return;
    setBusy(true);
    setError("");
    try {
      await invoke("mark_studio_steering_reviewed", {projectId, profileId, threadId, intentId});
    } catch (problem) {
      setError(problemText(problem));
    } finally {
      setSteeringCheck(null);
      setSteeringRefresh(value => value + 1);
      setBusy(false);
    }
  }

  async function stop() {
    if (!snapshot) return;
    setBusy(true);
    setError("");
    try {
      apply(await invoke<StudioChatSnapshot>("stop_studio_chat", {projectId, profileId, id: snapshot.id}));
    } catch (problem) {
      setError(problemText(problem));
    } finally {
      setBusy(false);
    }
  }

  async function decide(accept: boolean) {
    if (busy || !snapshot?.approval) return;
    setBusy(true);
    setError("");
    try {
      apply(await invoke<StudioChatSnapshot>("resolve_studio_approval", {
        projectId, profileId, id: snapshot.id, approvalId: snapshot.approval.id, accept,
      }));
    } catch (problem) {
      setError(problemText(problem));
    } finally {
      setBusy(false);
      requestAnimationFrame(() => stopButton.current?.focus());
    }
  }

  const saved = history?.messages.filter(message => pageCursor || message.turnId !== snapshot?.turnId) ?? [];
  const approval = snapshot?.approval;
  const commandCounts = snapshot?.commands.reduce((counts, command) => {
    counts[command.state] = (counts[command.state] ?? 0) + 1;
    return counts;
  }, {} as Partial<Record<StudioCommandActivity["state"], number>>) ?? {};
  return <section className="studio-chat" aria-labelledby="studio-chat-title">
    <h3 id="studio-chat-title">{t("گفت‌وگو با Codex")}</h3>
    <div className="studio-chat-toolbar">
      <p className="hint">{t(running ? (snapshot.fullAccess ? (snapshot.turnId ? "دسترسی کامل (بدون Sandbox)" : "درخواست دسترسی کامل")
        : snapshot.workspaceWrite ? "نوشتن محدود در پروژهٔ انتخاب‌شده" : snapshot.reviewChanges ? "تغییر فایل با تأیید موردی" : "دسترسی فقط‌خواندنی")
        : fullAccess ? "دسترسی کامل برای پیام بعدی" : workspaceWrite ? "نوشتن محدود در پروژه برای پیام بعدی" : "دسترسی فقط‌خواندنی")}
        {snapshot?.model && <> · <bdi>{snapshot.model}</bdi></>}
        {snapshot?.requestedReasoningEffort && <> · {t("استدلال درخواستی")}: <bdi>{snapshot.requestedReasoningEffort}</bdi></>}
      </p>
      {!following && <button className="studio-jump-latest" type="button" onClick={jumpToLatest}>{t("رفتن به آخرین پیام")}</button>}
    </div>
    <div className="studio-chat-scroll" ref={scrollViewport} onScroll={trackScroll}
      onWheel={noteUserScrollIntent} onTouchStart={noteUserScrollIntent} onTouchMove={noteUserScrollIntent}
      onKeyDown={event => {
        if (["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End", " ", "Spacebar"].includes(event.key)) noteUserScrollIntent();
      }}
      onPointerDown={event => {
        const bounds = event.currentTarget.getBoundingClientRect();
        scrollbarPointer.current = event.button === 0 && (event.clientX - bounds.left <= 18 || bounds.right - event.clientX <= 18);
        if (scrollbarPointer.current) noteUserScrollIntent();
      }}
      onPointerMove={event => { if (scrollbarPointer.current && event.buttons !== 0) noteUserScrollIntent(); }}
      onPointerUp={() => { scrollbarPointer.current = false; }}
      onPointerCancel={() => { scrollbarPointer.current = false; }}
      tabIndex={0} aria-label={t("تاریخچهٔ گفتگو")}>
      <div className="studio-chat-scroll-content" ref={scrollContent}>
        <details className="studio-chat-diagnostics">
          <summary>{t("جزئیات فنی گفتگو")}</summary>
          <StudioTokenHistory key={threadId ?? "project"} projectId={projectId} profileId={profileId} threadId={threadId} t={t}/>
          {threadId && <StudioCommandLogs key={threadId} projectId={projectId} profileId={profileId}
            threadId={threadId} finishedTurn={finishedTurn} t={t}/>}
        </details>
    {threadId && <div className="studio-history">
      <div className="studio-project-tabs">
        {pageCursor && <button type="button" disabled={historyBusy || busy || running}
          onClick={jumpToLatest}>{t("جدیدترین پیام‌ها")}</button>}
        {history?.nextCursor && <button type="button" disabled={historyBusy || busy || running}
          onClick={() => { if (history.nextCursor) showOlder(history.nextCursor); }}>{t("پیام‌های قدیمی‌تر")}</button>}
      </div>
      {historyBusy && <p role="status">{t("در حال خواندن تاریخچه…")}</p>}
      {historyError && <p className="usage-error" role="status">{t(historyError)}</p>}
    </div>}
    {!threadId && !snapshot && !initializing && <div className="studio-chat-welcome">
      <span className="studio-welcome-icon"><StudioIcon name="message"/></span>
      <h2>{t("روی چه چیزی کار کنیم؟")}</h2>
      <p>{t("دستور توسعه، بررسی کد یا سؤال خود را بنویسید. می‌توانید فایل یا تصویر مرتبط را هم اضافه کنید.")}</p>
    </div>}
    {(saved.length > 0 || (snapshot && !pageCursor)) && <div className="studio-chat-transcript">
      {saved.map(message => <article key={`${message.turnId}/${message.id}`} data-message-role={message.role} aria-label={t(message.role === "user" ? "پیام شما" : "پاسخ Codex")}>
        <strong>{message.role === "user" ? t("شما") : "Codex"}</strong>
        {message.role === "user" ? <pre dir="auto">{message.text}</pre> : <StudioMessageBody text={message.text} t={t}/> }
        {message.truncated && <p className="hint">{t("بخشی از پیام به دلیل طول زیاد نمایش داده نشده است.")}</p>}
      </article>)}
      {snapshot && !pageCursor && <>
      <article data-message-role="user" aria-label={t("پیام شما")}><strong>{t("شما")}</strong>
        {snapshot.prompt && <pre dir="auto">{snapshot.prompt}</pre>}
        {snapshot.attachmentNames.length > 0 && <ul aria-label={t("پیوست‌های پیام")}>
          {snapshot.attachmentNames.map((name, index) => <li key={index}><bdi>{name}</bdi></li>)}
        </ul>}
        {snapshot.skillNames.length > 0 && <ul aria-label={t("مهارت‌های پیام")}>
          {snapshot.skillNames.map(name => <li key={name}><bdi dir="ltr">${name}</bdi></li>)}
        </ul>}
      </article>
      {snapshot.steeredMessages?.map(message => <article key={message.id} data-message-role="user" className="studio-steered-message" aria-label={t("دستور تکمیلی پذیرفته‌شده")}>
        <strong>{t("دستور تکمیلی پذیرفته‌شده")}</strong><pre dir="auto">{message.text}</pre>
      </article>)}
      <StudioTokenUsage usage={snapshot.usage} budget={snapshot.tokenBudget}
        storageProblem={snapshot.usageStorageProblem} t={t}/>
      {snapshot.mcpStartup.length > 0 && <details className="studio-mcp-startup">
        <summary>{t("راه‌اندازی MCP در این پیام")}</summary>
        <ul>{snapshot.mcpStartup.map(server => <li key={JSON.stringify([server.environmentId, server.name])}>
          <bdi dir="ltr">{server.name}</bdi>
          {server.environmentId && <> · <bdi dir="ltr">{server.environmentId}</bdi></>}
          <> · {t(server.reauthenticationRequired ? "ورود دوباره برای MCP لازم است" : mcpStates[server.state])}</>
        </li>)}</ul>
      </details>}
      {(snapshot.commands.length > 0 || snapshot.commandsLimited) && <section className="studio-commands" aria-labelledby="studio-commands-title">
        <div className="studio-activity-heading">
          <h4 id="studio-commands-title">{t("فرمان‌های Codex")}</h4>
          <span className="hint">{snapshot.commands.length.toLocaleString()} {t("فرمان گزارش‌شده")}</span>
        </div>
        <div className="studio-activity-counts" aria-label={t("خلاصهٔ فعالیت ایجنت")}>
          {(Object.keys(commandStates) as StudioCommandActivity["state"][]).map(state =>
            commandCounts[state] ? <span key={state} data-state={state}>
              <bdi>{commandCounts[state]?.toLocaleString()}</bdi> {t(commandStates[state])}
            </span> : null)}
        </div>
        {snapshot.commands.map(command => <details key={command.id} data-command-state={command.state}>
          <summary>
            <bdi className="studio-command-title" dir="ltr">{command.command ?? t("فرمان")}</bdi>
            <span className="studio-command-state" data-state={command.state}>{t(commandStates[command.state])}</span>
          </summary>
          {(command.exitCode !== null || command.durationMs !== null) && <p className="hint">
            {command.exitCode !== null && <span>{t("کد خروج")} <bdi>{command.exitCode}</bdi></span>}
            {command.exitCode !== null && command.durationMs !== null && " · "}
            {command.durationMs !== null && <span><bdi>{command.durationMs}</bdi> {t("میلی‌ثانیه")}</span>}
          </p>}
          {command.testOutput && <StudioTestResults output={command.testOutput} t={t}/>}
          {command.output && <pre dir="auto" tabIndex={0} aria-label={t("خروجی فرمان")}>{command.output}</pre>}
          {command.redacted && <p className="hint">{t("بخش‌هایی از خروجی به دلیل احتمال وجود اطلاعات حساس پنهان شدند.")}</p>}
          {command.truncated && <p className="hint">{t("خروجی از سقف نمایش بیشتر است.")}</p>}
          {!command.output && !command.redacted && command.state !== "inProgress" && <p className="hint">{t("خروجی متنی ثبت نشد.")}</p>}
        </details>)}
        {snapshot.commandsLimited && <p className="hint">{t("فقط ۱۲ فرمان اول این پیام نمایش داده می‌شوند.")}</p>}
      </section>}
      {snapshot.messages.length > 0 && <article data-message-role="assistant" aria-label={t("پاسخ Codex")}>
        <strong>Codex</strong>
        {snapshot.messages.map(message => <StudioMessageBody key={message.id} text={message.text} t={t}/>)}
      </article>}
      {snapshot.truncated && <p className="hint">{t("بخشی از پاسخ به دلیل طول زیاد در این نما نمایش داده نشده است.")}</p>}
      </>}
    </div>}
      </div>
    </div>
    <div className="studio-chat-status" role="status" aria-live="polite" aria-atomic="true">
      {snapshot && <p>{t(approval ? "Codex منتظر تصمیم شماست." : states[snapshot.state])}</p>}
      {snapshot?.commandLogProblem && <p className="usage-error">{t("ذخیرهٔ لاگ فرمان‌های این پیام انجام نشد.")}</p>}
      {(error || snapshot?.problem) && <p className="usage-error">{t(error || problemText(snapshot?.problem))}</p>}
    </div>
    {steeringNotice && <p className="studio-steering-notice hint" role="status">{t(steeringNotice)}</p>}
    {threadId && recovery && (recovery.error || recovery.items.length > 0) && <section className="studio-recovery-alert studio-steering-recovery" aria-label={t("بررسی دستور تکمیلی")}>
      <div className="studio-recovery-heading">
        <h4>{t("بررسی دستور تکمیلی")}</h4>
        <button type="button" disabled={busy || steeringSending} onClick={() => setSteeringRefresh(value => value + 1)}>{t("به‌روزرسانی")}</button>
      </div>
      {recovery.error && <p className="usage-error" role="status">{t(recovery.error)}</p>}
      {recovery.items.length > 0 && <>
        <p>{t("نتیجهٔ ارسال قبلی قطعی نیست. پس از پایان اجرا تاریخچه را بررسی کنید؛ رفع هشدار پیام را دوباره ارسال نمی‌کند.")}</p>
        <ul className="studio-recovery-list">{recovery.items.map(item => <li key={item.id}>
          <bdi>{item.turnId}</bdi>
          <button type="button" disabled={running || busy || historyBusy || Boolean(historyError) || !history || steeringSending}
            onClick={() => void reviewSteering(item.id)}>{t("تاریخچه را بررسی کردم؛ رفع هشدار")}</button>
        </li>)}</ul>
      </>}
    </section>}
    {running && approval && <section className="studio-approval" aria-labelledby="studio-approval-title">
      <h4 id="studio-approval-title">{t(approval.kind === "command" ? "تأیید اجرای فرمان" : "تأیید تغییر فایل‌ها")}</h4>
      <p className="hint">{t("اگر تا ۹۰ ثانیه تصمیم نگیرید، درخواست رد می‌شود.")}</p>
      {approval.kind === "command" ? <div className="studio-approval-command">
        {approval.cwd && <p>{t("پوشهٔ اجرا")} · <bdi dir="ltr">{approval.cwd}</bdi></p>}
        {approval.reason && <p>{t("علت")} · {approval.reason}</p>}
        <pre dir="ltr">{approval.command}</pre>
        <p className="hint">{t("این مجوز فقط برای همین اجرای فرمان است.")}</p>
      </div> : <ul>
        {approval.files.map((file, index) => <li key={index}>
          <strong>{t(file.moveTo ? "جابه‌جایی" : operations[file.operation])} · <bdi dir="ltr">{file.path}</bdi></strong>
          {file.moveTo && <p>{t("مسیر مقصد")} · <bdi dir="ltr">{file.moveTo}</bdi></p>}
          <StudioDiffView source={file.diff} label={t("پیش‌نمایش تغییرات فایل")} t={t}/>
        </li>)}
      </ul>}
      <div className="studio-project-tabs">
        <button type="button" disabled={busy} onClick={() => void decide(false)}>{t(approval.kind === "command" ? "رد فرمان" : "رد درخواست")}</button>
        <button className="primary" type="button" disabled={busy} onClick={() => void decide(true)}>{t(approval.kind === "command" ? "اجازهٔ اجرای فرمان یک‌بار" : "تأیید همین تغییرات")}</button>
      </div>
    </section>}
    <StudioDraftComposer key={JSON.stringify([threadId, acknowledgedTurn])}
      projectId={projectId} profileId={profileId} threadId={threadId}
      workflowTransfer={workflowTransfer} workflowDestination={workflowDestination} onWorkflowImported={onWorkflowImported}
      disabled={disabled || busy || historyBusy || initializing || Boolean(running && !snapshot?.turnId)}
      sendDisabled={Boolean(running)} sendBlocked={steeringBlocked || steeringSending}
      onSteer={canSteer ? steer : undefined} onDeferred={onDeferred}
      fullAccess={fullAccess} onFullAccessChange={setFullAccess}
      workspaceWrite={workspaceWrite} onWorkspaceWriteChange={setWorkspaceWrite}
      stopControl={running ? <button className="studio-stop-action" ref={stopButton} type="button" disabled={busy || snapshot.state === "stopping"} onClick={() => void stop()}>
        <StudioIcon name="stop"/>{t("توقف پاسخ")}
      </button> : undefined}
      onBusyChange={setComposerBusy} onSend={send} renew={snapshot?.state === "sign-in-required" ? onRenew : undefined} t={t}/>
  </section>;
}
