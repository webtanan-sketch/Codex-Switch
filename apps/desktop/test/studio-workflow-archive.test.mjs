import test from 'node:test';
import assert from 'node:assert/strict';
import {validArchive,historicalEntries,archivePreview} from '../src/studio-workflow-archive.ts';
const index={currentRevision:3,total:4,capacity:96,revisions:[{revision:3,count:1},{revision:2,count:2},{revision:1,count:1}]};
const report={taskId:'task-1',report:{summary:'Historical evidence',files:'src/lib.rs',checks:'Not run',limitations:'Unverified'}};
test('index counts current reports but historical selector excludes them',()=>{
  assert.equal(validArchive(index,3),true);
  assert.deepEqual(historicalEntries(index,3),index.revisions.slice(1));
  assert.deepEqual(historicalEntries(index,2),[]);
});
test('invalid count, ordering, duplicate or future revision fails closed',()=>{
  for(const value of [{...index,total:5},{...index,capacity:100},{...index,revisions:[...index.revisions].reverse()},
    {...index,revisions:[{revision:4,count:4}]},{...index,revisions:[{revision:2,count:2},{revision:2,count:2}]},
    {...index,revisions:[{revision:2,count:13}],total:13}])assert.equal(validArchive(value,3),false);
});
test('preview is explicitly historical and cannot include active revision',()=>{
  const text=archivePreview('project-a',3,{revision:1,count:1},[report]);
  const value=JSON.parse(text);
  assert.equal(value.archivedRevision,1);assert.equal(value.projectId,'project-a');
  assert.match(value.notice,/Original plan is not included/);
  assert.equal(archivePreview('project-a',3,{revision:3,count:1},[report]),null);
});
test('inconsistent or duplicate report sets cannot be previewed',()=>{
  assert.equal(archivePreview('p',3,{revision:1,count:2},[report]),null);
  assert.equal(archivePreview('p',3,{revision:1,count:2},[report,report]),null);
  assert.equal(archivePreview('p',3,{revision:1,count:1},[{...report,taskId:'bad'}]),null);
});
