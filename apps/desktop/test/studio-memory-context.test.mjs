import test from 'node:test';
import assert from 'node:assert/strict';
import {emptyNotes} from '../src/studio-project-memory.ts';
import {recommendMemoryFields,sameMemory,selectMemory,formatSelectedMemory} from '../src/studio-memory-context.ts';
import {prepareScheduledPacket} from '../src/studio-handoff.ts';
const memory={revision:2,notes:{architecture:'معماری\n"JSON"',constraints:'Keep API',evidence:'Not run',openIssues:'Open'}};
const tasks=[{id:'task-1',title:'QA',objective:'Goal',dependsOn:[]}];
test('role suggestions are nonempty, ordered and do not select fields',()=>{
  assert.deepEqual(recommendMemoryFields('qa',memory),['constraints','evidence','openIssues']);
  assert.deepEqual(recommendMemoryFields('unknown',memory),[]);
  assert.deepEqual(recommendMemoryFields('qa',{revision:0,notes:emptyNotes()}),[]);
  assert.equal(selectMemory('p',1,'task-1',memory,[]),null);
});
test('only explicit fields are included verbatim in canonical order',()=>{
  const value=selectMemory('p',1,'task-1',memory,['evidence','architecture']);
  assert.deepEqual(value.notes,{architecture:memory.notes.architecture,evidence:'Not run'});
  assert.deepEqual(Object.keys(value.notes),['architecture','evidence']);
  assert.deepEqual(JSON.parse(formatSelectedMemory('p',1,'task-1',value)),{memoryRevision:2,notes:value.notes});
});
test('unknown, duplicate, blank and unsaved selections fail closed',()=>{
  for(const fields of [['unknown'],['evidence','evidence'],[]])assert.equal(selectMemory('p',1,'task-1',memory,fields),null);
  assert.equal(selectMemory('p',1,'task-1',{revision:1,notes:emptyNotes()},['evidence']),null);
  assert.equal(selectMemory('p',1,'task-1',{revision:0,notes:emptyNotes()},['evidence']),null);
});
test('revision or any text change requires a fresh review',()=>{
  assert.equal(sameMemory(memory,structuredClone(memory)),true);
  assert.equal(sameMemory(memory,{...memory,revision:3}),false);
  assert.equal(sameMemory(memory,{...memory,notes:{...memory.notes,openIssues:'Open '}}),false);
});
test('memory context cannot be reused across target scope or task',()=>{
  const value=selectMemory('p',1,'task-1',memory,['architecture']);
  assert.equal(formatSelectedMemory('q',1,'task-1',value),null);
  assert.equal(formatSelectedMemory('p',2,'task-1',value),null);
  assert.equal(formatSelectedMemory('p',1,'task-2',value),null);
  assert.equal(formatSelectedMemory('p',1,'task-1',{...value,notes:{evidence:'x'.repeat(1501)}}),null);
});
test('packet excludes memory by default and preserves selected data when requested',()=>{
  const base=prepareScheduledPacket('p',1,tasks,[],'task-1','Brief');
  assert.ok(!base.standard.includes('Selected project notes'));
  const selection=selectMemory('p',1,'task-1',memory,['architecture']);
  const packet=prepareScheduledPacket('p',1,tasks,[],'task-1','Brief',selection);
  assert.ok(packet.standard.includes('may be stale'));
  assert.ok(packet.standard.includes(JSON.stringify({memoryRevision:2,notes:selection.notes})));
  assert.ok(!packet.standard.includes('Keep API'));
  assert.equal(prepareScheduledPacket('p',2,tasks,[],'task-1','Brief',selection),null);
});
test('memory contributes to full packet size without silent truncation',()=>{
  const selection=selectMemory('p',1,'task-1',{revision:1,notes:{...emptyNotes(),architecture:'汉'.repeat(1500)}},['architecture']);
  const packet=prepareScheduledPacket('p',1,tasks,[],'task-1','汉'.repeat(4500),selection);
  assert.equal(packet.standard,null);assert.equal(packet.compact,null);assert.equal(packet.deduplicated,null);
});
