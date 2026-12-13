// Local advisory routing. No inference, quota, account, price or network inputs.
// Keep the selected model, or use one unambiguous reported default.
export type Preset = "eco" | "balanced" | "deep";
export type ModelPolicy = "manual" | "auto" | Preset;
type Model = {
  model: string;
  isDefault: boolean;
  inputModalities: string[] | null;
  supportedReasoningEfforts: {reasoningEffort: string}[];
};
type Catalog = {models: Model[]; complete: boolean};

export function classifyDraft(prompt: string, extraContext = false): Preset {
  const text = prompt.normalize("NFKC").replace(/[يى]/g,"ی").replace(/ك/g,"ک").replace(/[\u200c\u200d]/g," ").toLowerCase().trim();
  // Complex/risky work wins over simple keywords, even in a short request.
  if (/\b(security|vulnerabilit\w*|architecture|architectural|deadlock|race condition|migration|data loss|authentication|authorization|concurrency|regression|debug|refactor|production|audit)\b/u.test(text)
      || /امنیت|آسیب پذیری|معماری|بن بست|همزمانی|هم زمانی|مهاجرت|از دست رفتن داده|احراز هویت|رفع باگ|دیباگ|بازآرایی|ممیزی|پروداکشن/u.test(text)
      || text.length > 1800) return "deep";
  // A short, explicitly simple task may use Eco. Unknowns stay balanced.
  if (!extraContext && text.length > 0 && text.length <= 280
      && !/\b(implement|fix|develop|write code|test|deploy|database|modify|change|update|rewrite|execute|build|delete)\b/u.test(text)
      && !/پیاده سازی|توسعه|کدنویسی|برنامه نویسی|تست|استقرار|دیتابیس|حذف|ویرایش کد|اصلاح|تغییر|بازنویسی|اجرا|ساخت/u.test(text)
      && (/^(summari[sz]e|translate|format|explain|rename)\b/u.test(text)
        || /^(خلاصه|ترجمه|قالب بندی|توضیح|تغییر نام)/u.test(text))) return "eco";
  return "balanced";
}

const preferences: Record<Preset, readonly string[]> = {
  eco: ["low","minimal","none"],
  balanced: ["medium","high","low","xhigh","minimal","none"],
  deep: ["high","xhigh"],
};

export function recommendRoute(catalog: Catalog | null, preferredModel: string | null, preset: Preset, image: boolean) {
  if (!catalog) return null;
  const candidates = preferredModel === null
    ? catalog.complete ? catalog.models.filter(model => model.isDefault) : []
    : catalog.models.filter(model => model.model === preferredModel);
  if (candidates.length !== 1) return null;
  const model = candidates[0];
  // Automatic choices require known modalities; explicit manual selection
  // can still use the existing native validation for older schemas.
  if (!model.inputModalities?.includes("text")
      || (image && !model.inputModalities.includes("image"))) return null;
  const available = new Set(model.supportedReasoningEfforts.map(option => option.reasoningEffort));
  const effort = preferences[preset].find(level => available.has(level));
  return effort ? {model: model.model, effort} : null;
}
