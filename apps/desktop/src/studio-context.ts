// Local input sizing only. Byte counts are not tokenizer estimates.
import type {WorkflowHandoff} from "./studio-handoff.ts";
export const MAX_PROMPT_BYTES=16*1024;
export const MAX_PROMPT_CODE_UNITS=8192;

export function measurePrompt(text:string) {
  const bytes=new TextEncoder().encode(text).length;
  const codeUnits=text.length;
  return {bytes,codeUnits,fits:bytes<=MAX_PROMPT_BYTES&&codeUnits<=MAX_PROMPT_CODE_UNITS};
}

// A lossless tabular representation; explicit column names preserve meaning.
// Never summarize, trim, normalize, or omit any report field.
export function compactReports(reports:readonly WorkflowHandoff[]):string {
  return JSON.stringify({columns:["taskId","summary","files","checks","limitations"],
    rows:reports.map(({taskId,report})=>[taskId,report.summary,report.files,report.checks,report.limitations])});
}

// Pool only repeated, exact, nonempty report text. Task identifiers stay literal.
// String cells are literal; integer cells are zero-based indexes into values.
export function deduplicateReports(reports:readonly WorkflowHandoff[]) {
  const rows=reports.map(({taskId,report})=>[taskId,report.summary,report.files,report.checks,report.limitations]);
  const counts=new Map<string,number>();
  for(const row of rows)for(const value of row.slice(1)) {
    if(value!=="")counts.set(value,(counts.get(value)??0)+1);
  }
  const values=[...counts].filter(([,count])=>count>1).map(([value])=>value);
  const indexes=new Map(values.map((value,index)=>[value,index]));
  const reusedFields=values.reduce((sum,value)=>sum+(counts.get(value)??1)-1,0);
  return {json:JSON.stringify({columns:["taskId","summary","files","checks","limitations"],values,
    rows:rows.map(row=>[row[0],...row.slice(1).map(value=>indexes.get(value)??value)])}),reusedFields};
}

export type PreparedPacket={standard:string|null;compact:string|null;standardBytes:number;compactBytes:number|null;
  deduplicated:string|null;deduplicatedBytes:number|null;reusedFields:number};
export function comparePromptVariants(standard:string,alternative:string,dedup?:{text:string;reusedFields:number}):PreparedPacket {
  const base=measurePrompt(standard),candidate=measurePrompt(alternative);
  const improves=candidate.bytes<base.bytes&&candidate.fits;
  const pooled=dedup?measurePrompt(dedup.text):null;
  const poolImproves=!!dedup&&dedup.reusedFields>0&&!!pooled&&pooled.fits
    &&pooled.bytes<base.bytes&&(!improves||pooled.bytes<candidate.bytes);
  return {standard:base.fits?standard:null,compact:improves?alternative:null,
    standardBytes:base.bytes,compactBytes:improves?candidate.bytes:null,
    deduplicated:poolImproves?dedup.text:null,deduplicatedBytes:poolImproves?pooled.bytes:null,
    reusedFields:poolImproves?dedup.reusedFields:0};
}
