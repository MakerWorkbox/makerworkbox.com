import { execFileSync } from 'node:child_process';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, statSync } from 'node:fs';

test('all dashboard destinations and bundled assets resolve locally', () => {
  const home = readFileSync('dist/index.html', 'utf8');
  const workspace = readFileSync('dist/workspace.html', 'utf8');
  const routes = Array.from(workspace.matchAll(/data-app="([^"]+)"/g), m => m[1]);
  assert.deepEqual(routes.sort(), ['/bins/', '/bins/about.html', '/bins/cases/', '/bins/enclosures/', '/bins/storehouse.html',
    '/cad/?embed=site', '/cut-optimizer/', '/gridclick/', '/labels/']);
  for (const asset of ['home.css', 'workbox.png', 'drawer.webp', 'organizer.webp']) {
    assert.ok(home.includes('/landing/' + asset));
    assert.ok(statSync('dist/landing/' + asset).size > 0);
  }
  const manifest = JSON.parse(readFileSync('dist/site.webmanifest'));
  assert.deepEqual(readFileSync('dist/cad/icon.svg'), readFileSync('apps/cad/source/app/public/icon.svg'));
  assert.ok(home.includes('src="/mark.svg"'));
  assert.equal(manifest.start_url, '/workspace.html');
  assert.ok(!home.includes('data-app='));
  assert.ok(home.includes('https://scad.makerworkbox.com/#storehouse'));
  assert.ok(home.includes('https://cutlist.makerworkbox.com/'));
  for (const file of ['workbox.wasm.gz','makerworkbox_browser.js','worker.js','app.js','index.html','licenses.txt'])
    assert.ok(statSync('dist/workbox/' + file).size > 0);
  assert.deepEqual(readFileSync('dist/mark.svg'), readFileSync('docs/logos/makerworkbox-transparent.svg'));
  const icons = ['/favicon.ico','/favicon-32.png','/favicon.svg','/apple-touch-icon.png','/site.webmanifest'];
  for (const asset of [...icons, ...manifest.icons.map(icon => icon.src)])
    assert.ok(statSync('dist' + asset).size > 0, asset);
  // The SCAD editor ships with relative assets and a local theme override.
  const editor = readFileSync('dist/cad/index.html', 'utf8');
  for (const [, asset] of editor.matchAll(/(?:src|href)="(\.\/[^"]+)"/g))
    assert.ok(statSync('dist/cad/' + asset).isFile(), asset);
  const revision = execFileSync('git', ['rev-parse', 'HEAD'], {encoding: 'utf8'}).trim();
  assert.ok(readFileSync('dist/bins/about.html', 'utf8').includes('https://github.com/MakerWorkbox/makerworkbox.com/tree/' + revision));
  assert.deepEqual(readFileSync('dist/bins/LICENSE.txt'), readFileSync('LICENSE'));
  assert.match(readFileSync('dist/cad/licenses.txt', 'utf8'), /GNU AFFERO GENERAL PUBLIC LICENSE/);
  const link = execFileSync('git', ['ls-files', '--stage', 'apps/cad/source'], { encoding: 'utf8' });
  const pin = link.match(/^160000 ([a-f0-9]{40}) /)?.[1];
  assert.ok(pin, 'SCAD must be a pinned Git submodule');
  assert.ok(readFileSync('dist/workbox/licenses.txt','utf8').includes('makerworkbox-scad/tree/' + pin));
  const rustEditor = readFileSync('dist/cad/editor/index.html', 'utf8');
  assert.ok(rustEditor.includes('makerworkbox-scad/tree/' + pin));
  const program = rustEditor.match(/src="\.\.\/(assets\/editor-[a-f0-9]{16}\/)editor\.js"/)?.[1];
  assert.ok(program, 'The editor must load from a folder named after its contents');
  assert.ok(readFileSync('dist/cad/' + program + 'editor.js', 'utf8').includes("'../" + program + "worker.js'"));
  for (const file of ['worker.js', 'workbox_web.js']) assert.ok(existsSync('dist/cad/' + program + file), file);
  for (const file of ['cad/' + program + 'workbox_web_bg.wasm', 'shell/makerworkbox_shell_bg.wasm']) {
    assert.equal(readFileSync('dist/' + file).readUInt32BE(0), 0x0061736d);
  }
  assert.match(readFileSync('dist/cad/editor/licenses.txt', 'utf8'), /GNU AFFERO GENERAL PUBLIC LICENSE/);
  assert.equal(JSON.parse(readFileSync('apps/cad/dist/version.json')).commit, pin);
  assert.ok(!existsSync('dist/cad/source.zip'));
  assert.ok(readFileSync('dist/bins/about.html','utf8').includes('https://github.com/MakerWorkbox/makerworkbox-scad/tree/' + pin));
  assert.ok(readFileSync('dist/bins/lib/openscad/engine.wasm').equals(
    readFileSync('apps/cad/source/wasm/dist/engine.wasm')));

  for (const route of ['/', '/workspace.html', ...routes].filter(route => !route.startsWith('/cad/'))) {
    const path = 'dist' + route + (route.endsWith('/') ? 'index.html' : '');
    const html = readFileSync(path, 'utf8');
    for (const icon of icons) assert.ok(html.includes('href="' + icon + '"'), path + ' ' + icon);
    if (['/labels/', '/cut-optimizer/'].includes(route)) {
      for (const [, asset] of html.matchAll(/(?:src|href)="([^"]+)"/g)) {
        const url = new URL(asset, 'http://localhost' + route);
        assert.ok(icons.includes(asset) || url.pathname.startsWith(route), asset);
        assert.ok(statSync('dist' + url.pathname).isFile(), asset);
      }
    }
  }
  assert.match(readFileSync('dist/labels/licenses.txt', 'utf8'), /Cullenect/);
});
