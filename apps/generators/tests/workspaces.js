export async function chooseWorkspace(page, id) {
  if (id === 'about') return page.click('header .info');
  if (page.viewportSize().width > 850) {
    await page.click('#workspace');
    return page.click('#workspace-menu a[href="#' + id + '"]');
  }
  const link = page.locator('.rail a[href="#' + id + '"]');
  if (!(await link.isVisible())) await page.click('#more-tools');
  await link.click();
}
