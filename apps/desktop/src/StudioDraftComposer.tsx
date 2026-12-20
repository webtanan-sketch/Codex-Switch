import {useEffect, useMemo, useRef, useState, type ClipboardEvent, type DragEvent, type FormEvent, type ReactNode} from "react";
import {invoke} from "@tauri-apps/api/core";
import type {StudioDeferredDraft, StudioDraft, StudioDraftAttachment, StudioDraftTarget, StudioModelCatalog as NativeModelCatalog, StudioModelChoice, StudioSkill, StudioSubmissionOptions} from "@codex-manager/shared-types";
import {StudioSkillPicker} from "./StudioSkillPicker";
import {StudioModelCatalog} from "./StudioModelCatalog";
import {classifyDraft, recommendRoute, type ModelPolicy} from "./studio-model-policy";
import {StudioIcon} from "./StudioIcon";
import {measurePrompt,MAX_PROMPT_BYTES,MAX_PROMPT_CODE_UNITS} from "./studio-context";
import {canImportWorkflow,type WorkflowTransfer} from "./studio-workflow-transfer";

const MAX_FILE_BATCH = 4;
const MAX_BROWSER_BYTES = 8 * 1024 * 1024;

const messages: Record<string, string> = {
  "attachment-format": "قالب فایل پشتیبانی نمی‌شود. تصویر PNG، JPEG یا WebP یا فایل متنی UTF-8 انتخاب کنید.",
  "attachment-limit": "اندازهٔ فایل، ابعاد تصویر یا تعداد پیوست‌ها از حد مجاز بیشتر است.",
  "attachment-path": "فایل در دسترس نیست یا در مسیر محافظت‌شده قرار دارد.",
  "attachment-consent": "پیش از ارسال، اشتراک‌گذاری پیوست‌های بیرون از پروژه را تأیید کنید.",
  "draft-conflict": "پیش‌نویس از جای دیگری تغییر کرده است. پیش از ارسال آن را دوباره باز کنید.",
  "draft-storage": "خواندن یا ذخیرهٔ پیش‌نویس انجام نشد.",
};

export function studioDraftError(error: unknown) {
  const code = String(error);
  return Object.hasOwn(messages, code) ? messages[code] : undefined;
}

function readFile(file: File): Promise<{name: string; data: string}> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result !== "string" || !reader.result.startsWith("data:") || !reader.result.includes(";base64,")) {
        reject("attachment-format");
        return;
      }
      resolve({name: file.name || "pasted-image.png", data: reader.result.slice(reader.result.indexOf(",") + 1)});
    };
    reader.onerror = reader.onabort = () => reject("attachment-path");
    reader.readAsDataURL(file);
  });
}

export function StudioDraftComposer({projectId, profileId, threadId, disabled, sendDisabled = false, sendBlocked = false, stopControl, fullAccess, onFullAccessChange, workspaceWrite, onWorkspaceWriteChange, onSend, onSteer, onDeferred, onBusyChange, t, renew,workflowTransfer,workflowDestination,onWorkflowImported}: {
  projectId: string; profileId: string; threadId: string | null; disabled: boolean;
  sendDisabled?: boolean; sendBlocked?: boolean; stopControl?: ReactNode;
  onSteer?: (revision: number) => Promise<void>;
  onDeferred: () => void;
  fullAccess: boolean; onFullAccessChange: (enabled: boolean) => void;
  workspaceWrite: boolean; onWorkspaceWriteChange: (enabled: boolean) => void;
  onSend: (prompt: string, options: StudioSubmissionOptions) => Promise<boolean>;
  onBusyChange: (busy: boolean) => void; t: (message: string) => string; renew?: () => void;
  workflowTransfer:WorkflowTransfer|null;workflowDestination:string;onWorkflowImported:(value:WorkflowTransfer)=>void;
}) {
  const target: StudioDraftTarget = useMemo(() => ({projectId, profileId, threadId}), [profileId, projectId, threadId]);
  const [prompt, setPrompt] = useState("");
  const [files, setFiles] = useState<StudioDraftAttachment[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [reloadDraft, setReloadDraft] = useState(0);
  const [busy, setBusy] = useState(false);
  const [consent, setConsent] = useState(false);
  const [reviewChanges, setReviewChanges] = useState(false);
  const [retainCommandLogs, setRetainCommandLogs] = useState(false);
  const [skills, setSkills] = useState<StudioSkill[]>([]);
  const [modelChoice, setModelChoice] = useState<StudioModelChoice | null>(null);
  const [modelCatalog, setModelCatalog] = useState<NativeModelCatalog | null>(null);
  const [modelLoading, setModelLoading] = useState(false);
  const [modelPolicy, setModelPolicy] = useState<ModelPolicy>("manual");
  const [skillsLoading, setSkillsLoading] = useState(false);
  const [shareExternalSkills, setShareExternalSkills] = useState(false);
  const [budgetText, setBudgetText] = useState("");
  const [error, setError] = useState("");
  const [dragging, setDragging] = useState(false);
  const [deferredNotice, setDeferredNotice] = useState("");
  const [workflowNotice,setWorkflowNotice]=useState("");
  const revision = useRef(0);
  const savedPrompt = useRef("");
  // Persist completion must trigger a render when the user clears a draft.
  const [persistedEmpty,setPersistedEmpty]=useState(false);
  const writeQueue = useRef(Promise.resolve());
  const submitting = useRef(false);
  const modelOptions = useRef<HTMLDetailsElement>(null);
  const footprint=useMemo(()=>measurePrompt(prompt),[prompt]);
  const tooLong = !footprint.fits;
  const hasExternal = files.some(file => file.external);
  const hasExternalSkills = skills.some(skill => skill.external);
  const shareBlocked = (hasExternal && !consent) || (hasExternalSkills && !shareExternalSkills);
  const budgetValue = budgetText.trim().replace(/[۰-۹٠-٩]/g, digit => String(digit.charCodeAt(0) & 15));
  const tokenBudget = budgetValue ? Number(budgetValue) : null;
  const badBudget = tokenBudget !== null && (!/^\d+$/.test(budgetValue) || !Number.isSafeInteger(tokenBudget) || tokenBudget < 1);
  const locked = !loaded || busy || disabled;
  const preset = modelPolicy === "auto"
    ? classifyDraft(prompt, files.length > 0 || skills.length > 0 || fullAccess || workspaceWrite || reviewChanges)
    : modelPolicy === "manual" ? null : modelPolicy;
  const effectiveModelChoice = preset
    ? recommendRoute(modelCatalog, modelChoice?.model ?? null, preset, files.some(file => file.kind === "image"))
    : modelChoice;
  const listedManualModel = modelCatalog?.models.find(row => row.model === modelChoice?.model);
  const manualUnavailable = modelPolicy === "manual" && modelChoice !== null &&
    (!listedManualModel || !listedManualModel.supportedReasoningEfforts.some(option => option.reasoningEffort === modelChoice.effort)
      || (listedManualModel.inputModalities !== null &&
        (!listedManualModel.inputModalities.includes("text") ||
         (files.some(file => file.kind === "image") && !listedManualModel.inputModalities.includes("image")))));
  const modelBlocked = !sendDisabled && (modelLoading || manualUnavailable || (preset !== null && effectiveModelChoice === null));
  const canSubmit = !sendBlocked && !locked && !skillsLoading && !tooLong && !badBudget && !shareBlocked && !modelBlocked
    && (sendDisabled ? Boolean(onSteer && prompt.trim() && !files.length && !skills.length)
      : Boolean(prompt.trim() || files.length));

  useEffect(() => {
    let active = true;
    void invoke<StudioDraft>("read_studio_draft", {target}).then(draft => {
      if (!active) return;
      revision.current = draft.revision;
      savedPrompt.current = draft.prompt;
      setPersistedEmpty(draft.prompt==="");
      setPrompt(draft.prompt);
      setFiles(draft.attachments);
      setLoaded(true);
    }).catch(problem => {
      if (active) setError(studioDraftError(problem) ?? messages["draft-storage"]);
    });
    return () => { active = false; };
  }, [target, reloadDraft]);

  useEffect(() => {
    onBusyChange(busy || skillsLoading || modelLoading);
    return () => onBusyChange(false);
  }, [busy, onBusyChange, skillsLoading, modelLoading]);

  function persist(text: string) {
    const task = writeQueue.current.then(async () => {
      if (savedPrompt.current === text) return;
      revision.current = await invoke<number>("save_studio_draft", {target, revision: revision.current, prompt: text});
      savedPrompt.current = text;
      setPersistedEmpty(text==="");
    });
    writeQueue.current = task.catch(() => {});
    return task;
  }

  useEffect(() => {
    if (!loaded || tooLong || busy) return;
    let active = true;
    const timer = setTimeout(() => {
      if (submitting.current) return;
      void persist(prompt).catch(problem => {
        if (active) setError(studioDraftError(problem) ?? messages["draft-storage"]);
      });
    }, 350);
    return () => { active = false; clearTimeout(timer); };
  }, [loaded, prompt, target, tooLong, busy]);

  const canImport=canImportWorkflow(workflowTransfer,projectId,threadId,prompt,persistedEmpty?"":"nonempty",files.length,skills.length,
    locked||sendDisabled||sendBlocked||fullAccess||reviewChanges||skillsLoading||modelLoading);
  async function importWorkflow(){
    if(!workflowTransfer||!canImport||submitting.current)return;
    const transfer=workflowTransfer;
    submitting.current=true;setBusy(true);setError("");setWorkflowNotice("");
    try{
      await writeQueue.current;
      if(savedPrompt.current!=="")throw Error("draft-conflict");
      const next=await invoke<number>("stage_studio_workflow_draft",{target,source:transfer.source,revision:revision.current,prompt:transfer.prompt});
      if(next!==revision.current+1)throw Error("draft-conflict");
      revision.current=next;savedPrompt.current=transfer.prompt;setPersistedEmpty(false);setPrompt(transfer.prompt);
      onWorkflowImported(transfer);setWorkflowNotice("دستور در پیش‌نویس ذخیره شد؛ برای اجرا آن را بررسی و ارسال کنید.");
    }catch{
      setError("انتقال دستور انجام نشد؛ نسخه‌ها، پیش‌نیازها و خالی بودن پیش‌نویس را بررسی کنید.");
    }finally{submitting.current=false;setBusy(false);}
  }

  async function changeFiles(operation: () => Promise<StudioDraft | null>) {
    if (locked) return;
    setBusy(true);
    setError("");
    try {
      const updated = await operation();
      if (updated) {
        setFiles(updated.attachments);
        setConsent(false);
      }
    } catch (problem) {
      setError(studioDraftError(problem) ?? messages["draft-storage"]);
    } finally {
      setBusy(false);
    }
  }

  function addBrowserFiles(items: FileList) {
    const local = Array.from(items);
    if (!local.length || locked) return;
    if (files.length + local.length > MAX_FILE_BATCH
      || local.reduce((total, file) => total + file.size, 0) > MAX_BROWSER_BYTES) {
      setError(messages["attachment-limit"]);
      return;
    }
    void changeFiles(async () => {
      const data = await Promise.all(local.map(readFile));
      return invoke<StudioDraft>("add_studio_attachments", {target, files: data});
    });
  }

  function drop(event: DragEvent) {
    event.preventDefault();
    setDragging(false);
    addBrowserFiles(event.dataTransfer.files);
  }

  function paste(event: ClipboardEvent) {
    if (!event.clipboardData.files.length) return;
    event.preventDefault();
    addBrowserFiles(event.clipboardData.files);
  }

  // Queueing never carries access, skills, attachments, or budget grants.
  // Normal send stays an explicit, independently validated action.
  async function defer() {
    if (submitting.current || locked || tooLong || !prompt.trim() || files.length || skills.length) return;
    submitting.current = true;
    setBusy(true);
    setError("");
    setDeferredNotice("");
    try {
      await persist(prompt);
      await invoke<string>("defer_studio_draft", {target, revision: revision.current});
      setDeferredNotice("پیش‌نویس به صف بررسی اضافه شد؛ هنوز ارسال نشده است.");
      onDeferred();
    } catch (problem) {
      setError(String(problem) === "queue-invalid"
        ? "ثبت در صف ممکن نیست؛ پیش‌نویس تغییر کرده، تکراری است یا ظرفیت تکمیل شده است."
        : studioDraftError(problem) ?? messages["draft-storage"]);
    } finally {
      submitting.current = false;
      setBusy(false);
    }
  }

  async function runDeferred() {
    if (submitting.current || !canSubmit || sendDisabled || fullAccess || reviewChanges
      || files.length || skills.length || !prompt.trim()) return;
    submitting.current = true;
    setBusy(true);
    setError("");
    setDeferredNotice("");
    try {
      await persist(prompt);
      const items = await invoke<StudioDeferredDraft[]>("list_studio_deferred_drafts", {projectId,profileId});
      const item = items.find(row => row.threadId === threadId && row.draftRevision === revision.current
        && row.unchangedTextOnly && !row.scopeHasUnfinishedTurn && !row.threadHasUnresolvedSteering);
      if (!item) {
        setError("پیش‌نویس آمادهٔ اجرا در صف پیدا نشد؛ وضعیت صف را بررسی کنید.");
        return;
      }
      const accepted = await onSend(prompt, {attachmentIds:[],shareExternal:false,reviewChanges:false,
        skillIds:[],shareExternalSkills:false,tokenBudget,retainCommandLogs,deferredId:item.id,
        ...(effectiveModelChoice ? {modelChoice:effectiveModelChoice} : {})});
      if (accepted) setRetainCommandLogs(false);
    } catch (problem) {
      setError(studioDraftError(problem) ?? messages["draft-storage"]);
    } finally {
      onDeferred();
      submitting.current = false;
      setBusy(false);
    }
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (submitting.current || !canSubmit) return;
    submitting.current = true;
    setBusy(true);
    setError("");
    try {
      await persist(prompt);
      if (sendDisabled) {
        if (!onSteer) return;
        // The journal/IPC owns clearing. Always reload the authoritative
        // encrypted draft; never overwrite it with an old local revision.
        try {
          await onSteer(revision.current);
        } finally {
          setLoaded(false);
          setReloadDraft(value => value + 1);
        }
      } else {
        const accepted = await onSend(prompt, {attachmentIds: files.map(file => file.id), shareExternal: consent, reviewChanges: !fullAccess && !workspaceWrite && reviewChanges,
          ...(workspaceWrite ? {workspaceWrite:true} : {}),
          ...(fullAccess ? {fullAccess:true} : {}),
          skillIds: skills.map(skill => skill.id), shareExternalSkills, tokenBudget, retainCommandLogs,
          ...(effectiveModelChoice ? {modelChoice:effectiveModelChoice} : {})});
        if (accepted) setRetainCommandLogs(false);
      }
    } catch (problem) {
      setError(studioDraftError(problem) ?? messages["draft-storage"]);
    } finally {
      submitting.current = false;
      setBusy(false);
    }
  }

  return <form className={dragging ? "studio-composer is-dragging" : "studio-composer"} onSubmit={submit}
    onDragOver={event => {
      if (!event.dataTransfer.types.includes("Files")) return;
      event.preventDefault();
      if (!locked) setDragging(true);
    }}
    onDragLeave={event => {
      if (!(event.relatedTarget instanceof Node) || !event.currentTarget.contains(event.relatedTarget)) setDragging(false);
    }}
    onDrop={drop} onPaste={paste}>
    {renew && <button type="button" disabled={locked} onClick={renew}>{t("تمدید ورود Studio")}</button>}
    {workflowTransfer&&<div className="studio-workflow-transfer">
      <strong>{t("انتقال دستور به پیش‌نویس")}</strong>
      <small>{t("حساب مقصد:")} <bdi>{workflowDestination}</bdi> · <bdi>{workflowTransfer.source.taskId}</bdi></small>
      <p className="hint">{t("فقط گفت‌وگوی جدید با پیش‌نویس کاملاً خالی، بدون پیوست، مهارت یا دسترسی کامل. انتقال به معنی اجرا نیست.")}</p>
      <button type="button" disabled={!canImport} onClick={()=>void importWorkflow()}>{t("انتقال و ذخیرهٔ دستور")}</button>
    </div>}
    {workflowNotice&&<div className="hint" role="status"><p>{t(workflowNotice)}</p>
      <p>{t("برای ثبت ارتباط اجرای وظیفه، دستور را بدون ویرایش و فقط با دسترسی خواندنی ارسال کنید. ویرایش متن آن را به گفت‌وگوی عادی تبدیل می‌کند.")}</p></div>}
    <label className="sr-only" htmlFor="studio-prompt">{t("پیام شما")}</label>
    <textarea id="studio-prompt" rows={2} dir="auto" value={prompt} maxLength={MAX_PROMPT_CODE_UNITS}
      aria-describedby="studio-compose-help studio-compose-keys studio-prompt-footprint"
      placeholder={t("دستور یا پیام خود را بنویسید…")}
      onKeyDown={event => {
        if (event.key !== "Enter" || event.shiftKey || event.ctrlKey || event.altKey || event.metaKey
          || event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
        event.preventDefault();
        if (canSubmit) event.currentTarget.form?.requestSubmit();
      }}
      disabled={!loaded || disabled || busy} onChange={event => {setPrompt(event.target.value); setDeferredNotice("");}}
      onBlur={() => {
        if (loaded && !tooLong && !busy && !submitting.current) {
          void persist(prompt).catch(problem => setError(studioDraftError(problem) ?? messages["draft-storage"]));
        }
      }}/>
    <div id="studio-prompt-footprint" className="studio-prompt-footprint" data-over-limit={tooLong}>
      <span>{t("حجم متن پیام")} <bdi>{footprint.bytes.toLocaleString()} / {MAX_PROMPT_BYTES.toLocaleString()}</bdi> {t("بایت")}</span>
      <span><bdi>{footprint.codeUnits.toLocaleString()} / {MAX_PROMPT_CODE_UNITS.toLocaleString()}</bdi> {t("واحد UTF-16")}</span>
      <small>{t("فقط متن؛ پیوست‌ها، مهارت‌ها و تاریخچه محاسبه نشده‌اند. این عدد تعداد توکن نیست.")}</small>
    </div>
    <p id="studio-compose-help" className="sr-only">{t("فایل را اینجا رها کنید یا تصویر را از کلیپ‌بورد بچسبانید.")}</p>
    {files.length > 0 && <ul className="studio-attachments" aria-label={t("پیوست‌های پیش‌نویس")}>
      {files.map(file => <li key={file.id}>
        <div className="studio-attachment-name" title={file.name}><bdi>{file.name}</bdi> <small>{new Intl.NumberFormat(document.documentElement.lang, {style: "unit", unit: "kilobyte", maximumFractionDigits: 1}).format(file.size / 1024)}</small></div>
        {file.kind === "image" && file.preview.startsWith("data:image/png;base64,")
          ? <img src={file.preview} alt={t("پیش‌نمایش تصویر پیوست")} />
          : <pre dir="auto">{file.preview}</pre>}
        <button type="button" disabled={locked} aria-label={`${t("حذف پیوست")} ${file.name}`}
          onClick={() => void changeFiles(() => invoke<StudioDraft>("remove_studio_attachment", {target, attachmentId: file.id}))}>{t("حذف پیوست")}</button>
      </li>)}
    </ul>}
    {hasExternal && <label className="studio-attachment-consent">
      <input type="checkbox" checked={consent} disabled={locked} onChange={event => setConsent(event.target.checked)}/>
      {t("محتوای پیوست‌های بیرون از پروژه همراه پیام برای Codex ارسال شود.")}
    </label>}
    <details ref={modelOptions} className="studio-composer-options">
      <summary><StudioIcon name="settings"/>{t("گزینه‌های پیام")}{skills.length > 0 && <span className="studio-option-count"> · {skills.length.toLocaleString()}</span>}</summary>
      <StudioModelCatalog projectId={projectId} profileId={profileId} disabled={locked || sendDisabled}
        choice={modelChoice} onChange={setModelChoice} catalog={modelCatalog} onCatalog={setModelCatalog}
        busy={modelLoading} onLoading={setModelLoading} policy={modelPolicy} onPolicy={setModelPolicy}
        preset={preset} effective={effectiveModelChoice} t={t}/>
      <StudioSkillPicker projectId={projectId} profileId={profileId} disabled={locked || sendDisabled} selected={skills}
        onChange={selection => {setSkills(selection); setShareExternalSkills(false);}} onLoading={setSkillsLoading} t={t}/>
      {hasExternalSkills && <label className="studio-attachment-consent">
        <input type="checkbox" checked={shareExternalSkills} disabled={locked || skillsLoading}
          onChange={event => setShareExternalSkills(event.target.checked)}/>
        {t("دستورالعمل مهارت‌های انتخاب‌شدهٔ بیرون از پروژه همراه پیام برای Codex ارسال شود.")}
      </label>}
      <label className="studio-attachment-consent">
        <input id="studio-review-changes" type="checkbox" checked={!fullAccess && !workspaceWrite && reviewChanges} disabled={locked || fullAccess || workspaceWrite}
          onChange={event => { if (event.target.checked) onWorkspaceWriteChange(false); setReviewChanges(event.target.checked); }}/>
        {t("تغییرات پیشنهادی فایل‌ها را در این پیام برای تأیید نشان بده")}
      </label>
      <label className="studio-attachment-consent">
        <input id="studio-workspace-write" type="checkbox" checked={workspaceWrite} disabled={locked || fullAccess}
          aria-describedby="studio-workspace-write-help"
          onChange={event => {
            if (event.target.checked) setReviewChanges(false);
            onWorkspaceWriteChange(event.target.checked);
          }}/>
        {t("اجازهٔ نوشتن در پوشهٔ همین پروژه")}
      </label>
      <p id="studio-workspace-write-help" className={workspaceWrite ? "studio-access-warning" : "hint"}>
        {t("Codex در پوشهٔ پروژه می‌نویسد. درخواست‌های تأیید فرمان یا تغییر فایل را در Studio جداگانه بررسی کنید. فقط پروژه‌ای را انتخاب کنید که به آن اعتماد دارید.")}
      </p>
      <label className="studio-attachment-consent">
        <input id="studio-retain-command-logs" type="checkbox" checked={retainCommandLogs} disabled={locked}
          onChange={event => setRetainCommandLogs(event.target.checked)}/>
        {t("لاگ فرمان‌های این پیام را تا هفت روز نگه دار")}
      </label>
      <label className="studio-token-budget">
        {t("سقف توکن این پیام (اختیاری)")}
        <input type="text" inputMode="numeric" dir="ltr" maxLength={16} disabled={locked}
          aria-invalid={badBudget} aria-describedby="studio-token-budget-help" value={budgetText}
          onChange={event => setBudgetText(event.target.value)} />
      </label>
      <p id="studio-token-budget-help" className="hint">{t("وقتی مصرف گزارش‌شده به این سقف برسد، Studio درخواست توقف می‌دهد. عملیات در جریان ممکن است از سقف عبور کند.")}</p>
    </details>
    {(error || tooLong || badBudget) && <p className="usage-error" role="status">{
      t(tooLong ? "یک پیام کوتاه‌تر وارد کنید." : badBudget ? "سقف توکن باید یک عدد صحیح مثبت باشد." : error)}</p>}
    {!loaded && error && <button type="button" disabled={busy} onClick={() => {setError(""); setReloadDraft(value => value + 1);}}>{t("به‌روزرسانی")}</button>}
    {sendDisabled && <p className="hint studio-steer-hint" role="status">{t(onSteer
      ? files.length || skills.length ? "ارسال تکمیلی فقط متنی است؛ پیوست‌ها و مهارت‌ها برای نوبت بعد باقی می‌مانند."
        : "دستور تکمیلی به اجرای فعلی اضافه می‌شود؛ سطح دسترسی و بودجهٔ همین اجرا تغییر نمی‌کند."
      : "در زمان اجرا می‌توانید پیش‌نویس بعدی را آماده کنید؛ ارسال پس از پایان پاسخ فعال می‌شود.")}</p>}
    <div className={fullAccess ? "studio-access-control is-full-access" : "studio-access-control"}>
      <label>
        <input id="studio-full-access" type="checkbox" checked={fullAccess} disabled={locked || sendDisabled}
          aria-describedby="studio-access-warning"
          onChange={event => {
            if (event.target.checked) setReviewChanges(false);
            if (event.target.checked) onWorkspaceWriteChange(false);
            onFullAccessChange(event.target.checked);
          }}/>
        {t("دسترسی کامل (Full Access)")}
      </label>
      <p id="studio-access-warning" className={fullAccess ? "studio-access-warning" : "sr-only"}>
        {t("بدون Sandbox و تأیید موردی: ایجنت می‌تواند فایل‌ها، اطلاعات ورود و شبکهٔ قابل دسترس کاربر ویندوز را بخواند یا تغییر دهد. فقط برای کار مورداعتماد فعال کنید. این گزینه مجوز مدیر سیستم یا سازمان را تغییر نمی‌دهد.")}
      </p>
    </div>
    {deferredNotice && <p className="hint studio-deferred-notice" role="status">{t(deferredNotice)}</p>}
    {!sendDisabled && <div className="studio-next-model" data-unavailable={modelBlocked}>
      <button type="button" className="studio-model-shortcut" disabled={locked || modelLoading}
        onClick={() => { if (modelOptions.current) {modelOptions.current.open = true; modelOptions.current.querySelector<HTMLElement>("#studio-model-policy")?.focus();} }}>
        <StudioIcon name="settings"/><span>{t("مدل پیام بعدی")}</span>
        <bdi>{preset ? preset.toUpperCase() : t("انتخاب دستی")}</bdi>
        <span className="studio-effective-model"><bdi>{modelLoading ? t("خواندن فهرست مدل‌ها…")
          : modelBlocked ? t("مدل موجود نیست")
          : effectiveModelChoice ? effectiveModelChoice.model + " · " + effectiveModelChoice.effort
          : t("پیش‌فرض محیط Codex")}</bdi></span>
      </button>
      {modelBlocked && !modelLoading && <span className="hint" role="status">{t("مدل یا سطح مناسب پیدا نشد؛ فهرست را بخوانید، مدل را انتخاب کنید یا به حالت دستی برگردید.")}</span>}
    </div>}
    <div className="studio-composer-toolbar">
      <button className="studio-attach-action" type="button" disabled={locked || files.length >= MAX_FILE_BATCH}
        onClick={() => void changeFiles(() => invoke<StudioDraft | null>("choose_studio_attachments",
          {target, language: document.documentElement.lang === "fa" ? "fa" : "en"}))}>
        <StudioIcon name="paperclip"/>{t("افزودن پیوست")}
        {files.length > 0 && <span className="studio-option-count" aria-hidden="true">{files.length.toLocaleString()}</span>}
      </button>
      <div className="studio-composer-actions">
        <button className="studio-defer-action" type="button" disabled={locked || tooLong || !prompt.trim() || files.length > 0 || skills.length > 0}
          title={t("فقط ثبت پیش‌نویس متنی؛ بدون ارسال خودکار")} onClick={() => void defer()}>{t("افزودن به صف")}</button>
        {!sendDisabled && <button className="studio-defer-action studio-run-deferred" type="button"
          disabled={!canSubmit || fullAccess || workspaceWrite || reviewChanges || !prompt.trim() || files.length>0 || skills.length>0}
          title={t("فقط اجرای صریح نسخهٔ ثبت‌شده در صف با دسترسی فقط‌خواندنی")}
          onClick={() => void runDeferred()}>{t("اجرای پیش‌نویس صف")}</button>}
        {stopControl}
        <button className="primary studio-send-action" type="submit"
          disabled={!canSubmit}>
          {t(sendDisabled && onSteer ? "ارسال دستور تکمیلی" : threadId ? "ارسال پیام در همین نشست" : "شروع گفت‌وگوی تازه")}<StudioIcon name="send"/>
        </button>
      </div>
    </div>
    <p className="studio-compose-keys hint" id="studio-compose-keys" dir="auto">
      <kbd dir="ltr">Enter</kbd> {t("ارسال")} · <kbd dir="ltr">Shift+Enter</kbd> {t("خط جدید")}
    </p>
  </form>;
}
