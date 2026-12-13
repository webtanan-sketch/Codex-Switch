import test from 'node:test';
import assert from 'node:assert/strict';
import {planNextTasks,prepareScheduledBrief,MAX_PREPARED_BYTES} from '../src/studio-handoff.ts';
const task=(id,dependsOn=[])=>({id,title:id,objective:'Goal',dependsOn});
const row=(taskId,summary='Evidence')=>({taskId,report:{summary,files:'src/lib.rs',checks:'Not run',limitations:'Unverified'}});
const tasks=[task('task-3',['task-1']),task('task-2',['task-1']),task('task-1'),task('task-4',['task-2','task-3'])];
test('deterministic order uses logical stage then plan order',()=>{
  assert.deepEqual(planNextTasks(tasks,[]).candidates,[{id:'task-1',stage:1}]);
  assert.deepEqual(planNextTasks(tasks,[row('task-1')]).candidates,[{id:'task-3',stage:2},{id:'task-2',stage:2}]);
});
test('waiting and reported tasks cannot be prepared',()=>{
  assert.equal(prepareScheduledBrief('p',1,tasks,[],'task-4','Brief'),null);
  assert.equal(prepareScheduledBrief('p',1,tasks,[row('task-1')],'task-1','Brief'),null);
  assert.equal(prepareScheduledBrief('p',0,tasks,[],'task-1','Brief'),null);
});
test('packet references revision and only direct reports',()=>{
  const text=prepareScheduledBrief('p',2,tasks,[row('task-1','Root evidence'),row('task-2','Second'),row('task-3','Third')],'task-4','Role brief');
  assert.ok(text.includes('"planRevision":2'));
  assert.ok(text.includes('Second')&&text.includes('Third'));
  assert.ok(!text.includes('Root evidence'));
  assert.ok(text.includes('unverified data'));
});
test('blocked, empty and all-reported states are distinct',()=>{
  assert.equal(planNextTasks([],[]).state,'empty');
  assert.equal(planNextTasks([{...task('task-1'),title:''}],[]).state,'blocked');
  assert.equal(planNextTasks(tasks,tasks.map(t=>row(t.id))).state,'reported');
  assert.equal(planNextTasks(tasks,[row('task-4')]),null);
});
test('oversized UTF-8 packet is not silently truncated',()=>{
  assert.equal(prepareScheduledBrief('p',1,tasks,[],'task-1','ی'.repeat(MAX_PREPARED_BYTES)),null);
  assert.ok(prepareScheduledBrief('p',1,tasks,[],'task-1','Brief'));
});
