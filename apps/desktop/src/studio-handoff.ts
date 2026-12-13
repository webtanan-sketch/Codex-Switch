// Manual evidence only. A handoff is never proof of task completion.
export type HandoffInput = {summary:string;files:string;checks:string;limitations:string};
export type WorkflowHandoff = {taskId:string;report:HandoffInput};
export const REPORT_LIMITS = {summary:1500,files:1000,checks:1000,limitations:500} as const;
export function validReport(report:HandoffInput):boolean {
  return !!report.summary.trim() && !!report.checks.trim() && !!report.limitations.trim()
    && (Object.keys(REPORT_LIMITS) as (keyof HandoffInput)[]).every(key=>report[key].length<=REPORT_LIMITS[key]);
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
