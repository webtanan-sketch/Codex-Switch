import {useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioProjectChange, StudioProjectChanges, StudioReviewPatch} from "@codex-manager/shared-types";

const errors: Record<string, string> = {
  "git-missing": "فایل اجرایی Git پیدا نشد.",
  "git-worktree": "فضای کاری Git این پروژه در دسترس نیست یا ساختار آن قابل تأیید نیست.",
  "git-read": "خواندن تغییرات Git انجام نشد.",
  "git-timeout": "مهلت خواندن تغییرات Git به پایان رسید.",
  "git-limit": "حجم فهرست تغییرات برای نمایش بیشتر از حد مجاز است.",
  "git-stale": "فایل انتخاب‌شده دیگر در فهرست تغییرات نیست. فهرست را تازه کنید.",
  moved: "مسیر پروژه تغییر کرده است. پوشه را دوباره انتخاب کنید.",
  busy: "درخواست دیگری در جریان است. کمی بعد دوباره امتحان کنید.",
};

const statuses: Record<StudioProjectChange["status"], string> = {
  added: "افزوده‌شده",
  modified: "تغییریافته",
  removed: "حذف‌شده",
  "type-changed": "نوع فایل تغییر کرده است",
  conflict: "تعارض ادغام",
};

const descriptions: Record<Exclude<StudioReviewPatch["kind"], "text">, string> = {
  "no-text-change": "تغییر متنی برای نمایش وجود ندارد.",
  protected: "پیش‌نمایش فایل حاوی اطلاعات محافظت‌شده نمایش داده نمی‌شود.",
  unavailable: "پیش‌نمایش این فایل در دسترس نیست.",
  "too-large": "فایل برای پیش‌نمایش متنی بیش از حد بزرگ است.",
};

const groups = [
  {area: "staged", title: "آمادهٔ ثبت"},
  {area: "working", title: "تغییرات ثبت‌نشده در شاخص"},
  {area: "untracked", title: "فایل‌های دنبال‌نشده"},
] as const;

function message(error: unknown) {
  const code = String(error);
  return Object.hasOwn(errors, code) ? errors[code] : errors["git-read"];
}

function lineClass(line: string) {
  if (line.startsWith("+")) return "git-review-added";
  if (line.startsWith("-")) return "git-review-removed";
  if (line.startsWith("@@")) return "git-review-hunk";
  return undefined;
}

export function StudioGitReview({projectId, t}: {projectId: string; t: (message: string) => string}) {
  const [results, setResults] = useState<StudioProjectChanges>();
  const [selected, setSelected] = useState<StudioProjectChange>();
  const [patch, setPatch] = useState<StudioReviewPatch>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function load() {
    setBusy(true);
    setError("");
    setSelected(undefined);
    setPatch(undefined);
    try {
      setResults(await invoke<StudioProjectChanges>("list_studio_project_changes", {projectId}));
    } catch (problem) {
      setError(message(problem));
    } finally {
      setBusy(false);
    }
  }

  async function open(change: StudioProjectChange) {
    setBusy(true);
    setError("");
    setSelected(change);
    setPatch(undefined);
    try {
      setPatch(await invoke<StudioReviewPatch>("read_studio_project_patch", {projectId, changeId: change.id}));
    } catch (problem) {
      setError(message(problem));
    } finally {
      setBusy(false);
    }
  }

  return <section className="studio-git-review" aria-labelledby="studio-git-title">
    <div className="studio-project-heading">
      <h3 id="studio-git-title">{t("تغییرات پروژه")}</h3>
      <button type="button" disabled={busy} onClick={() => void load()}>
        {t(results ? "تازه‌سازی تغییرات" : "نمایش تغییرات")}
      </button>
    </div>
    <div role="status">
      {busy && <p>{t("در حال خواندن Git…")}</p>}
      {error && <p className="usage-error">{t(error)}</p>}
      {!busy && results?.changes.length === 0 && !results.truncated && <p>{t("تغییری در این پوشه پیدا نشد.")}</p>}
      {results?.truncated && <p className="hint">{t("بخشی از فهرست تغییرات نمایش داده شده است.")}</p>}
    </div>
    {results?.changes.length ? groups.map(group => {
      const entries = results.changes.filter(change => change.area === group.area);
      if (!entries.length) return null;
      return <div key={group.area}>
        <h4>{t(group.title)}</h4>
        <ul className="studio-project-list">
          {entries.map(change => <li key={change.id}>
            <button type="button" disabled={busy} aria-pressed={selected?.id === change.id} onClick={() => void open(change)}>
              <bdi>{change.path}</bdi><small>{t(statuses[change.status])}</small>
            </button>
          </li>)}
        </ul>
      </div>;
    }) : null}
    {selected && patch && <section className="studio-git-patch" aria-label={t("پیش‌نمایش تغییرات فایل")}>
      <h4><bdi>{selected.path}</bdi></h4>
      {patch.kind === "text"
        ? <>
          <pre dir="ltr" tabIndex={0} aria-label={t("متن تغییرات")}>
            {patch.patch.split("\n").map((line, index) => <span className={lineClass(line)} key={index}>{line}{"\n"}</span>)}
          </pre>
          {patch.truncated && <p className="hint">{t("بخشی از تغییرات این فایل نمایش داده شده است.")}</p>}
        </>
        : <p>{t(descriptions[patch.kind])}</p>}
    </section>}
  </section>;
}
