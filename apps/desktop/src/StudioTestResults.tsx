import type {StudioTestOutcome, StudioTestOutput, StudioTestRunner} from "@codex-manager/shared-types";

const runners: Record<StudioTestRunner, string> = {
  rust: "Rust",
  nodeSpec: "Node.js · spec",
  nodeTap: "Node.js · TAP",
  pytest: "pytest",
};
const outcomes: [StudioTestOutcome, string][] = [
  ["passed", "موفق"],
  ["failed", "ناموفق"],
  ["errors", "خطا"],
  ["skipped", "ردشده بدون اجرا"],
  ["cancelled", "لغوشده"],
  ["todo", "تکمیل‌نشده"],
  ["expectedFailures", "شکست مورد انتظار"],
  ["unexpectedPasses", "موفقیت غیرمنتظره"],
  ["measured", "بنچمارک اجراشده"],
  ["filtered", "خارج از انتخاب"],
  ["warnings", "هشدار"],
];

export function StudioTestResults({output, t}: {output: StudioTestOutput; t: (message: string) => string}) {
  const rows = Object.entries(output.summaries) as [StudioTestRunner, NonNullable<StudioTestOutput["summaries"][StudioTestRunner]>][];
  return <section className="studio-test-results" aria-label={t("نتایج گزارش‌شدهٔ آزمون‌ها")}>
    <h5>{t("نتایج گزارش‌شدهٔ آزمون‌ها")}</h5>
    {rows.map(([runner, {reports, counts}]) => <div key={runner}>
      <p><bdi dir="ltr">{runners[runner]}</bdi>{reports > 1 && <> · <bdi>{reports}</bdi> {t("گزارش آزمون")}</>}</p>
      <dl>
        {outcomes.filter(([outcome]) => counts[outcome] || outcome === "passed" || outcome === "failed").map(([outcome, label]) => (
          <div key={outcome}>
            <dt>{t(label)}</dt>
            <dd className={(outcome === "failed" || outcome === "errors") && counts[outcome] ? "usage-error" : undefined}>
              <bdi>{counts[outcome] ?? 0}</bdi>
            </dd>
          </div>
        ))}
      </dl>
    </div>)}
    {output.details.length > 0 && <details>
      <summary>{t("جزئیات ثبت‌شدهٔ خطاها")}</summary>
      <ul>{output.details.map(detail => <li key={detail}><code dir="auto">{detail}</code></li>)}</ul>
    </details>}
    {output.detailsLimited && <p className="hint">{t("فقط بخشی از جزئیات خطا در این خلاصه نمایش داده شده است.")}</p>}
  </section>;
}
