import { test, expect } from '@playwright/test';

test('home opens the two apps and downloads without loading an editor', async ({ page }) => {
  const binaries = [];
  page.on('request', request => {
    if (request.url().includes('.wasm')) binaries.push(request.url());
  });
  await page.goto('/');
  await expect(page.locator('h2').first()).toHaveText('SCAD editor');
  await expect(page.locator('canvas,iframe')).toHaveCount(0);
  await expect(page.getByRole('link', { name: 'Open in browser' })).toHaveAttribute('href', 'https://scad.makerworkbox.com/');
  await expect(page.getByRole('link', { name: 'Open Cutlist' })).toHaveAttribute('href', 'https://cutlist.makerworkbox.com/');
  await expect(page.locator('.desktop')).toHaveAttribute('href', /releases\/tag\/workbox-v\d+\.\d+\.\d+$/);
  await expect(page.locator('.hf a[href$="#storehouse"]')).toHaveAttribute('href','https://scad.makerworkbox.com/#storehouse');
  await expect(page.getByRole('link', { name: 'Sponsor', exact: true })).toHaveCount(1);
  for (const width of [320, 375, 820, 1440]) {
    await page.setViewportSize({ width, height: 860 });
    await expect(page.getByRole('link', { name: 'Open in browser' })).toBeInViewport();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
  }
  expect(binaries).toEqual([]);
  await page.getByRole('link', { name: 'Saved projects' }).click();
  await expect(page).toHaveURL(/\/workspace\.html#home$/);
  await expect(page.locator('dialog[open]')).toBeVisible();
  await expect(page.locator('.wb-start [data-panel=projects]')).toBeEnabled();
});

test('launch links go to the app, and stored projects and share links stay on the apex', async ({ page }) => {
  await page.goto('/#storehouse');
  await expect(page).toHaveURL(/\/workbox\/#storehouse$/);
  await expect(page.locator('#workbox')).toHaveCount(1);
  await page.goto('/#kerfpath');
  await expect(page).toHaveURL(/\/cut-optimizer\/$/);
  await page.goto('/#planner');
  await expect(page).toHaveURL(/\/workspace\.html#planner$/);
  await page.goto('/#customizer');
  await expect(page.locator('#model-library')).toBeVisible();
  await page.goto('/?editor=classic#cad');
  await expect(page).toHaveURL(/\/workspace\.html\?editor=classic#cad$/);
});

test('the browser worker renders saved bin geometry with the Rust engine', async ({ page }) => {
  await page.goto('/');
  const geometry = await page.evaluate(async () => {
    const res = await fetch('/workbox/workbox.wasm.gz');
    const bytes = await new Response(res.body.pipeThrough(new DecompressionStream('gzip'))).arrayBuffer();
    const module = await WebAssembly.compile(bytes);
    const worker = new Worker('/workbox/worker.js', { type: 'module' });
    const result = await new Promise((resolve, reject) => {
      worker.onerror = e => reject(new Error(e.message));
      worker.onmessage = e => resolve(e.data);
      worker.postMessage({ module, request: JSON.stringify({ Bin: {
        hf: {
          case: 'Medium', pitch_x: 40.6, pitch_y: 55.5, height: 49.25, draft: 0.40717, gap: 0.75,
          gap_y: 0.75, wall: 1.2, reinforcement: 0.8, slope: 45, scoop: 0, distribution: 'One',
          snap_tenths: 10, tape_length: null, tape_width: null,
        },
        width: 2, depth: 1, height: 0, columns: 1, rows: 1, magnets: false, screws: false, scoop: false,
        finish: { lip: 'Standard', label: 'None', placement: 'Fill', front: false, units: 1, tape: 9, notches: false },
      } }) });
    });
    worker.terminate();
    if (result.error) throw Error(result.error);
    const axis = i => result.vertices.filter((_, n) => n % 3 === i);
    return [0,1,2].map(i => +(Math.max(...axis(i)) - Math.min(...axis(i))).toFixed(2));
  });
  expect(geometry).toEqual([80.45, 54.75, 49.25]);
});
