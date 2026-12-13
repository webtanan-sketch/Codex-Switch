import test from 'node:test';
import assert from 'node:assert/strict';
import {emptyNotes,validNotes,validMemory,sameNotes} from '../src/studio-project-memory.ts';
test('fresh memory is empty and revision zero cannot contain text',()=>{
  assert.equal(validMemory({revision:0,notes:emptyNotes()}),true);
  assert.equal(validMemory({revision:0,notes:{...emptyNotes(),architecture:'a'}}),false);
});
test('fields are bounded by UTF-16 units and unknown keys fail',()=>{
  assert.equal(validNotes({...emptyNotes(),evidence:'😀'.repeat(750)}),true);
  assert.equal(validNotes({...emptyNotes(),evidence:'😀'.repeat(751)}),false);
  assert.equal(validNotes({...emptyNotes(),secret:'x'}),false);
  assert.equal(validNotes({...emptyNotes(),architecture:1}),false);
});
test('comparison preserves exact Unicode and whitespace',()=>{
  const a={...emptyNotes(),architecture:'معماری'};
  assert.equal(sameNotes(a,{...a}),true);
  assert.equal(sameNotes(a,{...a,architecture:'معماری '}),false);
});
test('invalid revisions are rejected and cleared saved memory is valid',()=>{
  for(const revision of [-1,0.5,4294967296,NaN])assert.equal(validMemory({revision,notes:emptyNotes()}),false);
  assert.equal(validMemory({revision:2,notes:emptyNotes()}),true);
});
