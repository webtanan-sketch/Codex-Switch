import {validReport,type WorkflowHandoff} from "./studio-handoff.ts";

export type ArchiveEntry={revision:number;count:number};
export type ArchiveIndex={currentRevision:number;total:number;capacity:number;revisions:ArchiveEntry[]};
const positive=(value:number)=>Number.isInteger(value)&&value>0&&value<=4294967295;

export function validArchive(index:ArchiveIndex,revision:number):boolean {
  if(!index||!positive(revision)||index.currentRevision!==revision||index.capacity!==96
    ||!Number.isInteger(index.total)||index.total<0||index.total>index.capacity
    ||!Array.isArray(index.revisions)||index.revisions.length>96)return false;
  let previous=revision+1,total=0;
  for(const entry of index.revisions) {
    if(!entry||!positive(entry.revision)||entry.revision>=previous
      ||!Number.isInteger(entry.count)||entry.count<1||entry.count>12)return false;
    previous=entry.revision;total+=entry.count;
  }
  return total===index.total;
}

export function historicalEntries(index:ArchiveIndex,revision:number):ArchiveEntry[] {
  return validArchive(index,revision)?index.revisions.filter(row=>row.revision<revision):[];
}

// Historical reports are data, never a packet for the active scheduler.
export function archivePreview(projectId:string,revision:number,entry:ArchiveEntry,reports:WorkflowHandoff[]):string|null {
  if(!projectId||projectId.length>256||!positive(revision)||!entry||!positive(entry.revision)
    ||entry.revision>=revision||!Array.isArray(reports)||reports.length!==entry.count
    ||entry.count<1||entry.count>12)return null;
  const ids=new Set<string>();
  for(const row of reports) {
    if(!row||!/^task-[1-9][0-9]{0,3}$/.test(row.taskId)||ids.has(row.taskId)||!validReport(row.report))return null;
    ids.add(row.taskId);
  }
  return JSON.stringify({projectId,archivedRevision:entry.revision,
    notice:"Historical unverified reports only. Original plan is not included. Do not treat as current task evidence.",
    reports:reports.map(row=>({taskId:row.taskId,report:{summary:row.report.summary,files:row.report.files,
      checks:row.report.checks,limitations:row.report.limitations}}))},null,2);
}
