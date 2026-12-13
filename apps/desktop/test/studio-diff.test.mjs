import test from 'node:test';
import assert from 'node:assert/strict';
import {parseStudioDiff} from '../src/studio-diff.ts';

test('numbers context and changes on each side independently', () => {
  const rows = parseStudioDiff('@@ -10,3 +20,3 @@\n a\n-b\n+c\n d\n');
  assert.deepEqual(rows.map(r => [r.kind,r.oldLine,r.newLine]), [
    ['hunk',null,null],['context',10,20],['removed',11,null],['added',null,21],['context',12,22],
  ]);
});
test('distinguishes file headers from content with identical prefixes', () => {
  const rows = parseStudioDiff('--- a/file\n+++ b/file\n@@ -1 +1 @@\n---literal\n+++literal\n--- a/next\n');
  assert.deepEqual(rows.map(r => r.kind), ['meta','meta','hunk','removed','added','meta']);
});
test('supports zero-count hunks and resets at later hunks', () => {
  const rows = parseStudioDiff('@@ -0,0 +1,2 @@\n+a\n+b\n@@ -8 +9,0 @@\n-c');
  assert.deepEqual(rows.map(r => [r.oldLine,r.newLine]), [[null,null],[null,1],[null,2],[null,null],[8,null]]);
});
test('preserves no-newline markers and untrusted text', () => {
  const rows = parseStudioDiff('@@ -1 +1 @@\r\n-<old>\r\n\\ No newline at end of file\r\n+<script>\r\n');
  assert.equal(rows[2].kind,'meta');
  assert.equal(rows[3].text,'+<script>');
  assert.equal(rows[3].newLine,1);
});
test('leaves fragments without a hunk unnumbered and preserves empty input', () => {
  assert.deepEqual(parseStudioDiff('-old\n+new').map(r=>r.kind),['removed','added']);
  assert.deepEqual(parseStudioDiff(''),[]);
});
