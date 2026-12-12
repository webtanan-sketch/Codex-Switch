import {useState} from "react";
import type {Settings} from "@codex-manager/shared-types";

interface Props {
  settings: Settings;
  busy: boolean;
  t: (value: string) => string;
  onSave: (settings: Settings, apiKey: string | null, clearKey: boolean) => Promise<boolean>;
  onTestSms: () => void;
  onTestNotification: () => void;
}

export function AutomationSettings({settings, busy, t, onSave, onTestSms, onTestNotification}: Props) {
  const [draft, setDraft] = useState(settings);
  const [apiKey, setApiKey] = useState("");
  const [clearKey, setClearKey] = useState(false);
  async function save() {
    if (await onSave({...settings, ...draft}, apiKey.trim() || null, clearKey)) { setApiKey(""); setClearKey(false); }
  }
  return <section className="panel automation-settings" aria-labelledby="automation-settings-title">
    <h2 id="automation-settings-title">{t("اعلان‌های سهمیه")}</h2>
    <p className="hint">{t("با اتمام سهمیه، حساب فعلی حفظ می‌شود و زمان بازنشانی در جدول مصرف نمایش داده می‌شود.")}</p>
    <label className="check-label"><input type="checkbox" checked={draft.quotaAlertsEnabled} onChange={event => setDraft({...draft, quotaAlertsEnabled: event.target.checked})}/>{t("ارسال اعلان در ویندوز یا پیامک هنگام اتمام سهمیه")}</label>
    <label className="check-label"><input type="checkbox" checked={draft.notificationsEnabled} onChange={event => setDraft({...draft, notificationsEnabled: event.target.checked})}/>{t("اعلان ویندوز")}</label>
    <button disabled={busy} onClick={onTestNotification}>{t("آزمایش اعلان ویندوز")}</button>
    <h3>{t("پیامک IPPanel")}</h3>
    <label className="check-label"><input type="checkbox" checked={draft.smsEnabled} onChange={event => setDraft({...draft, smsEnabled: event.target.checked})}/>{t("ارسال پیامک IPPanel")}</label>
    <div className="sms-fields">
      <label>{t("کلید API پنل پیامک")}<input type="password" autoComplete="new-password" dir="ltr" value={apiKey} maxLength={512} placeholder={settings.smsConfigured ? t("کلید ذخیره شده؛ برای حفظ آن خالی بگذارید") : t("کلید API را وارد کنید")} onChange={event => { setApiKey(event.target.value); setClearKey(false); }}/></label>
      <label>{t("سرشمارهٔ فرستنده")}<input dir="ltr" type="tel" value={draft.smsFrom ?? ""} placeholder="+983000505" onChange={event => setDraft({...draft, smsFrom: event.target.value || null})}/></label>
      <label>{t("شمارهٔ گیرنده")}<input dir="ltr" type="tel" value={draft.smsRecipient ?? ""} placeholder="+989120000000" onChange={event => setDraft({...draft, smsRecipient: event.target.value || null})}/></label>
    </div>
    <p className="hint">{t("شماره‌ها را با کد کشور و + وارد کنید. کلید با حساب ویندوز شما رمزگذاری می‌شود. ارسال پیامک از اعتبار پنل شما مصرف می‌کند.")}</p>
    {settings.smsConfigured && <label className="check-label"><input type="checkbox" checked={clearKey} onChange={event => { setClearKey(event.target.checked); setDraft({...draft, smsEnabled: false}); setApiKey(""); }}/>{t("حذف کلید ذخیره‌شده")}</label>}
    <div className="actions"><button className="primary" disabled={busy} onClick={() => void save()}>{t("ذخیرهٔ تنظیمات اعلان")}</button><button disabled={busy || !settings.smsEnabled || !settings.smsConfigured} onClick={onTestSms}>{t("ارسال پیامک آزمایشی با تنظیمات ذخیره‌شده")}</button></div>
  </section>;
}
