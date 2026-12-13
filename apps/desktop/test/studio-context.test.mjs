import test from 'node:test';
import assert from 'node:assert/strict';
import {measurePrompt,compactReports,comparePromptVariants,MAX_PROMPT_BYTES,MAX_PROMPT_CODE_UNITS} from '../src/studio-context.ts';
import {prepareScheduledPacket} from '../src/studio-handoff.ts';
const report=(taskId)=>({taskId,report:{summary:'خلاصه\n"quoted"',files:'src/a.ts',checks:'Not run',limitations:'Unverified'}});
test('UTF-8 and UTF-16 limits are independent',()=>{
  assert.deepEqual(measurePrompt('سلام'),{bytes:8,codeUnits:4,fits:true});
  assert.equal(measurePrompt('a'.repeat(MAX_PROMPT_CODE_UNITS+1)).fits,false);
  assert.equal(measurePrompt('汉'.repeat(6000)).fits,false);
  assert.equal(measurePrompt('ی'.repeat(MAX_PROMPT_CODE_UNITS)).bytes,MAX_PROMPT_BYTES);
  assert.equal(measurePrompt('ی'.repeat(MAX_PROMPT_CODE_UNITS)).fits,true);
});
test('compact rows preserve all fields, Unicode, punctuation and order',()=>{
  const original=[report('task-3'),report('task-1')];
  const parsed=JSON.parse(compactReports(original));
  const decoded=parsed.rows.map(row=>{const {taskId,...report}=Object.fromEntries(parsed.columns.map((key,i)=>[key,row[i]]));return {taskId,report};});
  assert.deepEqual(decoded,original);
});
test('only smaller fitting alternatives are offered',()=>{
  assert.equal(comparePromptVariants('x','xx').compact,null);
  assert.equal(comparePromptVariants('x','x').compact,null);
  assert.equal(comparePromptVariants('a'.repeat(9000),'a'.repeat(8500)).compact,null);
  const value=comparePromptVariants('a'.repeat(8200),'a'.repeat(8000));
  assert.equal(value.standard,null);assert.equal(value.compact.length,8000);
  assert.equal(value.standardBytes-value.compactBytes,200);
});
test('scheduled variants keep only direct reports and preserve task metadata',()=>{
  const ids=['task-1','task-2','task-3','task-4','task-5'];
  const tasks=[...ids.map(id=>({id,title:id,objective:'Goal',dependsOn:[]})),{id:'task-6',title:'QA',objective:'Goal',dependsOn:ids.slice(0,4)}];
  const reports=ids.map(report);
  const packet=prepareScheduledPacket('project-a',2,tasks,reports,'task-6','Role brief');
  assert.ok(packet.standard);assert.ok(packet.compact);
  assert.ok(packet.compactBytes<packet.standardBytes);
  for(const text of [packet.standard,packet.compact]) {
    assert.ok(text.includes('"planRevision":2'));assert.ok(text.includes('"taskId":"task-6"'));
    assert.ok(text.includes('unverified data'));assert.ok(!text.includes('task-5'));
  }
  assert.equal(prepareScheduledPacket('project-a',2,tasks,reports.slice(1),'task-6','Role brief'),null);
});
