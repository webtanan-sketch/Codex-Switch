import test from 'node:test';
import assert from 'node:assert/strict';
import {summarizeHandoffs} from '../src/studio-handoff.ts';
const task=(id,dependsOn=[])=>({id,title:id,objective:'Goal',dependsOn});
const row=taskId=>({taskId,report:{summary:'Report',files:'',checks:'Not run',limitations:'Unverified'}});
const tasks=[task('task-1'),task('task-2',['task-1']),task('task-3',['task-1']),task('task-4',['task-2','task-3'])];
test('initial coverage and direct prerequisites',()=>{
  const p=summarizeHandoffs(tasks,[]);
  assert.deepEqual(p.counts,{reported:0,ready:1,waiting:3,incomplete:0});
  assert.equal(p.percent,0);
  assert.equal(p.status.get('task-4'),'waiting');
});
test('report unlocks only direct dependents',()=>{
  const p=summarizeHandoffs(tasks,[row('task-1')]);
  assert.deepEqual(p.counts,{reported:1,ready:2,waiting:1,incomplete:0});
  assert.equal(p.percent,25);
  assert.equal(p.status.get('task-2'),'ready');
  assert.equal(p.status.get('task-4'),'waiting');
});
test('all reports count coverage but do not imply execution',()=>{
  const p=summarizeHandoffs(tasks,tasks.map(t=>row(t.id)));
  assert.equal(p.percent,100);
  assert.equal(p.counts.reported,4);
  assert.equal(summarizeHandoffs([],[]).percent,0);
});
test('incomplete tasks cannot be reported or unlock children',()=>{
  const plan=[{...tasks[0],objective:' '},...tasks.slice(1)];
  assert.equal(summarizeHandoffs(plan,[]).status.get('task-1'),'incomplete');
  assert.equal(summarizeHandoffs(plan,[row('task-1')]),null);
});
test('unknown, duplicate, invalid and orphaned reports fail closed',()=>{
  for(const rows of [[row('other')],[row('task-1'),row('task-1')],[row('task-2')],
    [{...row('task-1'),report:{summary:'bad'}}]]) assert.equal(summarizeHandoffs(tasks,rows),null);
});
test('invalid plan dependencies cannot display readiness',()=>{
  assert.equal(summarizeHandoffs([task('task-1',['task-2']),task('task-2',['task-1'])],[]),null);
  assert.equal(summarizeHandoffs([task('task-1',['other'])],[]),null);
});
