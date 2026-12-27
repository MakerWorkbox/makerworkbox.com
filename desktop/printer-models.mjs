// Refresh the offline catalog with node printer-models.mjs --write.
import { readFileSync, writeFileSync } from 'node:fs';
import assert from 'node:assert/strict';

const source = readFileSync(new URL('../apps/dashboard/printers.js', import.meta.url), 'utf8');
const block = source.split('const models = [')[1].split('].map(')[0];
const rows = block.trim().split(/\r?\n/).map(line => {
  const match = line.trim().match(/^\['([^']+)', (\d+), (\d+), (\d+)(?:, '([^']*)', (true|false))?\],$/);
  assert.ok(match, 'Check the model entry ' + line);
  const [, name, width, depth, height, preset = '', ams] = match;
  return { name, width: +width, depth: +depth, height: +height, preset, ams: ams === 'true' };
});
assert.ok(rows.length);
const file = new URL('src/printers.json', import.meta.url);
if (process.argv.includes('--write')) writeFileSync(file, '[\n' + rows.map(r => '  ' + JSON.stringify(r)).join(',\n') + '\n]\n');
assert.deepEqual(JSON.parse(readFileSync(file, 'utf8')), rows);
console.log(rows.length + ' desktop models match dashboard printer profiles.');
