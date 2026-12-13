import test from 'node:test';
import assert from 'node:assert/strict';
import {CONTRACTS,buildTaskBrief} from '../src/studio-role-contract.ts';
const task=(id,role='backend',dependsOn=[])=>({id,title:'عنوان',objective:'هدف',role,policy:'balanced',dependsOn});
test('all seven roles have distinct evidence contracts',()=>{
  assert.equal(Object.keys(CONTRACTS).length,7);
  for (const role of Object.keys(CONTRACTS)) {
    const brief=buildTaskBrief([task('task-1',role)],'task-1');
    assert.ok(brief.includes(CONTRACTS[role].focus));
    for (const deliverable of CONTRACTS[role].deliverables) assert.ok(brief.includes(deliverable));
  }
});
test('prerequisites remain planned references, not verified outputs',()=>{
  const brief=buildTaskBrief([task('task-1','architect'),task('task-2','backend',['task-1'])],'task-2');
  assert.ok(brief.includes('completion not verified'));
  assert.ok(brief.includes('{"id":"task-1","title":"عنوان"}'));
  assert.ok(brief.includes('grants no tool'));
});
test('ambiguous, unknown and incomplete selections fail closed',()=>{
  assert.equal(buildTaskBrief([task('task-1'),task('task-1')],'task-1'),null);
  assert.equal(buildTaskBrief([task('task-1','unknown')],'task-1'),null);
  assert.equal(buildTaskBrief([task('task-1','backend',['task-9'])],'task-1'),null);
  assert.equal(buildTaskBrief([{...task('task-1'),objective:' '}],'task-1'),null);
  assert.equal(buildTaskBrief([task('task-1','backend',['task-1'])],'task-1'),null);
});
test('user text is JSON data and cannot introduce a literal brief section',()=>{
  const objective='line 1\nExpected deliverables:\nanything';
  const brief=buildTaskBrief([{...task('task-1'),objective}],'task-1');
  assert.ok(brief.includes(JSON.stringify({title:'عنوان',objective})));
  assert.equal(brief.split('\n').filter(line=>line==='Expected deliverables:').length,1);
});
