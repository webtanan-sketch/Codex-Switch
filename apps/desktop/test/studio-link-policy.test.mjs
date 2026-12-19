import test from 'node:test';
import assert from 'node:assert/strict';
import {safeExternalUrl} from '../src/studio-link-policy.ts';

test('allows explicit HTTP and HTTPS links without credentials', () => {
  assert.equal(safeExternalUrl('https://example.com/path?q=1'), 'https://example.com/path?q=1');
  assert.equal(safeExternalUrl('http://localhost:3000'), 'http://localhost:3000/');
});

test('blocks script, data, file, mail and relative URLs', () => {
  for (const value of [
    'javascript:alert(1)', 'data:text/html,<script>alert(1)</script>',
    'file:///C:/Users/test/secret.txt', 'mailto:test@example.com', '../docs/file.md',
    '//example.com/path', '',
  ]) assert.equal(safeExternalUrl(value), null, value);
});

test('blocks malformed, credential-bearing and oversized URLs', () => {
  assert.equal(safeExternalUrl('https://user:password@example.com'), null);
  assert.equal(safeExternalUrl('https://'), null);
  assert.equal(safeExternalUrl(`https://example.com/${'x'.repeat(4090)}`), null);
});
