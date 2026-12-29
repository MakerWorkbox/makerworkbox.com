import test from 'node:test';
import assert from 'node:assert/strict';
import { projectFile } from './planner/project-file.js';

test('the desktop file contains only the chosen project and no browser queue references', () => {
  const project = {
    name: 'M3 · 基板',
    date: 123,
    favorite: false,
    layout: {
      profile: 'gf', width: 420, depth: 294, height: 4,
      bins: [{ x: 1, y: 2, w: 3, d: 1, text: 'A+B' }],
    },
    tools: { '#bins': '?width=3&depth=1', '#gridclick': '?plate_size=420%2C294' },
  };
  const saved = { ...project, queueId: 'browser-only', queued: 1, privateData: 'omit' };
  assert.deepEqual(JSON.parse(projectFile(saved)), { format: 'makerworkbox/project/1', project });
  assert.equal(saved.queueId, 'browser-only');
});

test('the desktop size limit is checked in UTF-8 bytes', () => {
  assert.throws(() => projectFile({ layout: 'é'.repeat(8 * 1024 * 1024) }), /16 MB/);
});
