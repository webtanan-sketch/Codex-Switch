import test from 'node:test';
import assert from 'node:assert/strict';
import {groupCommandLogsByLocalDay} from '../src/studio-command-log-groups.ts';

function log(id, capturedAt) {
  return {intent:'1', id, name:id, exitCode:0, partial:false, redacted:false, capturedAt};
}

test('groups saved command logs by local day and sorts newest first', () => {
  const logs = [
    log('older-day', Date.parse('2026-12-18T13:00:00Z') / 1000),
    log('morning', Date.parse('2026-12-19T13:00:00Z') / 1000),
    log('later', Date.parse('2026-12-19T16:00:00Z') / 1000),
  ];

  const groups = groupCommandLogsByLocalDay(logs);

  assert.equal(groups.length, 2);
  assert.deepEqual(groups[0].logs.map(item => item.id), ['later', 'morning']);
  assert.deepEqual(groups[1].logs.map(item => item.id), ['older-day']);
  assert.ok(groups[0].date > groups[1].date);
});

test('returns no date groups when there are no retained command logs', () => {
  assert.deepEqual(groupCommandLogsByLocalDay([]), []);
});
