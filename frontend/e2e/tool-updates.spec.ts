import { test, expect } from '@playwright/test';
import { open, scanInventory } from './helpers';

// The backend can only run the fake Codex CLI from e2e/serve.mjs.

test('updates an AI tool with its official command after confirmation', async ({ page, request }) => {
  await scanInventory(request);
  await open(page, '/tools?tool=codex');
  await page.getByRole('button', { name: /^Update .*Codex$/ }).click();

  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText("GinHub will run the tool's official command")).toBeVisible();
  await expect(dialog.locator('pre', { hasText: 'codex update' })).toBeVisible();
  await dialog.getByRole('button', { name: 'Update', exact: true }).click();

  await expect(dialog.getByText('Succeeded: 1 · Failed: 0 · Not run: 0')).toBeVisible({ timeout: 15_000 });
  await dialog.getByText('Command output').click();
  await expect(dialog.getByText('Codex updated (test double)')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();

  // The run is in the history, with the installed version read again.
  await open(page, '/history');
  await expect(page.locator('strong', { hasText: 'Tool update' }).first()).toBeVisible();
  await open(page, '/tools?tool=codex');
  await expect(page.locator('.facts').getByText('0.1.0')).toBeVisible();
});

test('settings explain which official commands GinHub can run', async ({ page }) => {
  await open(page, '/settings#commands');
  const panel = page.locator('#commands');
  await expect(panel.getByText('Runs on your computer')).toBeVisible();
  await expect(panel.getByText('opencode upgrade')).toBeVisible();
});
