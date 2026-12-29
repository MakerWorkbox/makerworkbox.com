import { readFileSync } from 'node:fs';
import { cpus } from 'node:os';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

// Legacy comparison only. Run against a trusted, already assembled website.
const root = pathToFileURL(resolve(process.argv[2] ?? 'dist', 'bins') + '/');
const start = performance.now();
const { default: createEngine } = await import(new URL('lib/openscad/openscad.js', root));
const { render } = await import(new URL('model.js', root));
const { make3mf } = await import(new URL('three-mf.js', root));
const source = readFileSync(new URL('lib/bin.scad', root));
const errors = [];
const engine = await createEngine({ print() {}, printErr(line) { errors.push(line); } });
const loadMs = performance.now() - start;
const design = {
  width: 2, depth: 1, height: 4, columns: 1, rows: 1, style: 'cullenect',
  units: 1, wall: 'back', position: 'fill', lip: 'normal',
};
const runs = [];
for (let index = 0; index < 11; index++) {
  const begin = performance.now();
  const mesh = render(engine, source, design);
  const rendered = performance.now();
  const bytes = make3mf(mesh).byteLength;
  const done = performance.now();
  const triangles = (mesh.byteLength - 84) / 50;
  if (!bytes || errors.some(line => /^ERROR:|WARNING:/.test(line))) {
    throw Error('Review engine output: ' + errors.join('\n'));
  }
  runs.push({ renderMs: rendered - begin, totalMs: done - begin, bytes, triangles });
}
console.log(JSON.stringify({
  cpu: cpus()[0].model, node: process.version, peakRssKiB: process.resourceUsage().maxRSS,
  loadMs, first: runs[0], warm: runs.slice(1),
}, null, 2));
