import {measurePrompt} from "./studio-context.ts";
export type WorkflowDraftSource={projectId:string;planRevision:number;taskId:string;memoryRevision:number|null};
export type WorkflowTransfer={source:WorkflowDraftSource;prompt:string;projectName:string};
const positive=(n:number)=>Number.isInteger(n)&&n>0&&n<=4294967295;
export function makeWorkflowTransfer(source:WorkflowDraftSource,prompt:string,projectName:string):WorkflowTransfer|null{
  if(!source.projectId||source.projectId.length>256||!positive(source.planRevision)
    ||!/^task-[1-9][0-9]{0,3}$/.test(source.taskId)
    ||(source.memoryRevision!==null&&!positive(source.memoryRevision))
    ||!prompt.trim()||!measurePrompt(prompt).fits)return null;
  return {source:{...source},prompt,projectName};
}
export function canImportWorkflow(transfer:WorkflowTransfer|null,projectId:string,threadId:string|null,prompt:string,
    savedPrompt:string,attachments:number,skills:number,blocked:boolean):boolean{
  return !!transfer&&transfer.source.projectId===projectId&&threadId===null&&prompt===""&&savedPrompt===""
    &&attachments===0&&skills===0&&!blocked&&!!makeWorkflowTransfer(transfer.source,transfer.prompt,transfer.projectName);
}
