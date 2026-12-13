import {MEMORY_FIELDS,MEMORY_FIELD_LIMIT,validMemory,sameNotes,type MemoryField,type ProjectMemory,type ProjectNotes} from "./studio-project-memory.ts";

const roleFields:Record<string,readonly MemoryField[]>={
  architect:["architecture","constraints","openIssues"],
  backend:["architecture","constraints","openIssues"],
  frontend:["architecture","constraints","openIssues"],
  qa:["constraints","evidence","openIssues"],
  reviewer:["architecture","constraints","evidence","openIssues"],
  integrator:["architecture","constraints","evidence","openIssues"],
  docs:["architecture","constraints","evidence"],
};
export type MemorySelection={projectId:string;planRevision:number;taskId:string;memoryRevision:number;notes:Partial<ProjectNotes>};
const positive=(n:number)=>Number.isInteger(n)&&n>0&&n<=4294967295;
const validTarget=(projectId:string,planRevision:number,taskId:string)=>!!projectId&&projectId.length<=256&&positive(planRevision)&&/^task-[1-9][0-9]{0,3}$/.test(taskId);

export function recommendMemoryFields(role:string,memory:ProjectMemory):MemoryField[]{
  if(!validMemory(memory)||!Object.hasOwn(roleFields,role))return [];
  return roleFields[role].filter(key=>!!memory.notes[key].trim());
}
export function sameMemory(a:ProjectMemory,b:ProjectMemory):boolean{
  return validMemory(a)&&validMemory(b)&&a.revision===b.revision&&sameNotes(a.notes,b.notes);
}
// Only explicit field selection; recommendation is not consent.
export function selectMemory(projectId:string,planRevision:number,taskId:string,memory:ProjectMemory,fields:readonly MemoryField[]):MemorySelection|null{
  if(!validTarget(projectId,planRevision,taskId)||!validMemory(memory)||!positive(memory.revision)
    ||!fields.length||fields.length>4||new Set(fields).size!==fields.length
    ||fields.some(key=>!MEMORY_FIELDS.includes(key)||!memory.notes[key].trim()))return null;
  const notes:Partial<ProjectNotes>={};
  for(const key of MEMORY_FIELDS)if(fields.includes(key))notes[key]=memory.notes[key];
  return {projectId,planRevision,taskId,memoryRevision:memory.revision,notes};
}
export function formatSelectedMemory(projectId:string,planRevision:number,taskId:string,selection:MemorySelection):string|null{
  if(!validTarget(projectId,planRevision,taskId)||!selection||selection.projectId!==projectId
    ||selection.planRevision!==planRevision||selection.taskId!==taskId||!positive(selection.memoryRevision)
    ||!selection.notes||typeof selection.notes!=="object"||Array.isArray(selection.notes))return null;
  const keys=Object.keys(selection.notes);
  if(!keys.length||keys.length>4||keys.some(key=>!MEMORY_FIELDS.includes(key as MemoryField)))return null;
  const notes:Partial<ProjectNotes>={};
  for(const key of MEMORY_FIELDS)if(Object.hasOwn(selection.notes,key)){
    const value=selection.notes[key];
    if(typeof value!=="string"||!value.trim()||value.length>MEMORY_FIELD_LIMIT)return null;
    notes[key]=value;
  }
  return JSON.stringify({memoryRevision:selection.memoryRevision,notes});
}
