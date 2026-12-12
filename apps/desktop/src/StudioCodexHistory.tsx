import {useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioProjectThreads, StudioThreadHistory} from "@codex-manager/shared-types";

type Translate = (message: string) => string;

const errors: Record<string,string> = {
  "native-account": "چت‌های Codex برای این حساب در دسترس نیستند؛ ورود فعلی Codex باید با حساب انتخاب‌شده یکی باشد.",
  "turn-busy": "برای خواندن تاریخچه، پاسخ فعال را ابتدا تمام یا متوقف کنید.",
  "login-busy": "تا پایان ورود Codex نمی‌توان تاریخچه را خواند.",
  scope: "این گفتگو به پروژهٔ انتخاب‌شده تعلق ندارد.",
  unsupported: "برای فیلتر امن تاریخچه بر اساس حساب، Codex نسخهٔ ۰٫۱۷۴٫۰ یا جدیدتر لازم است.",
};

function message(error: unknown, t: Translate) {
  const code = String(error);
  return t(errors[code] ?? "خواندن تاریخچهٔ Codex انجام نشد. وضعیت ورود و نسخهٔ Codex را بررسی کنید.");
}

export function StudioCodexHistory({projectId, profileId, t, disabled = false}: {
  projectId: string; profileId: string; t: Translate; disabled?: boolean;
}) {
  const [catalog, setCatalog] = useState<StudioProjectThreads>();
  const [query, setQuery] = useState("");
  const [listBusy, setListBusy] = useState(false);
  const [historyBusy, setHistoryBusy] = useState(false);
  const [error, setError] = useState("");
  const [selected, setSelected] = useState<string>();
  const [history, setHistory] = useState<StudioThreadHistory>();

  async function load(cursor: string | null = null) {
    setListBusy(true);
    setError("");
    try {
      const page = await invoke<StudioProjectThreads>("list_codex_threads", {
        projectId, profileId, cursor, searchTerm: query.trim() || null,
      });
      setCatalog(current => cursor && current
        ? {...page, threads:[...current.threads, ...page.threads.filter(item => !current.threads.some(old => old.id === item.id))]}
        : page);
    } catch (problem) {
      setError(message(problem, t));
    } finally {
      setListBusy(false);
    }
  }

  async function open(threadId: string) {
    setSelected(threadId);
    setHistory(undefined);
    setHistoryBusy(true);
    setError("");
    try {
      setHistory(await invoke<StudioThreadHistory>("read_codex_thread_history", {
        projectId, profileId, threadId, cursor:null,
      }));
    } catch (problem) {
      setError(message(problem, t));
    } finally {
      setHistoryBusy(false);
    }
  }

  async function loadOlder() {
    if (!selected || !history?.nextCursor || historyBusy) return;
    setHistoryBusy(true);
    setError("");
    try {
      const page = await invoke<StudioThreadHistory>("read_codex_thread_history", {
        projectId, profileId, threadId:selected, cursor:history.nextCursor,
      });
      setHistory(current => current ? {...page,messages:[...page.messages,...current.messages]} : page);
    } catch (problem) {
      setError(message(problem, t));
    } finally {
      setHistoryBusy(false);
    }
  }

  return <details className="studio-native-history">
    <summary>{t("گفت‌وگوهای ذخیره‌شده در برنامهٔ Codex")}</summary>
    <p className="hint">{t("این فهرست فقط گفت‌وگوهای قابل‌دسترسی برای حساب فعلی Codex و پروژهٔ انتخاب‌شده را نشان می‌دهد. تاریخچه فقط‌خواندنی است تا با Codex یا VS Code هم‌زمان ویرایش نشود.")}</p>
    <form className="studio-project-tabs" role="search" onSubmit={event => {
      event.preventDefault();
      void load();
    }}>
      <label className="studio-account-select">{t("جست‌وجو در عنوان گفتگوها")}
        <input value={query} maxLength={200} onChange={event => setQuery(event.target.value)} />
      </label>
      <button type="submit" disabled={listBusy || disabled}>{t("خواندن چت‌های Codex")}</button>
    </form>
    {listBusy && <p role="status">{t("در حال خواندن فهرست چت‌ها…")}</p>}
    {error && <p className="usage-error" role="status">{error}</p>}
    {catalog && <>
      {catalog.threads.length > 0 ? <ul className="studio-session-list">
        {catalog.threads.map(thread => <li key={thread.id}><button type="button" disabled={listBusy || historyBusy || disabled}
          aria-pressed={selected === thread.id} onClick={() => void open(thread.id)}>
          <bdi>{thread.name || t("گفت‌وگوی بدون عنوان")}</bdi>
        </button></li>)}
      </ul> : <p>{t("چت ذخیره‌شده‌ای برای این پروژه پیدا نشد.")}</p>}
      {catalog.nextCursor && <button type="button" disabled={listBusy || historyBusy || disabled}
        onClick={() => void load(catalog.nextCursor)}>{t("چت‌های بیشتر")}</button>}
    </>}
    {historyBusy && <p role="status">{t("در حال خواندن پیام‌ها…")}</p>}
    {history && <div className="studio-chat-transcript">
      {history.messages.map(item => <article key={`${item.turnId}/${item.id}`}>
        <strong>{t(item.role === "user" ? "شما" : "Codex")}</strong>
        <pre dir="auto">{item.text}</pre>
        {item.truncated && <p className="hint">{t("بخشی از پیام به‌دلیل طول زیاد نمایش داده نشده است.")}</p>}
      </article>)}
      {history.nextCursor && <button type="button" disabled={historyBusy || disabled} onClick={() => void loadOlder()}>
        {t("پیام‌های قدیمی‌تر")}
      </button>}
    </div>}
  </details>;
}
