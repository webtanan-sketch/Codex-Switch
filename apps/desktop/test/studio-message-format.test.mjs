import test from 'node:test';
import assert from 'node:assert/strict';
import {parseStudioMessage} from '../src/studio-message-format.ts';

test('keeps Persian prose and untrusted HTML or links as literal text', () => {
  const text = 'سلام <script>alert(1)</script>\n![image](https://example.com/a.png)';
  assert.deepEqual(parseStudioMessage(text), [{kind:'text',text}]);
});
test('separates headings and fenced code while preserving indentation', () => {
  assert.deepEqual(parseStudioMessage('## نتیجه\n```python\nif True:\n    print(1)\n```\nتمام'), [
    {kind:'heading',level:2,text:'نتیجه'},
    {kind:'code',language:'python',text:'if True:\n    print(1)',complete:true},
    {kind:'text',text:'تمام'},
  ]);
});
test('handles streaming incomplete fences without turning code into markup', () => {
  assert.deepEqual(parseStudioMessage('~~~html\n<h1>hello</h1>'), [
    {kind:'code',language:'html',text:'<h1>hello</h1>',complete:false},
  ]);
});
test('requires a closing fence of the same marker and sufficient length', () => {
  assert.deepEqual(parseStudioMessage('````js\r\n```\r\n~~~\r\n````'), [
    {kind:'code',language:'js',text:'```\n~~~',complete:true},
  ]);
});
test('does not silently consume unsupported fence metadata', () => {
  const text = '```js <img src=x>\nline';
  assert.deepEqual(parseStudioMessage(text), [{kind:'text',text}]);
});
