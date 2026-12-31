import { test, expect } from '@playwright/test';
import { chooseWorkspace } from './workspaces.js';

test('the Rust editor retains the model and queues a 3D print', async ({ page }) => {
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/workspace.html');
  await page.click('#workspace');
  await page.fill('#workspace-menu input', 'scad');
  await page.keyboard.press('Enter');
  const app = page.frameLocator('iframe[title="SCAD editor"]');
  await expect(app.locator('output')).toContainText('Ready', { timeout: 25000 });
  await expect(app.locator('#queue')).toBeVisible();
  await page.click('#scad-templates button:nth-child(2)');
  await page.getByRole('button', { name: 'Spacer', exact: true }).click();
  await expect(app.locator('#file')).toContainText('Spacer.scad');
  await expect(app.locator('output')).toContainText('Ready');
  await chooseWorkspace(page, 'customizer');
  await expect(page.locator('main h1')).toHaveText('Choose a model');
  await chooseWorkspace(page, 'cad');
  await expect(app.locator('#file')).toContainText('Spacer.scad');
  await app.locator('#queue').click();
  await expect(page.locator('#wb-body')).toContainText('Spacer');
  expect(errors).toEqual([]);
});
test('the workspace picker keeps input typed as soon as it opens', async ({ page }) => {
  await page.goto('/workspace.html');
  const trigger = page.locator('#workspace');
  await expect(trigger).toBeVisible();
  // Reproduce input in the same task that opens the popover, before its queued toggle event.
  await trigger.evaluate(async (button) => {
    const menu = button.popoverTargetElement;
    const opened = new Promise(resolve => menu.addEventListener('toggle', resolve, { once: true }));
    button.click();
    const input = menu.querySelector('input');
    input.value = 'rugged lid';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await opened;
  });
  const input = page.locator('#workspace-menu input');
  await expect(input).toHaveValue('rugged lid');
  await expect(input).toBeFocused();
  await input.press('Enter');
  await expect(page).toHaveURL(/#cases$/);
});

test('the workspace picker searches models and restores the current route', async ({ page }) => {
  await page.goto('/workspace.html');
  await page.click('#workspace');
  await page.fill('#workspace-menu input', 'rugged lid');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#cases$/);
  await expect(page.locator('#workspace')).toContainText('Customizer');
  await page.click('#workspace');
  await expect(page.locator('#workspace-menu a[aria-current]')).toHaveAttribute('href', '#cases');
  await page.keyboard.press('Escape');
  await expect(page.locator('#workspace-menu')).toBeHidden();
});

test('switching to project files keeps the Rust document and both theme bridges', async ({ page }) => {
  await page.goto('/workspace.html#cad');
  const rust = page.frameLocator('iframe[src^="/cad/editor/"]');
  await expect(rust.locator('output')).toContainText('Ready', { timeout: 25000 });
  await page.click('#scad-templates button:nth-child(2)');
  await page.getByRole('button', { name: 'Mounting plate', exact: true }).click();
  await expect(rust.locator('#file')).toContainText('Mounting plate.scad');
  await rust.locator('#classic').click();
  const projects = page.frameLocator('iframe[src="/cad/?embed=site"]');
  await expect(projects.locator('.cm-content')).toBeVisible({ timeout: 20000 });
  await page.getByRole('radio', { name: 'Dark' }).click();
  await expect(projects.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.getByRole('button', { name: 'Rust editor' }).click();
  await expect(rust.locator('#file')).toContainText('Mounting plate.scad');
  await expect(rust.locator('html')).toHaveAttribute('data-theme', 'dark');
});

test('Customizer imports a local parametric model into the shared editor', async ({ page }) => {
  await page.goto('/workspace.html#customizer');
  await expect(page.locator('#model-import button')).toBeVisible();
  await page.setInputFiles('#model-import input', {
    name: 'Test case.scad',
    mimeType: 'text/plain',
    buffer: Buffer.from('width = 34; // [12:80]\ncube([width,20,8]);'),
  });
  const app = page.frameLocator('iframe[title="SCAD editor"]');
  await expect(app.locator('#file')).toHaveText('Test case.scad', { timeout: 25000 });
  await expect(app.locator('output')).toContainText('Ready · 12 triangles');
  await expect(page).toHaveURL(/#cad$/);
});
