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

export type PreparedPacket={standard:string|null;compact:string|null;standardBytes:number;compactBytes:number|null};
export function comparePromptVariants(standard:string,alternative:string):PreparedPacket {
  const base=measurePrompt(standard),candidate=measurePrompt(alternative);
  const improves=candidate.bytes<base.bytes&&candidate.fits;
  return {standard:base.fits?standard:null,compact:improves?alternative:null,
    standardBytes:base.bytes,compactBytes:improves?candidate.bytes:null};
}
