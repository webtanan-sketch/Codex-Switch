// Manual evidence only. A handoff is never proof of task completion.
export type HandoffInput = {summary:string;files:string;checks:string;limitations:string};
export type WorkflowHandoff = {taskId:string;report:HandoffInput};
export const REPORT_LIMITS = {summary:1500,files:1000,checks:1000,limitations:500} as const;
export function validReport(report:HandoffInput):boolean {
  return !!report && (Object.keys(REPORT_LIMITS) as (keyof HandoffInput)[])
    .every(key=>typeof report[key]==="string" && report[key].length<=REPORT_LIMITS[key])
    && !!report.summary.trim() && !!report.checks.trim() && !!report.limitations.trim();
}
export function handoffContext(task:{id:string;dependsOn:readonly string[]}, reports:readonly WorkflowHandoff[]) {
  if (reports.length>12 || new Set(reports.map(row=>row.taskId)).size!==reports.length
      || reports.some(row=>!validReport(row.report))) return null;
  if(task.dependsOn.length>4 || task.dependsOn.includes(task.id) || new Set(task.dependsOn).size!==task.dependsOn.length) return null;
  const byId=new Map(reports.map(row=>[row.taskId,row]));
  const missing=task.dependsOn.filter(id=>!byId.has(id));
  const sources=task.dependsOn.flatMap(id=>{const row=byId.get(id);return row?[row]:[];});
  return {missing,sources,own:byId.get(task.id)??null};
}
export function formatHandoffContext(revision:number, task:{id:string;dependsOn:readonly string[]}, reports:readonly WorkflowHandoff[]):string|null {
  if (!Number.isInteger(revision)||revision<1||revision>4294967295) return null;
  const context=handoffContext(task,reports);
  if (!context||context.missing.length) return null;
  return JSON.stringify({planRevision:revision,targetTaskId:task.id,
    notice:"User-reported evidence only; independently verify. No execution or access grant.",
    prerequisites:context.sources},null,2);
}

export type HandoffStatus = "reported" | "ready" | "waiting" | "incomplete";
type ProgressTask = {id:string;title:string;objective:string;dependsOn:readonly string[]};
export type HandoffProgress = {
  status: Map<string,HandoffStatus>;
  counts: Record<HandoffStatus,number>;
  total: number;
  percent: number;
};

// Coverage is about manual evidence, never actual execution progress.
export function summarizeHandoffs(tasks:readonly ProgressTask[], reports:readonly WorkflowHandoff[]):HandoffProgress|null {
  if(tasks.length>12||!Array.isArray(reports)||reports.length>12)return null;
  const byId=new Map(tasks.map(task=>[task.id,task]));
  if(byId.size!==tasks.length)return null;
  for(const task of tasks) {
    if(task.dependsOn.length>4||new Set(task.dependsOn).size!==task.dependsOn.length
      ||task.dependsOn.some(id=>!byId.has(id)||id===task.id))return null;
  }
  const visited=new Set<string>();
  while(visited.size<tasks.length) {
    const stage=tasks.filter(task=>!visited.has(task.id)&&task.dependsOn.every(id=>visited.has(id)));
    if(!stage.length)return null;
    stage.forEach(task=>visited.add(task.id));
  }
  const seen=new Set<string>();
  for(const row of reports) {
    if(!row||!validReport(row.report)||!byId.has(row.taskId)||seen.has(row.taskId))return null;
    seen.add(row.taskId);
  }
  const status=new Map<string,HandoffStatus>();
  const counts:Record<HandoffStatus,number>={reported:0,ready:0,waiting:0,incomplete:0};
  for(const task of tasks) {
    const complete=!!task.title.trim()&&!!task.objective.trim();
    const missing=task.dependsOn.some(id=>!seen.has(id));
    // Native persistence never records an incomplete task or missing dependency.
    if(seen.has(task.id)&&(!complete||missing))return null;
    const value:HandoffStatus=seen.has(task.id)?"reported":!complete?"incomplete":missing?"waiting":"ready";
    status.set(task.id,value);counts[value]++;
  }
  return {status,counts,total:tasks.length,percent:tasks.length?Math.round(counts.reported*100/tasks.length):0};
}
