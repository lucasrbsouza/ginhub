import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';
import { open, scanInventory } from './helpers';

test.beforeAll(async ({ request }) => {
  await scanInventory(request);
});

const routes = [
  '/',
  '/inventory',
  '/inventory?view=matrix',
  '/install',
  '/updates',
  '/notifications',
  '/tools',
  '/projects',
  '/history',
  '/settings',
];

for (const theme of ['light', 'dark'] as const) {
  for (const route of routes) {
    test(`no WCAG A/AA violations on ${route} (${theme})`, async ({ page }) => {
      await open(page, route, { theme });
      await page.waitForLoadState('networkidle');
      const results = await new AxeBuilder({ page })
        .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
        .analyze();
      const summary = results.violations.map(
        (v) =>
          `${v.id}: ${v.nodes
            .map((n) => n.target.join(' '))
            .slice(0, 3)
            .join(' | ')}`,
      );
      expect(summary).toEqual([]);
    });
  }
}

test('the skip link is the first stop and moves focus to the content', async ({ page }) => {
  await open(page, '/inventory');
  await page.keyboard.press('Tab');
  const skip = page.getByRole('link', { name: 'Skip to content' });
  await expect(skip).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#main$/);
});

test('menus open and close with the keyboard', async ({ page }) => {
  await open(page, '/');
  const themeButton = page.getByRole('button', { name: 'Theme' });
  await themeButton.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menu')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(themeButton).toBeFocused();
});
