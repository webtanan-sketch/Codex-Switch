import test from 'node:test';
import assert from 'node:assert/strict';
import {analyzeWorkflow, setDependency, removeTask, createTask, starterWorkflow, MAX_TASKS} from '../src/studio-workflow.ts';

const node=(n,dependsOn=[])=>({id:`task-${n}`,title:`Task ${n}`,objective:'Evidence',role:'backend',policy:'balanced',dependsOn});
test('starter plan has deterministic layers and independent branches',()=>{
  const plan=starterWorkflow();
  assert.deepEqual(analyzeWorkflow(plan),{ok:true,stages:[['task-1'],['task-2','task-3'],['task-4'],['task-5'],['task-6']],edges:6,incomplete:plan.map(t=>t.id)});
  assert.equal(plan[0].policy,'deep');
});
test('cycles and self edges are refused without modifying input',()=>{
  const plan=starterWorkflow(),before=JSON.stringify(plan);
  assert.deepEqual(setDependency(plan,'task-1','task-6',true),{ok:false,problem:'cycle'});
  assert.deepEqual(setDependency(plan,'task-1','task-1',true),{ok:false,problem:'cycle'});
  assert.equal(JSON.stringify(plan),before);
});
test('unknown and repeated IDs or dependencies fail closed',()=>{
  assert.deepEqual(analyzeWorkflow([node(1,['task-2'])]),{ok:false,problem:'unknown-dependency'});
  assert.deepEqual(analyzeWorkflow([node(1),node(1)]),{ok:false,problem:'duplicate-id'});
  assert.deepEqual(analyzeWorkflow([node(1),node(2,['task-1','task-1'])]),{ok:false,problem:'dependency-limit'});
  assert.deepEqual(setDependency([node(1)],'task-3','task-1',true),{ok:false,problem:'unknown-dependency'});
});
test('bounds both dependency directions, depth and graph size',()=>{
  const fanout=[node(1),...Array.from({length:5},(_,i)=>node(i+2,['task-1']))];
  assert.deepEqual(analyzeWorkflow(fanout),{ok:false,problem:'dependency-limit'});
  const fanin=[...Array.from({length:5},(_,i)=>node(i+1)),node(6,['task-1','task-2','task-3','task-4','task-5'])];
  assert.deepEqual(analyzeWorkflow(fanin),{ok:false,problem:'dependency-limit'});
  const chain=Array.from({length:9},(_,i)=>node(i+1,i?[`task-${i}`]:[]));
  assert.deepEqual(analyzeWorkflow(chain),{ok:false,problem:'depth'});
  const full=Array.from({length:MAX_TASKS},(_,i)=>node(i+1));
  assert.equal(createTask(full,'qa'),null);
  assert.deepEqual(analyzeWorkflow([...full,node(13)]),{ok:false,problem:'capacity'});
});
test('removing a node removes all inbound references without mutating input',()=>{
  const plan=starterWorkflow();
  const next=removeTask(plan,'task-1');
  assert.equal(next.length,5);
  assert.deepEqual(next[0].dependsOn,[]);
  assert.deepEqual(plan[1].dependsOn,['task-1']);
  assert.equal(analyzeWorkflow(next).ok,true);
});
test('valid edits and incomplete objectives remain visible',()=>{
  const plan=[node(1),node(2)];
  const next=setDependency(plan,'task-2','task-1',true);
  assert.equal(next.ok,true);
  assert.deepEqual(analyzeWorkflow(next.tasks),{ok:true,stages:[['task-1'],['task-2']],edges:1,incomplete:[]});
  assert.deepEqual(setDependency(next.tasks,'task-2','task-1',true),next);
  assert.equal(analyzeWorkflow([{...node(1),objective:'  '}]).incomplete[0],'task-1');
  assert.equal(createTask(plan,'qa').id,'task-3');
  assert.deepEqual(analyzeWorkflow([{...node(1),title:'x'.repeat(101)}]),{ok:false,problem:'invalid-task'});
});
