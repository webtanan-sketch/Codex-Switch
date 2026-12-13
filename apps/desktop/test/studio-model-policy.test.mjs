import test from 'node:test';
import assert from 'node:assert/strict';
import {classifyDraft,recommendRoute} from '../src/studio-model-policy.ts';

const row=(model,efforts,isDefault=false,inputModalities=['text','image'])=>({
  model,isDefault,inputModalities,supportedReasoningEfforts:efforts.map(reasoningEffort=>({reasoningEffort}))
});
const catalog={complete:true,models:[row('native-a',['xhigh','low','medium','high'],true),row('native-b',['minimal','high'])]};

test('English and Persian local task classification is conservative',()=>{
  assert.equal(classifyDraft('Summarize this README'),'eco');
  assert.equal(classifyDraft('ترجمه این متن'),'eco');
  assert.equal(classifyDraft('ادامه بده'),'balanced');
  assert.equal(classifyDraft('Implement a button'),'balanced');
  assert.equal(classifyDraft('Explain the security issue'),'deep');
  assert.equal(classifyDraft('بررسی معماري پروژه'),'deep');
  assert.equal(classifyDraft('x'.repeat(1801)),'deep');
});
test('extra context prevents automatic Eco',()=>{
  assert.equal(classifyDraft('Summarize this',true),'balanced');
  assert.equal(classifyDraft('Summarize security issues',true),'deep');
});
test('presets keep model identity and use only reported efforts',()=>{
  assert.deepEqual(recommendRoute(catalog,null,'eco',false),{model:'native-a',effort:'low'});
  assert.deepEqual(recommendRoute(catalog,'native-b','eco',false),{model:'native-b',effort:'minimal'});
  assert.deepEqual(recommendRoute(catalog,null,'balanced',false),{model:'native-a',effort:'medium'});
  assert.deepEqual(recommendRoute(catalog,'native-b','deep',false),{model:'native-b',effort:'high'});
});
test('unavailable preset, unknown model and unknown modalities fail closed',()=>{
  assert.equal(recommendRoute(catalog,'missing','eco',false),null);
  assert.equal(recommendRoute({complete:true,models:[row('a',['medium'],true)]},null,'deep',false),null);
  assert.equal(recommendRoute({complete:true,models:[row('a',['low'],true,null)]},null,'eco',false),null);
  assert.equal(recommendRoute({complete:true,models:[row('a',['future'],true)]},null,'balanced',false),null);
});
test('partial or ambiguous catalog cannot guess a default',()=>{
  assert.equal(recommendRoute({...catalog,complete:false},null,'eco',false),null);
  assert.equal(recommendRoute({complete:true,models:[row('a',['low'],true),row('b',['low'],true)]},null,'eco',false),null);
  assert.equal(recommendRoute({complete:true,models:[row('a',['low'])]},null,'eco',false),null);
  assert.deepEqual(recommendRoute({...catalog,complete:false},'native-a','eco',false),{model:'native-a',effort:'low'});
});
test('image support is required and never switches to a different model',()=>{
  const textOnly={complete:true,models:[row('text',['low'],true,['text']),row('image',['low'])]};
  assert.equal(recommendRoute(textOnly,null,'eco',true),null);
  assert.deepEqual(recommendRoute(textOnly,'image','eco',true),{model:'image',effort:'low'});
});
