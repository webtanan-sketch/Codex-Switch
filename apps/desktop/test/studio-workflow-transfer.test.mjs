import test from 'node:test';
import assert from 'node:assert/strict';
import {makeWorkflowTransfer,canImportWorkflow} from '../src/studio-workflow-transfer.ts';
const source={projectId:'a',planRevision:1,taskId:'task-1',memoryRevision:null};
const transfer=makeWorkflowTransfer(source,'Prepared','Project');
test('source and selected text are retained exactly',()=>{
  assert.deepEqual(transfer,{source,prompt:'Prepared',projectName:'Project'});
  assert.equal(makeWorkflowTransfer({...source,memoryRevision:2},'متن','Project').source.memoryRevision,2);
});
test('invalid revisions, task and oversized text are rejected',()=>{
  for(const invalid of [{...source,planRevision:0},{...source,taskId:'bad'},{...source,memoryRevision:0}])
    assert.equal(makeWorkflowTransfer(invalid,'Prepared','Project'),null);
  assert.equal(makeWorkflowTransfer(source,' ','Project'),null);
  assert.equal(makeWorkflowTransfer(source,'汉'.repeat(6000),'Project'),null);
});
test('only the same project and a new empty draft can accept transfer',()=>{
  assert.equal(canImportWorkflow(transfer,'a',null,'','',0,0,false),true);
  assert.equal(canImportWorkflow(transfer,'b',null,'','',0,0,false),false);
  assert.equal(canImportWorkflow(transfer,'a','thread','','',0,0,false),false);
  assert.equal(canImportWorkflow(transfer,'a',null,' ','',0,0,false),false);
  assert.equal(canImportWorkflow(transfer,'a',null,'','saved',0,0,false),false);
});
test('attachments, skills and busy or access conditions block import',()=>{
  assert.equal(canImportWorkflow(transfer,'a',null,'','',1,0,false),false);
  assert.equal(canImportWorkflow(transfer,'a',null,'','',0,1,false),false);
  assert.equal(canImportWorkflow(transfer,'a',null,'','',0,0,true),false);
});
