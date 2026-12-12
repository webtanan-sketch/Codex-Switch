import {useEffect, useRef, useState, type FormEvent} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioChatSnapshot, StudioThreadHistory} from "@codex-manager/shared-types";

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
  policy: "Codex اجرای این درخواست را با سیاست فقط‌خواندنی تأیید نکرد.",
  profile: "حساب انتخاب‌شده در دسترس نیست.",
  scope: "نشست‌های این حساب و پروژه قابل تأیید نبودند.",
  timeout: "Codex در زمان تعیین‌شده پاسخ نداد. دوباره امتحان کنید.",
  "turn-busy": "Codex در پروژهٔ دیگری مشغول است. آن گفت‌وگو را کامل یا متوقف کنید.",
  unsupported: "این نسخهٔ Codex از اجرای گفت‌وگو پشتیبانی نمی‌کند.",
};

function problemText(error: unknown) {
  const code = String(error);
  return Object.hasOwn(problems, code) ? problems[code] : problems.connection;
}

export function StudioChat({projectId, profileId, selectedThread, onBusyChange, onRenew, t}: {
  projectId: string; profileId: string; selectedThread: string | null | undefined;
  onBusyChange: (busy: boolean) => void; onRenew: () => void; t: (message: string) => string;
}) {
  const [draft, setDraft] = useState("");
  const [snapshot, setSnapshot] = useState<StudioChatSnapshot>();
  const [initializing, setInitializing] = useState(selectedThread !== null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [history, setHistory] = useState<StudioThreadHistory>();
  const [historyError, setHistoryError] = useState("");
  const [historyBusy, setHistoryBusy] = useState(false);
  const [pageCursor, setPageCursor] = useState<string | null>(null);
  const cursor = useRef<StudioChatSnapshot | undefined>(undefined);
  const running = snapshot?.state === "starting" || snapshot?.state === "running" || snapshot?.state === "stopping";
  const tooLong = new TextEncoder().encode(draft).length > 16 * 1024;
  const threadId = snapshot?.threadId ?? selectedThread ?? null;
  const finishedTurn = !running ? snapshot?.id : undefined;

  useEffect(() => {
    onBusyChange(running || busy || historyBusy);
    return () => onBusyChange(false);
  }, [busy, historyBusy, onBusyChange, running]);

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
    setSnapshot(value);
  }

  useEffect(() => {
    if (!initializing && !running) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    async function read() {
      try {
        const value = await invoke<StudioChatSnapshot | null>("read_studio_chat", {
          projectId, profileId, threadId: selectedThread ?? null, knownId: cursor.current?.id ?? null,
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

  async function send(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || historyBusy || running || tooLong || !draft.trim()) return;
    setBusy(true);
    setError("");
    try {
      apply(await invoke<StudioChatSnapshot>("start_studio_chat", {projectId, profileId, threadId, prompt: draft}));
      setPageCursor(null);
      setDraft("");
    } catch (problem) {
      setError(problemText(problem));
    } finally {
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

  const saved = history?.messages.filter(message => pageCursor || message.turnId !== snapshot?.turnId) ?? [];
  return <section className="studio-chat" aria-labelledby="studio-chat-title">
    <h3 id="studio-chat-title">{t("گفت‌وگو با Codex")}</h3>
    <p className="hint">{t("دسترسی فقط‌خواندنی")}
      {snapshot?.model && <> · <bdi>{snapshot.model}</bdi></>}
    </p>
    {threadId && <div className="studio-history">
      <div className="studio-project-tabs">
        {pageCursor && <button type="button" disabled={historyBusy || busy || running}
          onClick={() => setPageCursor(null)}>{t("جدیدترین پیام‌ها")}</button>}
        {history?.nextCursor && <button type="button" disabled={historyBusy || busy || running}
          onClick={() => setPageCursor(history.nextCursor)}>{t("پیام‌های قدیمی‌تر")}</button>}
      </div>
      {historyBusy && <p role="status">{t("در حال خواندن تاریخچه…")}</p>}
      {historyError && <p className="usage-error" role="status">{t(historyError)}</p>}
    </div>}
    {(saved.length > 0 || (snapshot && !pageCursor)) && <div className="studio-chat-transcript">
      {saved.map(message => <article key={`${message.turnId}/${message.id}`} aria-label={t(message.role === "user" ? "پیام شما" : "پاسخ Codex")}>
        <strong>{message.role === "user" ? t("شما") : "Codex"}</strong>
        <pre dir="auto">{message.text}</pre>
        {message.truncated && <p className="hint">{t("بخشی از پیام به دلیل طول زیاد نمایش داده نشده است.")}</p>}
      </article>)}
      {snapshot && !pageCursor && <>
      <article aria-label={t("پیام شما")}><strong>{t("شما")}</strong><pre dir="auto">{snapshot.prompt}</pre></article>
      {snapshot.messages.length > 0 && <article aria-label={t("پاسخ Codex")}>
        <strong>Codex</strong>
        {snapshot.messages.map(message => <pre key={message.id} dir="auto">{message.text}</pre>)}
      </article>}
      {snapshot.truncated && <p className="hint">{t("بخشی از پاسخ به دلیل طول زیاد در این نما نمایش داده نشده است.")}</p>}
      </>}
    </div>}
    <div role="status">
      {snapshot && <p>{t(states[snapshot.state])}</p>}
      {(error || snapshot?.problem) && <p className="usage-error">{t(error || problemText(snapshot?.problem))}</p>}
    </div>
    {running ? <button type="button" disabled={busy || snapshot.state === "stopping"} onClick={() => void stop()}>
      {t("توقف پاسخ")}
    </button> : <form onSubmit={send}>
      {snapshot?.state === "sign-in-required" && <button type="button" disabled={busy} onClick={onRenew}>
        {t("تمدید ورود Studio")}
      </button>}
      <label htmlFor="studio-prompt">{t("پیام شما")}</label>
      <textarea id="studio-prompt" rows={3} dir="auto" value={draft} maxLength={8192}
        disabled={initializing || busy} onChange={event => setDraft(event.target.value)}/>
      {tooLong && <p className="usage-error" role="status">{t(problems.input)}</p>}
      <button className="primary" type="submit" disabled={initializing || busy || historyBusy || tooLong || !draft.trim()}>
        {threadId ? t("ارسال پیام در همین نشست") : t("شروع گفت‌وگوی تازه")}
      </button>
    </form>}
  </section>;
}
