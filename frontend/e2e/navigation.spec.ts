import { expect, test } from '@playwright/test';
import { open, scanInventory } from './helpers';

test.beforeAll(async ({ request }) => {
  await scanInventory(request);
});

const pages = [
  ['Inventory', '/inventory', 'Inventory'],
  ['Install', '/install', 'Install integration'],
  ['Updates', '/updates', 'Updates'],
  ['Notifications', '/notifications', 'Notifications'],
  ['Tools', '/tools', 'Tools'],
  ['Projects', '/projects', 'Projects'],
  ['History', '/history', 'History'],
  ['Settings', '/settings', 'Settings'],
] as const;

test('every section is reachable from the sidebar', async ({ page }) => {
  await open(page, '/');
  const nav = page.getByRole('navigation', { name: 'Main navigation' });
  for (const [label, path, heading] of pages) {
    await nav.getByRole('link', { name: label, exact: false }).first().click();
    await expect(page).toHaveURL(new RegExp(`${path}$`));
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
    await expect(nav.getByRole('link', { name: label, exact: false }).first()).toHaveAttribute('aria-current', 'page');
  }
});

test('the inventory lists the skills found on disk', async ({ page }) => {
  await open(page, '/inventory');
  await expect(page.getByRole('link', { name: 'hello-skill' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'shared-skill' })).toBeVisible();
});

test('a skill shared by two tools shows one installation per tool', async ({ page }) => {
  await open(page, '/inventory?view=installations&q=shared-skill');
  const rows = page.locator('tbody tr');
  await expect(rows).toHaveCount(2);
});

test('the integration page has overview, compatibility and per-tool docs', async ({ page }) => {
  await open(page, '/inventory');
  await page.getByRole('link', { name: 'hello-skill' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'hello-skill' })).toBeVisible();
  await page.getByRole('tab', { name: 'Compatibility' }).click();
  await expect(page.getByText('How this integration works in each tool')).toBeVisible();
  await page.getByRole('tab', { name: 'Documentation' }).click();
  await expect(page.getByRole('tab', { name: 'Claude Code' })).toBeVisible();
});

test('filters are kept in the address and restored', async ({ page }) => {
  await open(page, '/inventory?tool=codex');
  await expect(page.getByRole('link', { name: 'shared-skill' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'hello-skill' })).toHaveCount(0);
  await page.getByRole('navigation', { name: 'Main navigation' }).getByRole('link', { name: 'Tools' }).click();
  await page.getByRole('navigation', { name: 'Main navigation' }).getByRole('link', { name: 'Inventory' }).click();
  await expect(page).toHaveURL(/tool=codex/);
});

test('unknown addresses show a not-found page', async ({ page }) => {
  await open(page, '/does-not-exist');
  await expect(page.getByText('Page not found')).toBeVisible();
});

test('the installer refuses an invalid address before contacting anything', async ({ page }) => {
  await open(page, '/install');
  await page.getByLabel('Repository URL').fill('not a url');
  await page.getByRole('button', { name: 'Analyze repository' }).click();
  await expect(page.getByText(/Git repository URL|Enter the repository URL/)).toBeVisible();
});
