import {useEffect, useRef, useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioProjectThreads, StudioThreadHistory} from "@codex-manager/shared-types";
import {StudioMessageBody} from "./StudioMessageBody";

type Translate = (message: string) => string;

const errors: Record<string,string> = {
  "native-account": "چت‌های Codex برای این حساب در دسترس نیستند؛ ورود فعلی Codex باید با حساب انتخاب‌شده یکی باشد.",
  "turn-busy": "برای خواندن تاریخچه، پاسخ فعال را ابتدا تمام یا متوقف کنید.",
  "login-busy": "تا پایان ورود Codex نمی‌توان تاریخچه را خواند.",
  scope: "این گفتگو به پروژهٔ انتخاب‌شده تعلق ندارد.",
  unsupported: "برای استفاده از فیلتر رسمی تاریخچهٔ Codex، نسخهٔ ۰٫۱۷۴٫۰ یا جدیدتر لازم است.",
};

function message(error: unknown, t: Translate) {
  const code = String(error);
  return t(errors[code] ?? "خواندن تاریخچهٔ Codex انجام نشد. وضعیت ورود و نسخهٔ Codex را بررسی کنید.");
}

export function StudioCodexHistory({projectId, profileId, activeThread, onOpenThread, t, disabled = false}: {
  projectId: string; profileId: string; activeThread: string | null;
  onOpenThread: (threadId: string, title: string) => void; t: Translate; disabled?: boolean;
}) {
  const [catalog, setCatalog] = useState<StudioProjectThreads>();
  const [query, setQuery] = useState("");
  const [submittedQuery, setSubmittedQuery] = useState("");
  const listing = useRef(false);
  const [listBusy, setListBusy] = useState(false);
  const [historyBusy, setHistoryBusy] = useState(false);
  const [listError, setListError] = useState("");
  const [historyError, setHistoryError] = useState("");
  const [history, setHistory] = useState<{threadId: string; page: StudioThreadHistory}>();
  const historyRequest = useRef(0);
  const activeHistory = history?.threadId === activeThread ? history.page : undefined;

  useEffect(() => {
    const request = ++historyRequest.current;
    if (!activeThread) {
      setHistoryBusy(false);
      return;
    }
    let active = true;
    setHistoryBusy(true);
    setHistoryError("");
    void invoke<StudioThreadHistory>("read_codex_thread_history", {
      projectId, profileId, threadId:activeThread, cursor:null,
    }).then(page => {
      if (active && historyRequest.current === request) setHistory({threadId:activeThread,page});
    }).catch(problem => {
      if (active && historyRequest.current === request) setHistoryError(message(problem, t));
    }).finally(() => {
      if (active && historyRequest.current === request) setHistoryBusy(false);
    });
    return () => { active = false; };
  }, [activeThread, profileId, projectId, t]);

  async function load(cursor: string | null = null) {
    if (listing.current || disabled || historyBusy) return;
    listing.current = true;
    const searchTerm = cursor ? submittedQuery : query.trim();
    setListBusy(true);
    setListError("");
    try {
      const page = await invoke<StudioProjectThreads>("list_codex_threads", {
        projectId, profileId, cursor, searchTerm: searchTerm || null,
      });
      setCatalog(current => cursor && current
        ? {...page, threads:[...current.threads, ...page.threads.filter(item => !current.threads.some(old => old.id === item.id))]}
        : page);
      setSubmittedQuery(searchTerm);
    } catch (problem) {
      setListError(message(problem, t));
    } finally {
      listing.current = false;
      setListBusy(false);
    }
  }

  async function loadOlder() {
    if (!activeThread || !activeHistory?.nextCursor || historyBusy) return;
    const threadId = activeThread;
    const request = ++historyRequest.current;
    setHistoryBusy(true);
    setHistoryError("");
    try {
      const page = await invoke<StudioThreadHistory>("read_codex_thread_history", {
        projectId, profileId, threadId, cursor:activeHistory.nextCursor,
      });
      if (historyRequest.current === request) {
        setHistory(current => current?.threadId === threadId
          ? {threadId,page:{...page,messages:[...page.messages,...current.page.messages]}}
          : current);
      }
    } catch (problem) {
      if (historyRequest.current === request) setHistoryError(message(problem, t));
    } finally {
      if (historyRequest.current === request) setHistoryBusy(false);
    }
  }

  return <details key={activeThread ?? "history-list"} className="studio-native-history" open={Boolean(activeThread)}>
    <summary>{t("گفت‌وگوهای ذخیره‌شده در برنامهٔ Codex")}</summary>
    <p className="hint">{t("فیلتر رسمی Codex چت‌هایی را که شناسهٔ سازندهٔ حساب دیگری دارند کنار می‌گذارد؛ چت‌های قدیمی یا بدون این شناسه نیز ممکن است نمایش داده شوند. تاریخچهٔ بومی Codex در Studio فقط‌خواندنی است.")}</p>
    <form className="studio-project-tabs" role="search" onSubmit={event => {
      event.preventDefault();
      void load();
    }}>
      <label className="studio-account-select">{t("جست‌وجو در عنوان گفتگوها")}
        <input value={query} maxLength={200} onChange={event => setQuery(event.target.value)} />
      </label>
      <button type="submit" disabled={listBusy || historyBusy || disabled}>{t("خواندن چت‌های Codex")}</button>
    </form>
    {listBusy && <p role="status">{t("در حال خواندن فهرست چت‌ها…")}</p>}
    {listError && <p className="usage-error" role="status">{listError}</p>}
    {catalog && <>
      {catalog.threads.length > 0 ? <ul className="studio-session-list">
        {catalog.threads.map(thread => <li key={thread.id}><button type="button" disabled={listBusy || historyBusy || disabled}
          aria-pressed={activeThread === thread.id} onClick={() => onOpenThread(thread.id, thread.name || t("گفت‌وگوی بدون عنوان"))}>
          <bdi>{thread.name || t("گفت‌وگوی بدون عنوان")}</bdi>
        </button></li>)}
      </ul> : <p>{t("چت ذخیره‌شده‌ای برای این پروژه پیدا نشد.")}</p>}
      {catalog.nextCursor && <button type="button" disabled={listBusy || historyBusy || disabled}
        onClick={() => void load(catalog.nextCursor)}>{t("چت‌های بیشتر")}</button>}
    </>}
    {historyBusy && activeThread && <p role="status">{t("در حال خواندن پیام‌ها…")}</p>}
    {historyError && activeThread && !historyBusy && <p className="usage-error" role="status">{historyError}</p>}
    {activeHistory && <div className="studio-chat-transcript">
      <h4>{t("گفت‌وگوی انتخاب‌شده (فقط‌خواندنی)")}</h4>
      {activeHistory.messages.map(item => <article key={`${item.turnId}/${item.id}`} data-message-role={item.role}>
        <strong>{t(item.role === "user" ? "شما" : "Codex")}</strong>
        {item.role === "user" ? <pre dir="auto">{item.text}</pre> : <StudioMessageBody text={item.text} t={t}/> }
        {item.truncated && <p className="hint">{t("بخشی از پیام به‌دلیل طول زیاد نمایش داده نشده است.")}</p>}
      </article>)}
      {activeHistory.nextCursor && <button type="button" disabled={historyBusy || disabled} onClick={() => void loadOlder()}>
        {t("پیام‌های قدیمی‌تر")}
      </button>}
    </div>}
  </details>;
}
