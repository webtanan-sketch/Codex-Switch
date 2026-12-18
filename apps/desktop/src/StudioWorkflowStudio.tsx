import {useEffect,useRef,useState} from "react";
import {invoke} from "@tauri-apps/api/core";
import {buildTaskBrief} from "./studio-role-contract";
import {StudioWorkflowHandoffs} from "./StudioWorkflowHandoffs";
import {StudioWorkflowArchive} from "./StudioWorkflowArchive";
import {StudioMemoryContext} from "./StudioMemoryContext";
import type {MemorySelection} from "./studio-memory-context";
import {makeWorkflowTransfer,type WorkflowTransfer} from "./studio-workflow-transfer";
import {summarizeHandoffs,planNextTasks,prepareScheduledPacket,type HandoffStatus,type WorkflowHandoff} from "./studio-handoff";
import {measurePrompt,MAX_PROMPT_BYTES,MAX_PROMPT_CODE_UNITS,type PreparedPacket} from "./studio-context";
import {analyzeWorkflow,createTask,removeTask,setDependency,starterWorkflow,
  ROLES,POLICIES,ROLE_POLICY,MAX_TASKS,MAX_TITLE,MAX_OBJECTIVE,
  type AgentRole,type AgentPolicy,type WorkflowTask,type GraphProblem} from "./studio-workflow";

const labels:Record<AgentRole,string> = {
  architect:"معمار",backend:"بک‌اند",frontend:"فرانت‌اند",qa:"کنترل کیفیت",
  reviewer:"بازبین",integrator:"یکپارچه‌ساز",docs:"مستندساز",
};
const objectives:Record<AgentRole,string> = {
  architect:"قراردادها، مرزها و معیار پذیرش را مشخص کن.",
  backend:"سرویس‌ها و منطق داده را مطابق قرارداد طراحی کن.",
  frontend:"رابط و تجربه کاربری را مطابق قرارداد طراحی کن.",
  qa:"سناریوهای تست و شواهد نتیجه را مشخص کن.",
  reviewer:"تغییرات و شواهد را با معیار پذیرش مقایسه کن.",
  integrator:"تعارض‌ها و پیشنهاد ادغام را بررسی کن.",
  docs:"مستندات و دستورالعمل نگهداری را آماده کن.",
};
const problems:Record<GraphProblem,string> = {
  capacity:"ظرفیت وظایف تکمیل شده است.",
  "invalid-task":"مشخصات وظیفه معتبر نیست.",
  "duplicate-id":"شناسهٔ وظیفه تکراری است.",
  "dependency-limit":"حداکثر چهار وابستگی ورودی یا خروجی برای هر وظیفه مجاز است.",
  "unknown-dependency":"وظیفهٔ وابسته یافت نشد.",
  cycle:"این ارتباط یک چرخه ایجاد می‌کند؛ ثبت نشد.",
  depth:"حداکثر هشت مرحلهٔ وابستگی مجاز است.",
};

const handoffLabels:Record<HandoffStatus,string>={
  reported:"گزارش دریافت شده",ready:"آمادهٔ ثبت گزارش",waiting:"منتظر گزارش پیش‌نیاز",incomplete:"مشخصات ناقص",
};
export function StudioWorkflowStudio({open,projectId,projectName,onDismiss,t,transferPending,onTransfer}:{
  open:boolean;
  projectId:string;projectName:string;onDismiss:()=>void;t:(value:string)=>string;
  transferPending:boolean;onTransfer:(value:WorkflowTransfer)=>void;
}) {
  const [tasks,setTasks]=useState<WorkflowTask[]>([]);
  const [revision,setRevision]=useState<number|null>(null);
  const [dirty,setDirty]=useState(false);
  const [saving,setSaving]=useState(false);
  const [storageError,setStorageError]=useState("");
  const [reload,setReload]=useState(0);
  const [discardPrompt,setDiscardPrompt]=useState(false);
  const [conflict,setConflict]=useState(false);
  const pending=useRef(false);
  const handoffPending=useRef(false);
  const [handoffBusy,setHandoffBusy]=useState(false);
  const [reportReload,setReportReload]=useState(0);
  const [snapshot,setSnapshot]=useState<{key:string;rows:WorkflowHandoff[]}|null>(null);
  const [reportError,setReportError]=useState<string|null>(null);
  const [schedulerPaused,setSchedulerPaused]=useState(false);
  const [prepared,setPrepared]=useState<{key:string;taskId:string;generation:number;packet:PreparedPacket|null;memoryRevision:number|null}|null>(null);
  const preparationGeneration=useRef(0);
  const [packetMode,setPacketMode]=useState<"standard"|"compact"|"deduplicated">("standard");
  const reportKey=!dirty&&!conflict&&revision!==null&&revision>0?JSON.stringify([projectId,revision]):null;
  const reports=reportKey!==null&&snapshot?.key===reportKey?snapshot.rows:null;
  const locked=revision===null||saving||handoffBusy;
  function refreshReports() {
    setPrepared(null);setSnapshot(null);setReportError(null);setReportReload(n=>n+1);
  }
  function changeHandoffBusy(value:boolean) {
    handoffPending.current=value;setHandoffBusy(value);
  }
  useEffect(()=>{
    let active=true;
    setSnapshot(null);setReportError(null);
    if(open&&reportKey!==null&&revision!==null) {
      void invoke<WorkflowHandoff[]>("current_studio_workflow_handoffs",{projectId,revision})
        .then(rows=>{if(active)setSnapshot({key:reportKey,rows});})
        .catch(error=>{if(active){
          if(String(error)==="draft-conflict"){
            setPrepared(null);setConflict(true);setStorageError("نسخهٔ جدیدتری ذخیره شده است؛ تغییرات محلی هنوز حفظ شده‌اند.");
          }else setReportError(reportKey);
        }});
    }
    return ()=>{active=false;};
  },[open,projectId,revision,reportKey,reportReload]);
  useEffect(()=>{
    if(!open)return;
    let active=true;
    setRevision(null);setStorageError("");setConflict(false);
    void invoke<{revision:number;tasks:WorkflowTask[]}>("read_studio_workflow",{projectId})
      .then(plan=>{
        if (!active) return;
        if (!Number.isInteger(plan.revision)||plan.revision<0||!analyzeWorkflow(plan.tasks).ok) throw Error("invalid plan");
        setTasks(plan.tasks);setRevision(plan.revision);setDirty(false);setDiscardPrompt(false);
      }).catch(()=>{if(active)setStorageError("خواندن طرح ذخیره‌شده انجام نشد.");});
    return ()=>{active=false;};
  },[open,projectId,reload]);
  async function save() {
    if (revision===null||pending.current||handoffPending.current||!dirty||conflict) return;
    pending.current=true;setSaving(true);setStorageError("");
    try {
      const next=await invoke<number>("save_studio_workflow",{projectId,revision,tasks});
      if(next!==revision+1) throw Error("invalid revision");
      setRevision(next);setDirty(false);setDiscardPrompt(false);
    } catch(error) {
      const stale=String(error)==="draft-conflict";
      setConflict(stale);
      setStorageError(stale?"نسخهٔ جدیدتری ذخیره شده است؛ تغییرات محلی هنوز حفظ شده‌اند.":"ذخیرهٔ طرح انجام نشد؛ تغییرات محلی حفظ شده‌اند.");
    } finally {pending.current=false;setSaving(false);}
  }
  function dismiss() {
    if(pending.current||handoffPending.current)return;
    if(dirty){setDiscardPrompt(true);return;}
    if(dialog.current?.open)dialog.current.close();
    onDismiss();
  }
  const dialog=useRef<HTMLDialogElement>(null);
  const [selectedId,setSelectedId]=useState<string|null>(null);
  const [addRole,setAddRole]=useState<AgentRole>("backend");
  const [problem,setProblem]=useState<GraphProblem|null>(null);
  const analysis=analyzeWorkflow(tasks);
  const progress=analysis.ok&&reports!==null?summarizeHandoffs(tasks,reports):null;
  const reportsInvalid=reports!==null&&progress===null;
  const reportsFailed=reportKey!==null&&reportError===reportKey;
  const selected=tasks.find(task=>task.id===selectedId)??tasks[0];
  const schedule=progress&&reports?planNextTasks(tasks,reports):null;
  const currentPrepared=prepared&&prepared.key===reportKey&&selected?.id===prepared.taskId
    && !schedulerPaused&&schedule?.candidates.some(candidate=>candidate.id===prepared.taskId)?prepared:null;
  const preparedText=currentPrepared?.packet?.[packetMode]??null;
  const preparedSize=preparedText?measurePrompt(preparedText):null;
  function transferPrepared(){
    if(locked||dirty||conflict||transferPending||!currentPrepared||!preparedText||revision===null)return;
    const transfer=makeWorkflowTransfer({projectId,planRevision:revision,taskId:currentPrepared.taskId,
      memoryRevision:currentPrepared.memoryRevision},preparedText,projectName);
    if(transfer){
      if(dialog.current?.open)dialog.current.close();
      onTransfer(transfer);
    }
  }
  function selectTask(id:string) {
    if(handoffPending.current)return;
    setPrepared(null);setSelectedId(id);setProblem(null);
  }
  function prepareTask(id:string) {
    if(!reportKey||revision===null||!reports||!schedule||schedulerPaused||locked||handoffPending.current)return;
    const brief=buildTaskBrief(tasks,id);
    const packet=brief?prepareScheduledPacket(projectId,revision,tasks,reports,id,brief):null;
    selectTask(id);
    setPacketMode("standard");setPrepared({key:reportKey,taskId:id,generation:++preparationGeneration.current,packet,memoryRevision:null});
  }
  function applyMemory(selection:MemorySelection|null){
    if(!currentPrepared||!reportKey||revision===null||!reports||!selected||handoffPending.current)return;
    const generation=currentPrepared.generation;
    const brief=buildTaskBrief(tasks,selected.id);
    const packet=brief?prepareScheduledPacket(projectId,revision,tasks,reports,selected.id,brief,selection??undefined):null;
    setPacketMode("standard");setPrepared(previous=>previous?.generation===generation?{...previous,packet,memoryRevision:selection?.memoryRevision??null}:previous);
  }
  const brief=analysis.ok && selected ? buildTaskBrief(tasks,selected.id) : null;
  const title=(task:WorkflowTask)=>task.title.trim()||t(labels[task.role]);
  useEffect(()=>{
    const element=dialog.current;
    if (open&&element&&!element.open) element.showModal();
    else if(!open&&element?.open)element.close();
    return ()=>{if (element?.open) element.close();};
  },[open]);
  function commit(next:WorkflowTask[]) {
    const result=analyzeWorkflow(next);
    if (!result.ok) {setProblem(result.problem);return false;}
    if(locked||handoffPending.current)return false;
    setPrepared(null);setProblem(null);setTasks(next);setDirty(true);return true;
  }
  function edit(patch:Partial<Pick<WorkflowTask,"title"|"objective"|"role"|"policy">>) {
    if (!selected) return;
    commit(tasks.map(task=>task.id===selected.id?{...task,...patch}:task));
  }
  function add() {
    const task=createTask(tasks,addRole);
    if (task && commit([...tasks,{...task,title:t(labels[task.role])}])) setSelectedId(task.id);
  }
  function template() {
    if (tasks.length) return;
    const next=starterWorkflow().map(task=>({...task,title:t(labels[task.role]),objective:t(objectives[task.role])}));
    if (commit(next)) setSelectedId(next[0].id);
  }
  function dependency(id:string,enabled:boolean) {
    if (!selected) return;
    const next=setDependency(tasks,selected.id,id,enabled);
    if (next.ok) commit(next.tasks);
    else setProblem(next.problem);
  }
  return <dialog ref={dialog} className="studio-workflow-dialog" aria-labelledby="studio-workflow-title"
    onCancel={event=>{event.preventDefault();dismiss();}}>
    <header className="studio-workflow-header">
      <div><small><bdi>{projectName}</bdi> · {t("طرح محلی")}</small>
        <h2 id="studio-workflow-title">{t("استودیو گردش کار ایجنت‌ها")}</h2></div>
      <button type="button" disabled={saving||handoffBusy} onClick={dismiss}>{t("بستن طراح گردش کار")}</button>
    </header>
    <p className="studio-workflow-notice">{t("طرح پس از ذخیره در دیتابیس محلی نگهداری می‌شود؛ هیچ ایجنتی اجرا نمی‌شود.")}</p>
    <div className="studio-workflow-savebar">
      <button type="button" className="primary" disabled={locked||!dirty||conflict} onClick={()=>void save()}>{t("ذخیرهٔ طرح")}</button>
      <span role="status">{t(saving?"در حال ذخیرهٔ طرح…":revision===null?"در حال خواندن طرح…":dirty?"تغییرات ذخیره نشده":"طرح به‌روز است")} {revision!==null&&<bdi>· v{revision}</bdi>}</span>
      {storageError && <p className="usage-error" role="alert">{t(storageError)}</p>}
      {(conflict||revision===null&&storageError) && <button type="button" disabled={saving} onClick={()=>{if(dirty)setDiscardPrompt(true);else setReload(v=>v+1);}}>{t("بازخوانی طرح")}</button>}
      {discardPrompt && <div className="studio-workflow-discard">
        <p>{t("تغییرات ذخیره‌نشده کنار گذاشته شوند؟")}</p>
        <button type="button" disabled={saving} onClick={()=>setDiscardPrompt(false)}>{t("ادامهٔ ویرایش")}</button>
        <button type="button" disabled={saving} onClick={onDismiss}>{t("خروج بدون ذخیره")}</button>
        {conflict&&<button type="button" disabled={saving} onClick={()=>{setDirty(false);setDiscardPrompt(false);setReload(v=>v+1);}}>{t("کنار گذاشتن تغییرات و بازخوانی")}</button>}
      </div>}
    </div>
    <fieldset className="studio-workflow-fields" disabled={locked}>
    <div className="studio-workflow-metrics">
      <div><small>{t("وظایف طراحی‌شده")}</small><strong>{tasks.length} / {MAX_TASKS}</strong></div>
      <div><small>{t("ارتباط‌ها")}</small><strong>{analysis.ok?analysis.edges:"—"}</strong></div>
      <div><small>{t("مراحل وابستگی")}</small><strong>{analysis.ok?analysis.stages.length:"—"}</strong></div>
      <div><small>{t("وظایف ناقص")}</small><strong>{analysis.ok?analysis.incomplete.length:"—"}</strong></div>
    </div>
    <section className="studio-workflow-progress" aria-label={t("پیشرفت دریافت گزارش‌ها")}>
      <div className="studio-workflow-progress-heading"><h3>{t("پیشرفت دریافت گزارش‌ها")}</h3>
        {reportKey!==null&&<button type="button" disabled={handoffBusy} onClick={refreshReports}>{t("بازخوانی گزارش‌ها")}</button>}
      </div>
      <p className="hint">{t("این آمار فقط پوشش گزارش‌های دستی است، نه پیشرفت اجرای واقعی ایجنت‌ها.")}</p>
      {reportKey===null?<p className="hint">{t("برای مشاهدهٔ آمار گزارش‌ها طرح را ذخیره کنید.")}</p>
        :reportsFailed||reportsInvalid?<p className="usage-error" role="alert">{t("خواندن گزارش‌های تحویل انجام نشد.")}</p>
        :progress===null?<p className="hint" role="status">{t("در حال خواندن گزارش‌ها…")}</p>
        :<>
          <div className="studio-workflow-coverage" role="status"><strong><bdi>{progress.counts.reported} / {progress.total}</bdi></strong><span>{t("گزارش دریافت شده")} · <bdi>{progress.percent}%</bdi></span></div>
          <progress max={Math.max(1,progress.total)} value={progress.counts.reported} aria-label={t("پیشرفت دریافت گزارش‌ها")}/>
          <div className="studio-workflow-progress-counts">
            {(Object.keys(handoffLabels) as HandoffStatus[]).map(status=><div key={status} data-status={status}>
              <small>{t(handoffLabels[status])}</small><strong data-count={status}>{progress.counts[status]}</strong>
            </div>)}
          </div>
          <div className="studio-workflow-next">{t("وظایف آمادهٔ بررسی دستی")}: {progress.counts.ready===0?t("موردی وجود ندارد"):
            tasks.filter(task=>progress.status.get(task.id)==="ready").map(task=><button type="button" key={task.id}
              onClick={()=>selectTask(task.id)}><bdi>{title(task)}</bdi></button>)}</div>
        </>}
    </section>
    <section className="studio-workflow-scheduler" aria-label={t("زمان‌بند وظایف")}>
      <div className="studio-workflow-progress-heading"><h3>{t("زمان‌بند وظایف")}</h3>
        <button type="button" aria-pressed={schedulerPaused} onClick={()=>{setPrepared(null);setSchedulerPaused(value=>!value);}}>
          {t(schedulerPaused?"ادامهٔ آماده‌سازی":"توقف آماده‌سازی")}</button>
      </div>
      <p className="hint">{t("ترتیب پیشنهادی بر اساس وابستگی‌هاست؛ اجرای واقعی نیازمند بررسی و ارسال دستی است.")}</p>
      {schedulerPaused?<p role="status">{t("آماده‌سازی موقتاً متوقف است.")}</p>
        :!schedule?<p className="hint">{t("برای زمان‌بندی، طرح و گزارش‌های نسخهٔ جاری باید معتبر باشند.")}</p>
        :schedule.state==="ready"?<>
          <div className="studio-scheduler-candidates">{schedule.candidates.map((candidate,index)=>{
            const task=tasks.find(row=>row.id===candidate.id)!;
            return <div key={candidate.id} data-schedule-id={candidate.id}>
              <small>{index+1} · {t("مرحله")} {candidate.stage}</small><strong><bdi>{title(task)}</bdi></strong>
              <button type="button" onClick={()=>prepareTask(candidate.id)}>{t("آماده‌سازی دستور وظیفه")}</button>
            </div>;
          })}</div>
          {schedule.incomplete.length>0&&<p className="hint">{t("وظایف ناقص")}: <bdi>{schedule.incomplete.join(", ")}</bdi></p>}
        </>:<p role="status">{t(schedule.state==="empty"?"یک وظیفه یا الگوی تیم اضافه کنید.":
          schedule.state==="reported"?"تمام گزارش‌ها دریافت شده‌اند؛ نتیجهٔ اجرا هنوز تأیید نشده است.":
          "هیچ وظیفهٔ آماده‌ای وجود ندارد؛ مشخصات و پیش‌نیازها را بررسی کنید.")}</p>}
      {currentPrepared&&<div className="studio-scheduler-packet">
        <strong>{t("دستور آمادهٔ بررسی")} · <bdi>{currentPrepared.taskId}</bdi></strong>
        {revision!==null&&selected&&<StudioMemoryContext key={currentPrepared.generation} projectId={projectId}
          revision={revision} taskId={currentPrepared.taskId} role={selected.role} disabled={locked} onApply={applyMemory} t={t}/>}
        {currentPrepared.packet&&<div className="studio-context-variants">
          <span>{t("حجم نسخهٔ عادی")} · <bdi>{currentPrepared.packet.standardBytes.toLocaleString()}</bdi> {t("بایت")}</span>
          {(currentPrepared.packet.compact!==null||currentPrepared.packet.deduplicated!==null)&&
            <fieldset className="studio-context-mode">
              <legend>{t("ساختار بستهٔ زمینه")}</legend>
              <label><input type="radio" name="context-mode" checked={packetMode==="standard"}
                disabled={currentPrepared.packet.standard===null} onChange={()=>setPacketMode("standard")}/>
                {t("ساختار عادی")}</label>
              {currentPrepared.packet.compact!==null&&currentPrepared.packet.compactBytes!==null&&
                <label><input type="radio" name="context-mode" checked={packetMode==="compact"} onChange={()=>setPacketMode("compact")}/>
                  {t("ساختار جدولی")} · <bdi>{currentPrepared.packet.compactBytes.toLocaleString()}</bdi> {t("بایت")}</label>}
              {currentPrepared.packet.deduplicated!==null&&currentPrepared.packet.deduplicatedBytes!==null&&
                <label><input type="radio" name="context-mode" checked={packetMode==="deduplicated"} onChange={()=>setPacketMode("deduplicated")}/>
                  {t("ساختار با ارجاع به متن تکراری")} · <bdi>{currentPrepared.packet.deduplicatedBytes.toLocaleString()}</bdi> {t("بایت")}</label>}
            </fieldset>}
          {preparedSize&&preparedSize.bytes<currentPrepared.packet.standardBytes&&
            <span>{t("کاهش حجم متن")} · <bdi>{(currentPrepared.packet.standardBytes-preparedSize.bytes).toLocaleString()}</bdi> {t("بایت")}</span>}
          {packetMode==="deduplicated"&&<span>{t("ارجاع‌های تکراری حذف‌شده")} · <bdi>{currentPrepared.packet.reusedFields}</bdi></span>}
          {currentPrepared.packet.standard===null&&<small>{t("نسخهٔ عادی در محدودیت پیام جا نمی‌شود؛ یک ساختار کوچک‌تر انتخاب کنید.")}</small>}
          {packetMode==="deduplicated"&&<small>{t("محتوای گزارش‌ها حفظ شده است؛ پیش از ارسال، خوانایی و ارجاع‌ها را بررسی کنید.")}</small>}
          <small>{t("کاهش بایت به معنی کاهش قطعی توکن نیست.")}</small>
        </div>}
        {preparedText&&preparedSize?<><p className="hint">{t("این متن را پس از بررسی در گفت‌وگوی همان پروژه کپی کنید؛ ارسال خودکار انجام نمی‌شود.")}</p>
          <div className="studio-prompt-footprint">
            <span><bdi>{preparedSize.bytes.toLocaleString()} / {MAX_PROMPT_BYTES.toLocaleString()}</bdi> {t("بایت")}</span>
            <span><bdi>{preparedSize.codeUnits.toLocaleString()} / {MAX_PROMPT_CODE_UNITS.toLocaleString()}</bdi> {t("واحد UTF-16")}</span>
          </div>
          <textarea readOnly dir="ltr" rows={10} value={preparedText} aria-label={t("دستور آمادهٔ بررسی")}
            onFocus={event=>event.currentTarget.select()}/>
          <button type="button" disabled={locked||transferPending} onClick={transferPrepared}>{t("آمادهٔ انتقال به گفت‌وگوی جدید")}</button>
          {transferPending&&<p className="hint">{t("ابتدا دستور قبلی را منتقل یا لغو کنید.")}</p>}</>
          :<p className="usage-error" role="alert">{t("بستهٔ وظیفه نامعتبر یا بزرگ‌تر از ظرفیت پیام است؛ گزارش‌ها را بررسی کنید.")}</p>}
      </div>}
    </section>
    {reportKey!==null&&revision!==null&&<StudioWorkflowArchive
      key={JSON.stringify([projectId,revision,reportReload])} projectId={projectId} revision={revision}
      onBusyChange={changeHandoffBusy} t={t}/>}
    <div className="studio-workflow-tools">
      <label>{t("نقش وظیفهٔ جدید")}
        <select value={addRole} onChange={event=>setAddRole(event.target.value as AgentRole)}>
          {ROLES.map(role=><option key={role} value={role}>{t(labels[role])}</option>)}
        </select>
      </label>
      <button type="button" disabled={tasks.length>=MAX_TASKS} onClick={add}>{t("افزودن وظیفه")}</button>
      <button type="button" disabled={tasks.length>0} onClick={template}>{t("الگوی تیم توسعه")}</button>
    </div>
    {problem && <p className="usage-error" role="alert">{t(problems[problem])}</p>}
    <div className="studio-workflow-content">
      <section className="studio-workflow-graph" aria-label={t("نقشهٔ وابستگی")}>
        <h3>{t("نقشهٔ وابستگی")}</h3>
        <p className="hint">{t("مراحل نشان‌دهندهٔ ترتیب منطقی هستند، نه اجرای هم‌زمان.")}</p>
        {tasks.length===0 && <p className="hint">{t("یک وظیفه یا الگوی تیم اضافه کنید.")}</p>}
        {analysis.ok && analysis.stages.map((stage,index)=><section className="studio-workflow-stage" key={index}>
          <div className="studio-workflow-stage-label">{t("مرحله")} {index+1}</div>
          <div className="studio-workflow-stage-nodes">{stage.map(id=>{
            const task=tasks.find(row=>row.id===id)!;
            return <button type="button" className="studio-workflow-node" key={id} data-task-id={id}
              aria-pressed={selected?.id===id} onClick={()=>selectTask(id)}>
              <small>{t(labels[task.role])} · <bdi>{task.policy}</bdi></small>
              <strong><bdi>{title(task)}</bdi></strong>
              {progress&&<small className="studio-workflow-node-status" data-status={progress.status.get(id)}>{t(handoffLabels[progress.status.get(id)!])}</small>}
              <small>{task.dependsOn.length?task.dependsOn.map(dep=>title(tasks.find(row=>row.id===dep)!)).join(" · "):t("بدون پیش‌نیاز")}</small>
            </button>;
          })}</div>
        </section>)}
      </section>
      {selected && <section className="studio-workflow-editor" aria-label={t("ویرایش وظیفه")}>
        <h3>{t("ویرایش وظیفه")} <small><bdi>{selected.id}</bdi></small></h3>
        <label>{t("عنوان وظیفه")}
          <input value={selected.title} dir="auto" maxLength={MAX_TITLE} onChange={event=>edit({title:event.target.value})}/>
        </label>
        <div className="studio-workflow-edit-grid">
          <label>{t("نقش")}
            <select value={selected.role} onChange={event=>{const role=event.target.value as AgentRole;edit({role,policy:ROLE_POLICY[role]});}}>
              {ROLES.map(role=><option key={role} value={role}>{t(labels[role])}</option>)}
            </select>
          </label>
          <label>{t("سیاست پیشنهادی مدل")}
            <select value={selected.policy} onChange={event=>edit({policy:event.target.value as AgentPolicy})}>
              {POLICIES.map(policy=><option key={policy} value={policy}>{policy}</option>)}
            </select>
          </label>
        </div>
        <p className="hint">{t(objectives[selected.role])}</p>
        <label>{t("هدف و خروجی مورد انتظار")}
          <textarea rows={4} dir="auto" maxLength={MAX_OBJECTIVE} value={selected.objective}
            onChange={event=>edit({objective:event.target.value})}/>
        </label>
        <fieldset className="studio-workflow-dependencies">
          <legend>{t("پیش‌نیازهای وظیفه")}</legend>
          {tasks.length===1 && <small>{t("بدون پیش‌نیاز")}</small>}
          {tasks.filter(task=>task.id!==selected.id).map(task=><label key={task.id}>
            <input type="checkbox" data-dependency-id={task.id} checked={selected.dependsOn.includes(task.id)}
              onChange={event=>dependency(task.id,event.target.checked)}/>
            <bdi>{title(task)} · {task.id}</bdi>
          </label>)}
        </fieldset>
        <details className="studio-role-brief">
          <summary>{t("دستور کار تخصصی ایجنت")}</summary>
          <p className="hint">{t("پیش‌نمایش محلی به زبان انگلیسی؛ خروجی پیش‌نیازها هنوز تأیید نشده و هیچ دستوری ارسال نمی‌شود.")}</p>
          {brief ? <textarea readOnly dir="ltr" rows={10} value={brief} aria-label={t("متن دستور کار تخصصی")}
            onFocus={event=>event.currentTarget.select()}/>
            : <p className="hint">{t("عنوان و هدف وظیفه و پیش‌نیازهای آن را کامل کنید.")}</p>}
        </details>
        {!dirty&&!conflict&&revision!==null&&revision>0
          ? <StudioWorkflowHandoffs key={JSON.stringify([projectId,revision,selected.id])} projectId={projectId} revision={revision}
              task={selected} reports={progress?reports:null} loadFailed={reportsFailed||reportsInvalid}
              onReload={refreshReports} onBusyChange={changeHandoffBusy} t={t}/>
          : <p className="hint">{t("برای تحویل وظایف ابتدا طرح را ذخیره کنید.")}</p>}
        <button type="button" className="studio-workflow-remove"
          onClick={()=>{if(commit(removeTask(tasks,selected.id)))setSelectedId(null);}}>{t("حذف وظیفه و ارتباط‌های آن")}</button>
      </section>}
    </div>
    </fieldset>
  </dialog>;
}
