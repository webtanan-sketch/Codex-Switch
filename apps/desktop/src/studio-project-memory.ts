export const MEMORY_FIELDS=["architecture","constraints","evidence","openIssues"] as const;
export type MemoryField=typeof MEMORY_FIELDS[number];
export type ProjectNotes=Record<MemoryField,string>;
export type ProjectMemory={revision:number;notes:ProjectNotes};
export const MEMORY_FIELD_LIMIT=1500;
export function emptyNotes():ProjectNotes{return {architecture:"",constraints:"",evidence:"",openIssues:""};}
export function validNotes(notes:ProjectNotes):boolean{
  return !!notes&&typeof notes==="object"&&!Array.isArray(notes)
    &&Object.keys(notes).length===MEMORY_FIELDS.length
    &&MEMORY_FIELDS.every(key=>typeof notes[key]==="string"&&notes[key].length<=MEMORY_FIELD_LIMIT);
}
export function validMemory(value:ProjectMemory):boolean{
  return !!value&&Number.isInteger(value.revision)&&value.revision>=0&&value.revision<=4294967295
    &&validNotes(value.notes)&&(value.revision!==0||MEMORY_FIELDS.every(key=>value.notes[key]===""));
}
export function sameNotes(a:ProjectNotes,b:ProjectNotes):boolean{
  return MEMORY_FIELDS.every(key=>a[key]===b[key]);
}
