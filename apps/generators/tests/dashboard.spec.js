import { chooseWorkspace } from './workspaces.js';
import { test, expect } from '@playwright/test';
import { readFileSync } from 'node:fs';

test('Workshop keeps the configured bin open while editing labels', async ({ page }) => {
  await page.goto('/workspace.html');
  await expect(page.locator('#landing img')).toHaveCount(3);
  await expect.poll(() => page.locator('main img').evaluateAll(images => images.every(image => image.naturalWidth > 0))).toBe(true);
  await page.locator('#landing a[href="#storehouse"]').click();
  await expect(page.locator('header button:not(#workbox,#printer-profile,#more-tools,#workspace):visible, header [target=_blank]')).toHaveCount(0);
  await expect(page.locator('header nav')).toBeInViewport();
  const storage = page.frameLocator('iframe[title="Storehouse"]');
  await expect(storage.locator('#measure')).toContainText('49.25 mm', { timeout: 20000 });
  // Hold worker startup so even a fast machine can exercise Cancel.
  let release;
  const pending = new Promise(resolve => { release = resolve; });
  await page.route('**/gridclick/worker.js', async route => {
    await pending;
    await route.continue();
  }, { times: 1 });
  await chooseWorkspace(page, 'gridclick');
  const grid = page.frameLocator('iframe[src="/gridclick/"]');
  await expect(grid.getByRole('progressbar')).toBeVisible();
  try {
    await grid.locator('#cancel').click({timeout:5000});
  } finally {
    release();
  }
  await expect(grid.getByRole('progressbar')).toBeHidden();
  await chooseWorkspace(page, 'bins');
  const bin = page.frameLocator('iframe[title="Bins"]');
  await expect(bin.locator('#status')).toContainText('Ready', { timeout: 20000 });
  await bin.locator('#width').fill('3');
  await expect(bin.locator('#status')).toContainText('Ready', { timeout: 20000 });
  await bin.locator('#planner').click();
  await expect(page.locator('iframe[title="Labels"]')).toBeVisible();
  await chooseWorkspace(page, 'bins');
  await expect(bin.locator('#width')).toHaveValue('3');
  await expect(bin.locator('#measure')).toContainText('125.');
  await page.setViewportSize({ width: 320, height: 720 });
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
  ).toBeTruthy();
  await expect(bin.locator('#stl')).toBeInViewport();
});

test('About explains local processing and temporary transfers', async ({ page }) => {
  await page.goto('/workspace.html');
  await expect(page.getByRole('heading', {name: 'What are you making?'})).toBeVisible();
  await page.getByRole('link', {name:'About'}).click();
  const about = page.frameLocator('iframe[title="About"]');
  await expect(about.getByText(/Your original creations are yours/)).toBeVisible();
  await expect(about.getByText(/Models and source files you use keep their own licenses/)).toBeVisible();
  await expect(about.locator('body')).not.toContainText('Cloudflare');
  await expect(about.getByText(/five minutes/)).toBeVisible();
  await expect(about.getByText('Credits and source')).toBeVisible();
});

test('the integrated planner and optimizer load under the dashboard', async ({ page }) => {
  await page.goto('/workspace.html#labels');
  const labels = page.frameLocator('iframe[src="/labels/"]');
  await expect(labels.getByRole('heading', { name: 'Label planner' })).toBeVisible();
  expect((await page.request.get('/api/labels')).status()).toBe(404);
  await chooseWorkspace(page, 'kerfpath');
  await expect(page.frameLocator('iframe[src="/cut-optimizer/"]').locator('#project-picker')).toBeVisible();
});

test('system theme and saved changes follow every open tool', async ({page}) => {
  await page.emulateMedia({colorScheme:'dark'})
  await page.goto('/workspace.html')
  const theme = page.getByRole('radiogroup',{name:'Color theme'})
  const mode = name => theme.getByRole('radio',{name})
  await expect(mode('System')).toBeChecked()
  await expect(page.locator('html')).toHaveAttribute('data-theme','dark')
  await page.emulateMedia({colorScheme:'light'})
  await expect(page.locator('html')).toHaveAttribute('data-theme','light')
  for (const tool of ['bins','storehouse','labels','gridclick','kerfpath','about']) {
    await chooseWorkspace(page,tool)
    await expect(page.frameLocator('iframe:not([inert])').locator('html')).toHaveAttribute('data-theme','light')
  }
  await mode('Dark').click()
  for(const frame of page.frames())
    await expect(frame.locator('html')).toHaveAttribute('data-theme','dark')
  await page.reload()
  await expect(mode('Dark')).toBeChecked()
  const about = page.frameLocator('iframe[title="About"]')
  await expect(about.locator('section').first()).toHaveCSS('background-color','rgb(37, 43, 47)')
  await mode('Dark').press('ArrowLeft')
  await expect(mode('System')).toBeChecked()
  await expect(about.locator('section').first()).toHaveCSS('background-color','rgb(255, 255, 255)')
  await expect(page.locator('html')).toHaveAttribute('data-theme','light')
})

test('theme slider supports dragging and fits small screens',async({page})=>{
  await page.goto('/workspace.html#about')
  const group = page.getByRole('radiogroup',{name:'Color theme'})
  const light = group.getByRole('radio',{name:'Light'})
  const dark = group.getByRole('radio',{name:'Dark'})
  await light.click()
  await expect(light).toBeChecked()
  await light.dragTo(dark)
  await expect(dark).toBeChecked()
  await expect(page.locator('html')).toHaveAttribute('data-theme','dark')
  const github = page.locator('.repositories summary')
  await github.click()
  await expect(page.locator('.repositories a[href*="/sponsors/"]')).toHaveText('Sponsor')
  await expect(page.locator('.repositories a').evaluateAll(links=>links.map(link=>link.href))).resolves.toEqual([
    'https://github.com/MakerWorkbox/makerworkbox.com','https://github.com/MakerWorkbox/makerworkbox-scad','https://github.com/sponsors/EEParker'
  ])
  await page.keyboard.press('Escape')
  await expect(github).toBeFocused()
  // Leave room for a wide printer size and wider system fonts.
  await page.locator('#printer-profile span').evaluate(el=>el.textContent='1000.5 × 1000.5 mm')
  await page.addStyleTag({content:'header a,header button{letter-spacing:1px!important}'})
  for(const width of [320,360,375,464,500,521,851,941,1101,1181,1241,1341,1440,1451,1600,1651,1750,1850,1920,2048]){
    await page.setViewportSize({width,height:740})
    if(width<=850) {
      await expect(group).toBeHidden()
      await page.locator('#more-tools').click()
    }
    await expect(group).toBeInViewport({ratio:1})
    if(width<=850) await page.keyboard.press('Escape')
    expect(await page.evaluate(()=>{
      const box=s=>document.querySelector(s).getBoundingClientRect()
      return document.documentElement.scrollWidth<=innerWidth &&
        box(innerWidth>850?'#workspace':'.brand').right<=box('.info').left &&
        box('.info').width>=38 && box('.info').right<=box('.repositories').left &&
        box('.repositories').right<=box('#printer-profile').left &&
        box('#printer-profile').right<=box('#workbox').left &&
        box('#workbox').right<=(innerWidth<=850?innerWidth:box('.appearance').left)
    }),String(width)).toBe(true)
  }
})

test('compact navigation works without the Popover API', async ({page}) => {
  await page.addInitScript(() => {
    delete HTMLElement.prototype.hidePopover;
    delete HTMLElement.prototype.showPopover;
  });
  await page.setViewportSize({width:390,height:844});
  await page.goto('/workspace.html');
  const more = page.locator('#more-tools');
  const menu = page.locator('#tool-overflow');
  await more.press('Enter');
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(more).toBeFocused();
  await more.click();
  await menu.locator('[href="#labels"]').click();
  await expect(menu).toBeHidden();
  await expect(page).toHaveURL(/#labels$/);
});

test('compact navigation keeps every tool and theme accessible across rotations', async ({page}) => {
  await page.setViewportSize({width:390,height:844})
  await page.goto('/workspace.html')
  const more = page.getByRole('button',{name:'More tools and theme'})
  const menu = page.locator('#tool-overflow')
  await expect(page.locator('.rail > a:visible')).toHaveCount(4)
  await more.press('Enter')
  await expect(menu.locator('a:visible')).toHaveCount(5)
  await menu.getByRole('radio',{name:'Dark'}).click()
  await expect(page.locator('html')).toHaveAttribute('data-theme','dark')
  await menu.getByRole('link',{name:'Cut optimizer'}).click()
  await expect(menu).toBeHidden()
  await expect(page.locator('header [aria-current=page]')).toHaveAttribute('href','#kerfpath')
  await page.setViewportSize({width:1280,height:800})
  await expect(page.locator('#workspace')).toContainText('Cut optimizer')
  await expect(page.getByRole('radio',{name:'Dark'})).toBeChecked()
})

test('case source links are separate from tool navigation', async ({ page }) => {
  for (const [tool, repo] of [['cases', 'smkent/monoscad'], ['enclosures', 'hominoids/SBC_Case_Builder']]) {
    await page.goto('/workspace.html#customizer');
    const card = page.locator('.case-card').filter({ has: page.locator(`a[href="#${tool}"]`) });
    const source = card.getByRole('link', { name: 'github.com/' + repo });
    await expect(source).toHaveAttribute('href', 'https://github.com/' + repo);
    await expect(source).toHaveAttribute('target', '_blank');
    await card.locator('h2').click();
    const frame = page.frameLocator(`iframe[src^="/bins/${tool}/"]`);
    await expect(frame.locator('.model-source a')).toHaveAttribute('href', 'https://github.com/' + repo);
  }
});

test('home opens the SCAD editor, storage tools and Cutlist without replacing the customizer', async ({page}, info) => {
  await page.goto('/workspace.html');
  const landing = page.locator('#landing');
  const models = page.locator('#model-library');
  const open = landing.getByRole('link', {name: 'Open in browser'});
  await expect(landing.getByRole('heading').first()).toHaveText('SCAD editor');
  await expect(open).toHaveAttribute('href', '#cad');
  await expect(landing.locator('.desktop')).toHaveAttribute('href', /^https:\/\/github\.com\/MakerWorkbox\/makerworkbox-scad\/releases/);
  await expect(landing.locator('.cutlist a')).toHaveAttribute('href','#kerfpath');
  await expect(landing.locator('[href="#cases"],[href="#enclosures"]')).toHaveCount(0);
  await expect(models).toBeHidden();
  await expect.poll(() => landing.locator('img').evaluateAll(imgs => imgs.every(i => i.naturalWidth > 0))).toBe(true);
  for (const width of [1440, 820, 375, 320]) {
    await page.setViewportSize({ width, height: 812 });
    await page.emulateMedia({ colorScheme: width === 375 ? 'dark' : 'light' });
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    await expect(open).toBeInViewport();
    if (width === 1440 || width === 375) await page.screenshot({ path: info.outputPath('home-' + width + '.png'),fullPage:true });
  }
  await landing.getByRole('link',{name:'All models'}).click();
  await expect(models).toBeVisible();
  await expect(landing).toBeHidden();
  expect(await models.locator('a[href^="#"]').evaluateAll(links => links.map(link=>link.hash).sort())).toEqual(
    ['#bins','#cad','#cases','#enclosures','#gridclick','#storehouse']);
  await page.goBack();
  await expect(landing).toBeVisible();
  await expect(models).toBeHidden();
  await landing.getByRole('link',{name:/Plan a drawer/}).click();
  await expect(page.locator('#wb-board')).toBeVisible();
  await expect(page.locator('header a[href="#planner"]')).toHaveAttribute('aria-current', 'page');
});

test('organizer shortcut selects HF, keeps an existing revision and respects a canceled switch', async ({page}) => {
  await page.goto('/workspace.html');
  const hf = page.locator('#landing [data-system="hf"]');
  await hf.click();
  await expect(page.locator('#system')).toHaveValue('high');
  await page.selectOption('#system', 'short');
  await page.click('#add');
  await page.goto('/workspace.html#home');
  await hf.click();
  await expect(page.locator('#system')).toHaveValue('short');
  await page.goto('/workspace.html#home');
  page.once('dialog', dialog => dialog.dismiss());
  await page.locator('#landing [data-system="gf"]').click();
  await expect(page.locator('#system')).toHaveValue('short');
  await expect(page.locator('#wb-note')).toContainText('still open');
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem('makerworkbox.layout.v1')).bins)).toHaveLength(1);
  await page.goto('/workspace.html#home');
  page.once('dialog', dialog => dialog.accept());
  await page.locator('#landing [data-system="gf"]').click();
  await expect(page.locator('#system')).toHaveValue('gf');
});

test('a planner shortcut can be opened directly and reload keeps the selected profile', async ({page}) => {
  await page.goto('/workspace.html#planner-hf');
  await expect(page.locator('#system')).toHaveValue('high');
  await expect(page).toHaveURL(/#planner$/);
  await page.selectOption('#system','tall');
  await page.reload();
  await expect(page.locator('#system')).toHaveValue('tall');
});

test('a full browser store never replaces in-memory bins or their undo history', async ({page}) => {
  await page.goto('/workspace.html#planner');
  await page.click('#add');
  await page.evaluate(() => {
    const write = Storage.prototype.setItem;
    Storage.prototype.setItem = function (key, value) {
      if (key === 'makerworkbox.layout.v1') throw new DOMException('Full', 'QuotaExceededError');
      return write.call(this, key, value);
    };
  });
  await page.click('#add');
  await expect(page.locator('.tile')).toHaveCount(2);
  await page.goto('/workspace.html#home');
  await page.locator('#landing [data-system="gf"]').click();
  await expect(page.locator('#system')).toHaveValue('gf');
  await expect(page.locator('.tile')).toHaveCount(2);
  await page.click('#plan-undo');
  await expect(page.locator('.tile')).toHaveCount(1);
  await page.click('#plan-redo');
  await expect(page.locator('.tile')).toHaveCount(2);
  await page.goto('/workspace.html#home');
  await page.locator('main [data-panel="projects"]').click();
  const download = page.waitForEvent('download');
  await page.click('#backup');
  const backup = JSON.parse(readFileSync(await (await download).path()));
  expect(JSON.parse(backup.data['makerworkbox.layout.v1']).bins).toHaveLength(2);
});

test('an older homepage tab preserves another tab’s saved case interior', async ({page,context}) => {
  await page.goto('/workspace.html');
  await expect(page.locator('#workbox')).toBeEnabled();
  const other = await context.newPage();
  await other.goto('/workspace.html');
  const interior = {profile:'gf', width:126, depth:126, height:4, bins:[], interior:true};
  await other.evaluate(p=>localStorage.setItem('makerworkbox.layout.v1', JSON.stringify(p)),interior);
  await page.locator('#landing [data-system="hf"]').click();
  await expect(page.locator('#system')).toBeVisible();
  expect(await other.evaluate(()=> JSON.parse(localStorage.getItem('makerworkbox.layout.v1')))).toEqual(interior);
  await expect(page.locator('#wb-note')).toContainText('case interior');
});

test('the organizer shortcut leaves an existing case interior intact', async ({page}) => {
  await page.goto('/workspace.html');
  const interior = {profile: 'gf', width: 126, depth: 126, height: 4, bins: [], interior: true};
  await page.evaluate(p => localStorage.setItem('makerworkbox.layout.v1', JSON.stringify(p)), interior);
  await page.reload();
  await page.locator('#landing [data-system="hf"]').click();
  await expect(page.locator('#system')).toHaveValue('gf');
  await expect(page.locator('#wb-note')).toContainText('case interior');
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem('makerworkbox.layout.v1')))).toEqual(interior);
});

test('planner fills the workspace and shares the toolbar printer', async ({page},info)=>{
  await page.goto('/workspace.html#planner')
  await page.locator('#printer-profile').click()
  const dialog=page.getByRole('dialog',{name:'Printer',exact:true})
  await dialog.getByLabel('Start from').selectOption({label:'Bambu Lab X1C · 256 × 256 mm'})
  await dialog.getByLabel('Name').fill('Shop')
  await page.keyboard.press('Enter')
  await expect(page.locator('#printer-profile')).toHaveAttribute('title',/Shop.*256 × 256/)
  for(const width of [1440,375]){
    await page.setViewportSize({width,height:850})
    await page.emulateMedia({colorScheme:width===375?'dark':'light'})
    await expect(page.locator('#wb-board')).toBeVisible()
    await page.screenshot({path:info.outputPath('layout-'+width+'.png')})
    expect(await page.locator('#wb').evaluate(w=>w.clientWidth===innerWidth && w.scrollWidth<=innerWidth)).toBeTruthy()
  }
})
