import {useState, type FormEvent} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioProjectSearchResults, StudioSearchHit} from "@codex-manager/shared-types";

type SearchMode = "text" | "path";
type Translate = (message: string) => string;

const sourceLabels: Record<StudioSearchHit["source"], string> = {
  tracked: "زیر نظر Git",
  untracked: "خارج از فهرست Git",
  local: "فایل محلی",
};

const errors: Record<string, string> = {
  "search-query": "عبارت جست‌وجو را در یک خط و مسیرهای مستثنا را نسبت به پوشهٔ پروژه وارد کنید.",
  "search-protected": "این پوشه در محدودهٔ داده‌های خصوصی Studio است.",
  "search-read": "خواندن فایل‌های پروژه انجام نشد.",
  moved: "مسیر پروژه تغییر کرده است. پوشه را دوباره انتخاب کنید.",
  busy: "جست‌وجوی دیگری در حال انجام است.",
};

export function StudioProjectSearch({projectId, t}: {projectId: string; t: Translate}) {
  const [term, setTerm] = useState("");
  const [mode, setMode] = useState<SearchMode>("text");
  const [matchCase, setMatchCase] = useState(false);
  const [exclude, setExclude] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [results, setResults] = useState<StudioProjectSearchResults>();

  async function search(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!term.trim() || busy) return;
    setBusy(true);
    setError("");
    setResults(undefined);
    try {
      setResults(await invoke<StudioProjectSearchResults>("search_studio_project", {
        projectId, query: {term, mode, matchCase, exclude: exclude.split("\n").map(path => path.trim()).filter(Boolean)},
      }));
    } catch (problem) {
      const code = String(problem);
      setError(Object.hasOwn(errors, code) ? errors[code] : errors["search-read"]);
    } finally {
      setBusy(false);
    }
  }

  return <details className="studio-project-search">
    <summary>{t("جست‌وجوی محلی پروژه")}</summary>
    <form onSubmit={event => void search(event)}>
      <label>{t("جست‌وجو در")}
        <select value={mode} disabled={busy} onChange={event => setMode(event.target.value as SearchMode)}>
          <option value="text">{t("متن فایل‌ها")}</option>
          <option value="path">{t("مسیر فایل‌ها")}</option>
        </select>
      </label>
      <label>{t("عبارت جست‌وجو")}
        <input type="search" dir="auto" maxLength={128} value={term} disabled={busy}
          onChange={event => setTerm(event.target.value)}/>
      </label>
      <label className="studio-attachment-consent">
        <input type="checkbox" checked={matchCase} disabled={busy} onChange={event => setMatchCase(event.target.checked)}/>
        {t("حساس به بزرگی و کوچکی حروف")}
      </label>
      <details>
        <summary>{t("مسیرهای مستثنا")}</summary>
        <label>{t("هر مسیر نسبی در یک خط")}
          <textarea dir="ltr" rows={3} maxLength={4096} value={exclude} disabled={busy}
            onChange={event => setExclude(event.target.value)}/>
        </label>
      </details>
      <button className="primary" type="submit" disabled={busy || !term.trim()}>{t("جست‌وجوی فایل‌ها")}</button>
    </form>
    <div role="status">
      {busy && <p>{t("در حال جست‌وجوی محلی…")}</p>}
      {error && <p className="usage-error">{t(error)}</p>}
      {results && <>
        <p>{t("فایل‌های نتیجه")} <bdi>{results.files.length}</bdi> · {t("فایل‌های بررسی‌شده")} <bdi>{results.inspected}</bdi>
          {results.skipped > 0 && <> · {t("فایل‌های کنار گذاشته‌شده")} <bdi>{results.skipped}</bdi></>}
        </p>
        {results.limited && <p className="hint">{t("نتیجه محدود است. عبارت را دقیق‌تر کنید یا پوشه‌هایی را مستثنا کنید.")}</p>}
        {!results.gitInventory && <p className="hint">{t("نتایج از فهرست محلی فایل‌ها خوانده شدند.")}</p>}
        {results.files.length === 0 && <p>{t("فایلی مطابق عبارت پیدا نشد.")}</p>}
      </>}
    </div>
    {results && results.files.length > 0 && <ul className="studio-search-results">
      {results.files.map(file => <li key={file.path}>
        <details>
          <summary><bdi dir="ltr">{file.path}</bdi> · {t(sourceLabels[file.source])}</summary>
          <dl className="studio-search-metadata">
            <dt>{t("اندازهٔ فایل")}</dt><dd><bdi>{file.size.toLocaleString()}</bdi> {t("بایت")}</dd>
            {file.modifiedAt !== null && <><dt>{t("آخرین تغییر")}</dt><dd><bdi>{new Date(file.modifiedAt * 1000).toLocaleString()}</bdi></dd></>}
            {file.sha256 && <><dt>SHA-256</dt><dd><bdi dir="ltr">{file.sha256}</bdi></dd></>}
          </dl>
        </details>
        {file.lines.length > 0 && <ol className="studio-search-lines" aria-label={t("خط‌های منطبق")}>
          {file.lines.map(line => <li key={line.number}>
            <span>{t("خط")} <bdi>{line.number}</bdi></span><pre dir="auto">{line.excerpt}</pre>
          </li>)}
        </ol>}
        {file.moreLines && <p className="hint">{t("فقط بخشی از خط‌های منطبق نمایش داده شده‌اند.")}</p>}
      </li>)}
    </ul>}
  </details>;
}
