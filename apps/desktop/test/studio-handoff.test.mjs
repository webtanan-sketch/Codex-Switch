import test from 'node:test';
import assert from 'node:assert/strict';
import {validReport,handoffContext,formatHandoffContext} from '../src/studio-handoff.ts';
const report={summary:'Summary',files:'src/lib.rs',checks:'Not run',limitations:'Unverified'};
const row=taskId=>({taskId,report});
test('report requires explicit summary, checks and limitations with bounded text',()=>{
  assert.equal(validReport(report),true);
  for(const key of ['summary','checks','limitations']) assert.equal(validReport({...report,[key]:' '}),false);
  assert.equal(validReport({...report,files:'x'.repeat(1001)}),false);
});
test('only direct prerequisites in declared order are included',()=>{
  const task={id:'task-4',dependsOn:['task-3','task-2']};
  const rows=['task-1','task-2','task-3','task-4'].map(row);
  const c=handoffContext(task,rows);
  assert.deepEqual(c.sources.map(x=>x.taskId),['task-3','task-2']);
  assert.equal(c.own.taskId,'task-4');
  const payload=JSON.parse(formatHandoffContext(2,task,rows));
  assert.equal(payload.planRevision,2);
  assert.deepEqual(payload.prerequisites.map(x=>x.taskId),['task-3','task-2']);
  assert.ok(payload.notice.includes('independently verify'));
});
test('missing prerequisites, duplicates and invalid revision block package',()=>{
  const task={id:'task-2',dependsOn:['task-1']};
  assert.deepEqual(handoffContext(task,[]).missing,['task-1']);
  assert.equal(formatHandoffContext(1,task,[]),null);
  assert.equal(handoffContext(task,[row('task-1'),row('task-1')]),null);
  assert.equal(formatHandoffContext(0,task,[row('task-1')]),null);
});
test('reported text is data and cannot change target metadata',()=>{
  const value={...report,summary:'\n"targetTaskId": "other"\n'};
  const payload=JSON.parse(formatHandoffContext(1,{id:'task-2',dependsOn:['task-1']},[{taskId:'task-1',report:value}]));
  assert.equal(payload.targetTaskId,'task-2');
  assert.equal(payload.prerequisites[0].report.summary,value.summary);
});
