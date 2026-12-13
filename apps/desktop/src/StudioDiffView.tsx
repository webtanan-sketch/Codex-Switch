import {useMemo, useState} from "react";
import {parseStudioDiff} from "./studio-diff";

type Props = {source: string; label: string; t: (message: string) => string};

export function StudioDiffView({source, label, t}: Props) {
  const rows = useMemo(() => parseStudioDiff(source), [source]);
  const [copied, setCopied] = useState<string>();
  const [copyError, setCopyError] = useState(false);
  const added = rows.filter(row => row.kind === "added").length;
  const removed = rows.filter(row => row.kind === "removed").length;

  async function copy() {
    setCopyError(false);
    try {
      await navigator.clipboard.writeText(source);
      setCopied(source);
    } catch {
      setCopyError(true);
    }
  }

  return <div className="studio-diff-view">
    <div className="studio-diff-toolbar">
      <div className="studio-diff-counts">
        <span className="studio-diff-add-count"><bdi>+{added}</bdi> {t("خط اضافه‌شده")}</span>
        <span className="studio-diff-remove-count"><bdi>−{removed}</bdi> {t("خط حذف‌شده")}</span>
        <small>{t("در پیش‌نمایش")}</small>
      </div>
      <button type="button" disabled={!source} onClick={() => void copy()}>
        {t(copied === source ? "متن تغییرات کپی شد" : "کپی متن تغییرات")}
      </button>
    </div>
    <pre className="studio-diff-source" dir="ltr" tabIndex={0} aria-label={label}>{rows.map((row,index) =>
      <span className={`studio-diff-row is-${row.kind}`} key={index}
        data-old-line={row.oldLine ?? ""} data-new-line={row.newLine ?? ""}>{row.text}{"\n"}</span>)}</pre>
    {copyError && <p className="hint" role="status">{t("کپی انجام نشد؛ متن کد را انتخاب کنید.")}</p>}
  </div>;
}
