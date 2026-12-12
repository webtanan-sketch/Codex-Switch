import {useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioApprovalPolicy, StudioConfigSource, StudioConfigurationReport, StudioSandboxMode} from "@codex-manager/shared-types";

const sources: Record<StudioConfigSource, string> = {
  packagedDefaults: "پیش‌فرض Codex",
  mdm: "مدیریت دستگاه",
  system: "تنظیمات سیستم",
  enterpriseManaged: "مدیریت سازمانی",
  user: "محیط خصوصی Studio",
  project: "پروژه",
  sessionFlags: "گزینه‌های اجرای Studio",
  legacyManagedConfigTomlFromFile: "فایل مدیریت قدیمی",
  legacyManagedConfigTomlFromMdm: "مدیریت قدیمی دستگاه",
  unknown: "منبع ناشناخته",
};
const sandboxModes: Record<StudioSandboxMode, string> = {
  "read-only": "فقط‌خواندنی",
  "workspace-write": "نوشتن در فضای کاری",
  "danger-full-access": "دسترسی کامل",
};
const approvalPolicies: Record<StudioApprovalPolicy, string> = {
  never: "بدون درخواست تأیید",
  "on-request": "در صورت درخواست",
  untrusted: "برای فرمان‌های نامطمئن",
  "on-failure": "پس از خطا",
  granular: "موردی بر اساس نوع عملیات",
};
const sandboxReadiness = {ready: "آماده", notConfigured: "راه‌اندازی نشده", updateRequired: "به به‌روزرسانی نیاز دارد", unknown: "نامشخص"};

export function StudioCompatibility({projectId, profileId, disabled, onBusyChange, t}: {
  projectId: string; profileId: string; disabled: boolean; onBusyChange: (busy: boolean) => void; t: (value: string) => string;
}) {
  const [report, setReport] = useState<StudioConfigurationReport>();
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");

  async function load() {
    setOpen(true);
    setBusy(true);
    onBusyChange(true);
    setReport(undefined);
    setProblem("");
    try {
      setReport(await invoke<StudioConfigurationReport>("inspect_studio_configuration", {projectId, profileId}));
    } catch (error) {
      setProblem(String(error) === "unsupported" ? "این نسخهٔ Codex از خواندن تنظیمات پشتیبانی نمی‌کند."
        : "خواندن تنظیمات این پروژه در Codex انجام نشد.");
    } finally {
      setBusy(false);
      onBusyChange(false);
    }
  }

  function reportStatus(status: "unsupported" | "unavailable") {
    return t(status === "unsupported" ? "این بررسی در این نسخه پشتیبانی نمی‌شود." : "نتیجهٔ این بررسی در دسترس نبود.");
  }

  return <section className="studio-compatibility" aria-label={t("سازگاری Codex")}>
    <button type="button" disabled={busy || disabled} aria-expanded={open} aria-controls="studio-compatibility-report"
      onClick={() => open ? setOpen(false) : void load()}>{t("سازگاری Codex")}</button>
    <div id="studio-compatibility-report" hidden={!open}>
      {busy && <p role="status">{t("در حال خواندن تنظیمات Codex…")}</p>}
      {problem && <p role="status" className="usage-error">{t(problem)}</p>}
      {!busy && <button type="button" disabled={disabled} onClick={() => void load()}>{t("تازه‌سازی تنظیمات Codex")}</button>}
      {report && <>
        <dl className="studio-compat-summary">
          <div><dt>{t("مدل پیکربندی‌شده")}</dt><dd><bdi>{report.model ?? t("پیش‌فرض Codex")}</bdi></dd></div>
          <div><dt>{t("ارائه‌دهندهٔ مدل")}</dt><dd><bdi>{report.provider ?? t("پیش‌فرض Codex")}</bdi></dd></div>
          <div><dt>{t("حالت sandbox در تنظیمات")}</dt><dd>{t(report.configuredSandbox ? sandboxModes[report.configuredSandbox] : "نامشخص")}</dd></div>
          <div><dt>{t("تأیید در تنظیمات")}</dt><dd>{t(report.configuredApproval ? approvalPolicies[report.configuredApproval] : "نامشخص")}</dd></div>
          <div><dt>{t("آمادگی sandbox ویندوز")}</dt>
            <dd>{report.windowsSandbox.status === "ready" ? t(sandboxReadiness[report.windowsSandbox.value]) : reportStatus(report.windowsSandbox.status)}</dd></div>
        </dl>
        <details>
          <summary>{t("منابع تنظیمات و سیاست سازمانی")}</summary>
          <ul>{report.layers.items.map((layer, index) => <li key={index}>{t(sources[layer.source])} · {t(layer.active ? "فعال" : "غیرفعال")}</li>)}</ul>
          {report.layers.limited && <p className="hint">{t("بخشی از فهرست به دلیل طول زیاد نمایش داده نشده است.")}</p>}
          {report.requirements.status === "ready" ? <>
            <p>{t(report.requirements.value.managed ? "سیاست سازمانی شناسایی شد." : "سیاست سازمانی گزارش نشد.")}</p>
            {report.requirements.value.sandboxModes !== null && <p>{t("حالت‌های sandbox مجاز")} · {
              report.requirements.value.sandboxModes.map(mode => t(sandboxModes[mode])).join(" · ") || t("هیچ‌کدام")}</p>}
            {report.requirements.value.approvalPolicies !== null && <p>{t("حالت‌های تأیید مجاز")} · {
              report.requirements.value.approvalPolicies.map(mode => t(approvalPolicies[mode])).join(" · ") || t("هیچ‌کدام")}</p>}
            {report.requirements.value.allowLocal === false && <p className="usage-error">{t("سیاست سازمانی اجرای محلی را مسدود کرده است.")}</p>}
          </> : <p>{reportStatus(report.requirements.status)}</p>}
        </details>
        <details>
          <summary>{t("سرورهای MCP در تنظیمات")}{report.mcp.items.length > 0 && <> · <bdi>{report.mcp.items.length}</bdi></>}</summary>
          <p className="hint">{t("این بررسی وضعیت ثبت‌شده در تنظیمات را نشان می‌دهد.")}</p>
          {report.mcp.items.length > 0 ? <ul>
            {report.mcp.items.map(server => <li key={server.name}>
              <bdi dir="ltr">{server.name}</bdi> · {t(server.enabled ? "فعال" : "غیرفعال")}
              {server.required && <> · {t("الزامی")}</>}
              <> · <bdi dir="ltr">{server.transport === "unknown" ? t("نامشخص") : server.transport}</bdi></>
              {server.source && <> · {t(sources[server.source])}</>}
            </li>)}
          </ul> : <p>{t("سرور MCP در تنظیمات مؤثر پیدا نشد.")}</p>}
          {report.mcp.limited && <p className="hint">{t("بخشی از فهرست به دلیل طول زیاد نمایش داده نشده است.")}</p>}
        </details>
        <details>
          <summary>{t("فایل‌های راهنما، Rules و Hooks")}</summary>
          <p className="hint">{t("فایل‌های روی دیسک در پوشهٔ انتخاب‌شده و محیط خصوصی Studio")}</p>
          {report.sources.map(source => <div key={source.scope}>
            <h4>{t(source.scope === "studio" ? "محیط خصوصی Studio" : "پوشهٔ انتخاب‌شدهٔ پروژه")}</h4>
            <p>{t("فایل راهنمای پیدا‌شده")} · <bdi>{source.instructions ?? t("پیدا نشد")}</bdi></p>
            {!source.readable ? <p>{t("پوشهٔ Rules قابل خواندن نبود.")}</p> : source.rules.items.length > 0 ? <ul>
              {source.rules.items.map(file => <li key={file}><bdi dir="ltr">{file}</bdi></li>)}
            </ul> : <p>{t("فایل Rules پیدا نشد.")}</p>}
            {source.rules.limited && <p className="hint">{t("بخشی از فهرست به دلیل طول زیاد نمایش داده نشده است.")}</p>}
          </div>)}
          {report.hooks.status === "ready" ? <dl className="studio-compat-summary">
            <div><dt>{t("Hooks در تنظیمات")}</dt><dd>{t(report.hooksEnabled === null ? "نامشخص" : report.hooksEnabled ? "فعال" : "غیرفعال")}</dd></div>
            <div><dt>{t("هوک‌های فعال گزارش‌شده")}</dt><dd>{report.hooks.value.enabled}</dd></div>
            <div><dt>{t("هوک‌های غیرفعال گزارش‌شده")}</dt><dd>{report.hooks.value.disabled}</dd></div>
            {report.hooks.value.errors > 0 && <div><dt>{t("خطاهای خواندن Hooks")}</dt><dd>{report.hooks.value.errors}</dd></div>}
            {report.hooks.value.warnings > 0 && <div><dt>{t("هشدارهای Hooks")}</dt><dd>{report.hooks.value.warnings}</dd></div>}
          </dl> : <p>Hooks · {reportStatus(report.hooks.status)}</p>}
        </details>
      </>}
    </div>
  </section>;
}
