import { test, expect } from '@playwright/test';
import { unzipSync, strFromU8 } from 'fflate';

for (const path of [
  '/bins/',
  '/bins/storehouse.html',
  '/gridclick/?plate_size=84,84&bed_size=50,100&original_part=stack',
]) {
  test('prepare explicit slicer links for ' + path, async ({ page }) => {
    let transfers = 0;
    page.on('request', (r) => {
      if (r.method() === 'POST') transfers++;
    });
    await page.goto(path);
    if (path.startsWith('/gridclick')) {
      await expect(page.locator('#status')).toHaveText('Preview ready', { timeout: 20000 });
      await expect(page.locator('#slicer')).toBeDisabled();
      await page.click('#export-button');
    }
    await page.locator('#slicer').click({ timeout: 20000 });
    const picker = page.locator('.slicer-picker');
    await expect(picker).toBeVisible();
    await expect
      .poll(() =>
        picker
          .locator('.slicer-icon')
          .evaluateAll((icons) => icons.filter((icon) => icon.getBBox().width > 0).length),
      )
      .toBe(5);
    await expect(picker.getByRole('button', { name: 'Download 3MF for Cura' })).toBeVisible();
    const download = page.waitForEvent('download');
    await picker.getByText(/Download 3MF for PrusaSlicer/).click();
    const fs = await import('node:fs');
    const original = fs.readFileSync(await (await download).path());
    expect(unzipSync(original)['3D/3dmodel.model']).toBeTruthy();
    expect(transfers).toBe(0);
    await picker.getByText('Prepare slicer links').click();
    const anchors = picker.locator('a');
    await expect(anchors).toHaveCount(3);
    expect(
      await anchors.locator('use').evaluateAll((marks) => marks.map((mark) => mark.getAttribute('href'))),
    ).toEqual(['orca', 'bambu', 'creality'].map((id) => '/bins/slicers/marks.svg#' + id));
    const urls = await anchors.evaluateAll((links) => links.map((a) => a.href));
    const url = new URL(urls[0]).searchParams.get('file');
    expect(url.startsWith(new URL(page.url()).origin + '/slicer/projects/')).toBeTruthy();
    expect(url.endsWith('.3mf')).toBeTruthy();
    expect(urls).toEqual(
      ['orcaslicer', 'bambustudio', 'crealityprintlink'].map((s) => s + '://open?file=' + url),
    );
    const response = await page.request.get(url);
    expect(response.ok()).toBeTruthy();
    expect((await response.body()).equals(original)).toBeTruthy();
    expect(transfers).toBe(1);
    await page.keyboard.press('Escape');
    await expect(picker).toHaveCount(0);
  });
}
test('slicer logos and local downloads fit on a phone in dark mode', async ({ page }, info) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('/bins/');
  await page.click('#slicer');
  const dialog = page.locator('.slicer-picker');
  await expect(dialog.locator('.prepare')).toBeVisible();
  await expect(dialog.locator('.slicer-icon')).toHaveCount(5);
  await expect.poll(() => dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await dialog.screenshot({ path: info.outputPath('slicer-phone.png') });
  const dl = page.waitForEvent('download');
  await dialog.getByRole('button', { name: 'Download 3MF for Cura' }).click();
  expect((await dl).suggestedFilename()).toMatch(/\.3mf$/);
  await dialog.locator('.prepare').click();
  await expect(dialog.locator('.slicer-links a')).toHaveCount(3);
  await dialog.screenshot({ path: info.outputPath('slicer-ready.png') });
  const links = dialog.locator('.slicer-links a,.manual');
  for (const scheme of ['light', 'dark']) {
    await page.emulateMedia({ colorScheme: scheme });
    const colors = new Set();
    for (const link of await links.all()) {
      const icon = link.locator('.slicer-icon');
      await page.mouse.move(1, 1);
      await dialog.locator('.close-picker').focus();
      const idle = await icon.evaluate(el => getComputedStyle(el).fill);
      await link.hover();
      const hover = await icon.evaluate(el => getComputedStyle(el).fill);
      expect(hover).not.toBe(idle);
      colors.add(hover);
      await page.mouse.move(1, 1);
      await page.keyboard.press('Tab');
      await link.focus();
      await expect(icon).toHaveCSS('fill', hover);
    }
    expect(colors.size).toBe(5);
  }
});

test('old medium HF two-color Orca handoff keeps parts without replacing printer presets', async ({ page }) => {
  await page.goto('/bins/storehouse.html?profile=short&width=2&depth=1&paint=rim');
  await expect(page.locator('[name=profile]')).toHaveValue('short');
  await expect(page.locator('[name=paint]')).toHaveValue('rim');
  await page.click('#slicer');
  await page.locator('.slicer-picker .prepare').click();
  const orca = page.getByRole('link', { name: 'Open in OrcaSlicer' });
  await expect(orca).toBeVisible();
  const url = new URL(await orca.getAttribute('href')).searchParams.get('file');
  const files = unzipSync(await (await page.request.get(url)).body());
  expect(files['Metadata/project_settings.config']).toBeUndefined();
  const model = strFromU8(files['3D/3dmodel.model']);
  expect(model).not.toContain('BambuStudio');
  expect(model.match(/<mesh>/g)).toHaveLength(2);
  expect(model).toContain('#FFFFFFFF');
  expect(model).toContain('#2854BFFF');
  expect(strFromU8(files['Metadata/model_settings.config'])).toContain('key="extruder" value="2"');
});
