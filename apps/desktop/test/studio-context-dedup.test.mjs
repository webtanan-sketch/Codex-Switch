import test from 'node:test';
import assert from 'node:assert/strict';
import {deduplicateReports,comparePromptVariants,measurePrompt} from '../src/studio-context.ts';
import {prepareScheduledPacket} from '../src/studio-handoff.ts';
const long='متن مشترک "quoted"\n'.repeat(18);
const report=(taskId,summary=long)=>({taskId,report:{summary,files:'src/a.ts',checks:long,limitations:'Not verified'}});
function decode(json){
  const {columns,values,rows}=JSON.parse(json);
  return rows.map(row=>{const {taskId,...report}=Object.fromEntries(columns.map((key,i)=>[key,typeof row[i]==='number'?values[row[i]]:row[i]]));return {taskId,report};});
}
test('exact pooled fields round trip and task IDs remain literal',()=>{
  const original=[report('task-2'),report('task-1','task-2')];
  const result=deduplicateReports(original);
  assert.deepEqual(decode(result.json),original);
  assert.equal(JSON.parse(result.json).rows[0][0],'task-2');
  assert.equal(result.reusedFields,4);
});
test('near duplicates, whitespace and literal numeric strings are preserved',()=>{
  const original=[{taskId:'task-1',report:{summary:'01',files:'',checks:'a',limitations:'a '}},{taskId:'task-2',report:{summary:'1',files:'',checks:'A',limitations:' a'}}];
  const result=deduplicateReports(original);
  assert.equal(result.reusedFields,0);
  assert.deepEqual(decode(result.json),original);
});
test('deduplicated variant requires actual byte savings and both size limits',()=>{
  assert.equal(comparePromptVariants('abcdefghij','abcdef',{text:'abc',reusedFields:0}).deduplicated,null);
  assert.equal(comparePromptVariants('abcdefghij','abcdef',{text:'abcdefg',reusedFields:1}).deduplicated,null);
  assert.equal(comparePromptVariants('a'.repeat(10000),'a'.repeat(9000),{text:'a'.repeat(8500),reusedFields:2}).deduplicated,null);
  assert.equal(comparePromptVariants('abcdefghij','abcdef',{text:'abc',reusedFields:1}).deduplicated,'abc');
});
test('scheduled packet preserves provenance and excludes unrelated evidence',()=>{
  const ids=['task-1','task-2','task-3','task-4'];
  const tasks=[...ids.map(id=>({id,title:id,objective:'Goal',dependsOn:[]})),{id:'task-5',title:'QA',objective:'Goal',dependsOn:ids.slice(0,3)}];
  const reports=ids.map(id=>report(id));
  const packet=prepareScheduledPacket('p',2,tasks,reports,'task-5','Role brief');
  assert.ok(packet.deduplicated);assert.ok(packet.reusedFields>0);
  assert.ok(packet.deduplicatedBytes<packet.compactBytes);
  const line=packet.deduplicated.split('\n').find(line=>line.startsWith('{"columns":'));
  assert.deepEqual(decode(line),reports.slice(0,3));
  assert.ok(packet.deduplicated.includes('"planRevision":2'));
  assert.ok(packet.deduplicated.includes('unverified data'));
  assert.equal(measurePrompt(packet.deduplicated).bytes,packet.deduplicatedBytes);
});
