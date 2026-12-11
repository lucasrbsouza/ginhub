import { expect, test } from '@playwright/test';
import { open } from './helpers';

test('settings offer to turn on system notifications when the browser can ask', async ({ page, context }) => {
  await context.grantPermissions(['notifications']);
  await open(page, '/settings#push');
  const push = page.getByRole('region', { name: 'System notifications' });
  await expect(push.getByRole('button', { name: 'Turn on notifications' })).toBeVisible();
  await push.getByText('Web Push limitations').click();
  await expect(push.getByText(/Requires HTTPS or localhost/)).toBeVisible();
});

test('settings explain what to do when notifications are blocked', async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(Notification, 'permission', { get: () => 'denied' }));
  await open(page, '/settings#push');
  const push = page.getByRole('region', { name: 'System notifications' });
  await expect(push.getByText('Permission denied')).toBeVisible();
  await expect(push.getByRole('button', { name: 'Turn on notifications' })).toHaveCount(0);
});

test('the notification center has an empty state and filters', async ({ page }) => {
  await open(page, '/notifications');
  await expect(page.getByRole('tab', { name: 'Unread' })).toBeVisible();
  await expect(page.getByRole('combobox', { name: 'Category' }).or(page.getByLabel('Category'))).toBeVisible();
});

test('notification preferences are saved', async ({ page }) => {
  await open(page, '/settings#notifications');
  const toggle = () => page.getByRole('switch', { name: /Security in the center/ });
  const before = await toggle().isChecked();
  const saved = page.waitForResponse(
    (r) => r.url().endsWith('/api/settings/notifications') && r.request().method() === 'PUT' && r.ok(),
  );
  await toggle().click();
  await saved;
  await expect(page.getByText('Saved', { exact: true })).toBeVisible();
  await page.reload();
  await expect(toggle()).toBeChecked({ checked: !before });
  const restored = page.waitForResponse(
    (r) => r.url().endsWith('/api/settings/notifications') && r.request().method() === 'PUT',
  );
  await toggle().click();
  await restored;
});
