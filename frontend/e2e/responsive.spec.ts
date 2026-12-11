import { expect, test } from '@playwright/test';
import { expectNoHorizontalScroll, open, registerDemoProject, scanInventory } from './helpers';

test.beforeAll(async ({ request }) => {
  await registerDemoProject(request);
  await scanInventory(request);
});

const routes = [
  '/',
  '/inventory',
  '/inventory?view=installations',
  '/install',
  '/updates',
  '/notifications',
  '/tools',
  '/projects',
  '/history',
  '/settings',
];

test.describe('layout fits the screen', () => {
  for (const route of routes) {
    test(`no horizontal scrolling on ${route}`, async ({ page }) => {
      await open(page, route);
      await page.waitForLoadState('networkidle');
      await expectNoHorizontalScroll(page);
    });
  }
});

test('navigation adapts to the screen size', async ({ page, isMobile }) => {
  await open(page, '/');
  const nav = page.getByRole('navigation', { name: 'Main navigation' });
  if (isMobile) {
    await expect(nav).toBeHidden();
    await page.getByRole('button', { name: 'Open menu' }).click();
    await expect(nav).toBeVisible();
    await nav.getByRole('link', { name: 'Projects' }).click();
    await expect(page).toHaveURL(/\/projects$/);
    await expect(nav).toBeHidden();
  } else {
    await expect(nav).toBeVisible();
    await page.getByRole('button', { name: 'Collapse menu' }).click();
    await expect(page.locator('html')).toHaveAttribute('data-sidebar', 'collapsed');
    await page.getByRole('button', { name: 'Expand menu' }).click();
  }
});

test('tables become lists on small screens', async ({ page, isMobile }) => {
  test.skip(!isMobile, 'mobile only');
  await open(page, '/inventory?view=installations');
  const cell = page.locator('tbody td').first();
  await expect(cell).toBeVisible();
  // Rows are stacked as blocks; column headers stay available to screen readers only.
  expect(await cell.evaluate((e) => getComputedStyle(e).display)).toBe('block');
  const head = await page.locator('thead').first().boundingBox();
  expect(head!.height).toBeLessThanOrEqual(1);
});

for (const size of [
  { width: 768, height: 1024, name: 'tablet' },
  { width: 2560, height: 1080, name: 'ultrawide' },
]) {
  test(`dashboard fits a ${size.name} screen`, async ({ page }) => {
    await page.setViewportSize(size);
    await open(page, '/');
    await expectNoHorizontalScroll(page);
    const main = await page.locator('main').boundingBox();
    expect(main!.width).toBeLessThanOrEqual(size.width);
  });
}
