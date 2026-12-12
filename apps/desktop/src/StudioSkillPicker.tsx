import {useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioSkill, StudioSkillInventory} from "@codex-manager/shared-types";

const origins: Record<StudioSkill["source"], string> = {
  repo: "مخزن پروژه",
  user: "کاربر",
  system: "سیستم",
  admin: "مدیر سیستم",
  unknown: "منبع ناشناخته",
};

const maxSkills = 4;

export function StudioSkillPicker({projectId, profileId, disabled, selected, onChange, onLoading, t}: {
  projectId: string; profileId: string; disabled: boolean; selected: StudioSkill[];
  onChange: (skills: StudioSkill[]) => void; onLoading: (busy: boolean) => void; t: (message: string) => string;
}) {
  const [inventory, setInventory] = useState<StudioSkillInventory>();
  const [expanded, setExpanded] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");

  async function load() {
    setLoading(true);
    onLoading(true);
    setError("");
    try {
      const fresh = await invoke<StudioSkillInventory>("list_studio_skills", {projectId, profileId});
      setInventory(fresh);
      const stillAvailable = selected.filter(skill =>
        fresh.skills.some(item => item.id === skill.id && item.enabled && item.available));
      if (stillAvailable.length !== selected.length) onChange(stillAvailable);
    } catch (problem) {
      setError(String(problem) === "unsupported"
        ? "این نسخهٔ Codex فهرست مهارت‌ها را پشتیبانی نمی‌کند."
        : "خواندن فهرست مهارت‌های این پروژه انجام نشد.");
    } finally {
      setLoading(false);
      onLoading(false);
    }
  }

  function toggle() {
    setExpanded(!expanded);
    if (!expanded && !inventory) void load();
  }

  const search = query.trim().replace(/^\$/, "").toLowerCase();
  const visible = inventory?.skills.filter(skill => (skill.name + " " + skill.description).toLowerCase().includes(search)) ?? [];
  return <div className="studio-skills">
    <button type="button" aria-expanded={expanded} aria-controls="studio-skill-options"
      disabled={disabled || loading} onClick={toggle}>{t("مهارت‌های Codex")}</button>
    {selected.length > 0 && <ul className="studio-skill-selection" aria-label={t("مهارت‌های انتخاب‌شده")}>
      {selected.map(skill => <li key={skill.id}>
        <bdi dir="ltr">${skill.name}</bdi>
        <button type="button" disabled={disabled || loading} aria-label={t("برداشتن مهارت") + " " + skill.name}
          onClick={() => onChange(selected.filter(item => item.id !== skill.id))}>×</button>
      </li>)}
    </ul>}
    {expanded && <section id="studio-skill-options" className="studio-skill-options" aria-label={t("فهرست مهارت‌های Codex")}>
      {loading && <p role="status">{t("در حال خواندن مهارت‌ها…")}</p>}
      {error && <p className="usage-error" role="status">{t(error)}</p>}
      {!loading && <button type="button" disabled={disabled} onClick={() => void load()}>{t("تازه‌سازی مهارت‌ها")}</button>}
      {inventory && <>
        {inventory.skills.length > 0 && <label>
          {t("جست‌وجوی مهارت")}
          <input value={query} onChange={event => setQuery(event.target.value)} />
        </label>}
        {!visible.length && <p className="hint">{t(query ? "مهارتی با این جست‌وجو پیدا نشد." : "مهارتی در این پروژه یا محیط Studio پیدا نشد.")}</p>}
        {(inventory.skipped > 0 || inventory.discoveryErrors > 0) && <p className="hint">{t("برخی مهارت‌ها خارج از محدودهٔ این محیط بودند یا هنگام خواندن در دسترس نبودند.")}</p>}
        <ul className="studio-skill-list">
          {visible.map(skill => {
            const checked = selected.some(item => item.id === skill.id);
            const full = !checked && (selected.length >= maxSkills || selected.some(item => item.name === skill.name));
            return <li key={skill.id}>
              <label>
                <input type="checkbox" checked={checked} disabled={disabled || loading || !skill.enabled || !skill.available || full}
                  onChange={() => onChange(checked ? selected.filter(item => item.id !== skill.id) : [...selected, skill])}/>
                <span>
                  <bdi dir="ltr">${skill.name}</bdi>
                  <small>{t(origins[skill.source])}
                    {skill.external && <> · {t("بیرون از پروژه")}</>}
                    {!skill.enabled && <> · {t("غیرفعال")}</>}
                    {skill.enabled && !skill.available && <> · {t("در دسترس نیست")}</>}
                    {skill.dependencies > 0 && <> · {t("وابستگی ابزار")} <bdi>{skill.dependencies}</bdi></>}
                  </small>
                  {skill.description && <span className="studio-skill-description" dir="auto">{skill.description}</span>}
                </span>
              </label>
            </li>;
          })}
        </ul>
        {selected.length >= maxSkills && <p className="hint">{t("برای هر پیام حداکثر چهار مهارت می‌توانید انتخاب کنید.")}</p>}
      </>}
    </section>}
  </div>;
}
