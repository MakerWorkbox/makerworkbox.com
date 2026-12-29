import { test, expect } from '@playwright/test';
import { createServer } from 'node:http';
import { once } from 'node:events';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';

const worker = readFileSync(new URL('../../dashboard/offline-worker.js', import.meta.url), 'utf8');

for (const scope of ['/', '/cad/']) {
  test(`SCAD reload gets fresh HTML and branding with ${scope} offline support`, async ({
    page,
    context,
  }) => {
    let version = 'first';
    let inject = '';
    let unavailable = false;
    const prefix = scope === '/' ? 'workbox-site-' : 'makerworkbox-scad-';
    const server = createServer((req, res) => {
      const path = new URL(req.url, 'http://localhost').pathname;
      const assets = {
        [`/cad/assets/lazy-${version}.js`]: version,
        '/cad/index.html': `<body><input><img src="icon.svg">${version}</body>`,
        '/cad/icon.svg': `<svg xmlns="http://www.w3.org/2000/svg" width="${version.length}" height="1"/>`,
      };
      if (unavailable && path === '/cad/') {
        res.writeHead(503).end();
      } else if (path === scope + 'service-worker.js') {
        const files = Object.entries(assets).map(([url, bytes]) => [
          url,
          'sha256-' + createHash('sha256').update(bytes).digest('base64'),
        ]);
        res.setHeader('Content-Type', 'text/javascript');
        res.end(
          `const prefix='${prefix}',version='${version}',files=${JSON.stringify(files)};\n${worker}`,
        );
      } else if (path === '/cad/' || path === '/cad/index.html') {
        res.setHeader('Content-Type', 'text/html');
        res.end(assets['/cad/index.html'].replace('</body>', inject + '</body>'));
      } else if (path.startsWith('/cad/assets/') && assets[path]) {
        res.end(assets[path]);
      } else if (path === '/cad/icon.svg') {
        res.setHeader('Content-Type', 'image/svg+xml');
        res.end(assets[path]);
      } else {
        res.writeHead(404).end();
      }
    });
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    try {
      const origin = 'http://127.0.0.1:' + server.address().port;
      await page.goto(origin + '/cad/?embed=site');
      await page.evaluate(async (scope) => {
        await navigator.serviceWorker.register(scope + 'service-worker.js');
        await navigator.serviceWorker.ready;
      }, scope);
      await page.reload();
      await page.locator('input').fill('keep my edit');
      const other = await context.newPage();
      await other.goto(page.url());
      unavailable = true;
      await other.reload();
      await expect(other.locator('body')).toHaveText('first');
      unavailable = false;
      version = 'second';
      await other.reload();
      await expect(other.locator('body')).toHaveText('second', { timeout: 3000 });
      await expect.poll(() => other.locator('img').evaluate((img) => img.naturalWidth)).toBe(6);
      if (scope === '/cad/') {
        inject =
          '<script type="module" src="https://static.cloudflareinsights.com/beacon.min.js/example" defer></script>\n';
        version = 'third';
        const update = () =>
          page.evaluate(async () => {
            const reg = await navigator.serviceWorker.ready;
            await reg.update();
            const w = reg.installing || reg.waiting;
            if (!w) return reg.active.state;
            return new Promise((resolve) => {
              const check = () => {
                if (['activated', 'redundant'].includes(w.state)) resolve(w.state);
              };
              w.addEventListener('statechange', check);
              check();
            });
          });
        expect(await update()).toBe('activated');
        inject += '<b>unexpected change</b>';
        version = 'bad';
        expect(await update()).toBe('redundant');
      }
      await expect(page.locator('input')).toHaveValue('keep my edit');
      await context.setOffline(true);
      expect(
        await page.evaluate(async () => (await fetch('/cad/assets/lazy-first.js')).text()),
      ).toBe('first');
      await other.reload();
      await expect(other.locator('body')).toHaveText(scope === '/cad/' ? 'third' : 'first');
      await expect(other.locator('script')).toHaveCount(0);
      await expect.poll(() => other.locator('img').evaluate((img) => img.naturalWidth)).toBe(5);
    } finally {
      server.closeAllConnections();
      server.close();
    }
  });
}

test('an open Rust editor keeps its build when the project editor worker takes over', async ({
  page,
  context,
}) => {
  let version = 'first';
  const server = createServer((req, res) => {
    const path = new URL(req.url, 'http://localhost').pathname;
    const program = `/cad/assets/editor-${version}/`;
    const assets = {
      '/cad/editor/index.html': `<body><script type="module" src="../assets/editor-${version}/editor.js"></script></body>`,
      [program + 'editor.js']: `document.body.dataset.build = '${version}';
        window.render = async () => (await fetch('../assets/editor-${version}/worker.js')).text();`,
      [program + 'worker.js']: version,
      '/cad/index.html': '<body>Projects</body>',
    };
    const file = path.endsWith('/') ? path + 'index.html' : path;
    const scope = path.replace('service-worker.js', '');
    if (path.endsWith('service-worker.js')) {
      const files = Object.entries(assets).map(([url, bytes]) => [
        url,
        'sha256-' + createHash('sha256').update(bytes).digest('base64'),
      ]);
      const prefix = scope === '/' ? 'workbox-site-' : 'makerworkbox-scad-';
      res.setHeader('Content-Type', 'text/javascript');
      res.end(
        `const prefix='${prefix}',version='${version}',files=${JSON.stringify(files)};\n${worker}`,
      );
    } else if (assets[file]) {
      res.setHeader('Content-Type', file.endsWith('.html') ? 'text/html' : 'text/javascript');
      res.setHeader('Cache-Control', 'no-store');
      res.end(assets[file]);
    } else {
      res.writeHead(404).end('missing');
    }
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  try {
    const origin = 'http://127.0.0.1:' + server.address().port;
    const register = (target, scope) =>
      target.evaluate(async (scope) => {
        const reg = await navigator.serviceWorker.register(scope + 'service-worker.js');
        const w = reg.installing || reg.waiting || reg.active;
        while (w.state !== 'activated')
          await new Promise((resolve) => w.addEventListener('statechange', resolve, { once: true }));
      }, scope);
    await page.goto(origin + '/cad/editor/?embed=site');
    await register(page, '/');
    await page.reload();
    await expect(page.locator('body')).toHaveAttribute('data-build', 'first');
    expect(await page.evaluate(() => render())).toBe('first');

    version = 'second';
    const projects = await context.newPage();
    await projects.goto(origin + '/cad/');
    await register(projects, '/cad/');
    await expect
      .poll(() => page.evaluate(() => navigator.serviceWorker.controller.scriptURL))
      .toBe(origin + '/cad/service-worker.js');
    expect(await page.evaluate(() => render())).toBe('first');

    await page.reload();
    await expect(page.locator('body')).toHaveAttribute('data-build', 'second');
    expect(await page.evaluate(() => render())).toBe('second');
    await context.setOffline(true);
    await page.reload();
    await expect(page.locator('body')).toHaveAttribute('data-build', 'second');
    expect(await page.evaluate(() => render())).toBe('second');
  } finally {
    server.closeAllConnections();
    server.close();
  }
});
