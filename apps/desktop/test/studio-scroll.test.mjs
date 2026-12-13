import test from 'node:test';
import assert from 'node:assert/strict';
import {isNearConversationEnd} from '../src/studio-scroll.ts';

test('follows short content and the bottom of long content', () => {
  assert.equal(isNearConversationEnd(0, 400, 200), true);
  assert.equal(isNearConversationEnd(600, 400, 1000), true);
});
test('keeps following near the bottom, including fractional positions', () => {
  assert.equal(isNearConversationEnd(536, 400, 1000), true);
  assert.equal(isNearConversationEnd(535.9, 400, 1000), false);
});
test('does not pull a reader down from earlier messages', () => {
  assert.equal(isNearConversationEnd(100, 400, 1000), false);
  assert.equal(isNearConversationEnd(-20, 400, 1000), false);
});
test('treats positive bottom overscroll as following', () => {
  assert.equal(isNearConversationEnd(650, 400, 1000), true);
});
