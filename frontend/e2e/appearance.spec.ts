import { expect, test } from '@playwright/test';
import { open } from './helpers';

test('light, dark and system themes apply and persist', async ({ page }) => {
  await open(page, '/settings', { theme: 'light' });
  const root = page.locator('html');
  await expect(root).toHaveAttribute('data-theme', 'light');

  await page.getByRole('radio', { name: 'Dark' }).check();
  await expect(root).toHaveAttribute('data-theme', 'dark');
  await page.reload();
  await expect(root).toHaveAttribute('data-theme', 'dark');

  await page.getByRole('radio', { name: 'System' }).check();
  await page.emulateMedia({ colorScheme: 'dark' });
  await expect(root).toHaveAttribute('data-theme', 'dark');
  await page.emulateMedia({ colorScheme: 'light' });
  await expect(root).toHaveAttribute('data-theme', 'light');
});

test('the saved theme is applied before the first paint', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('ginhub.theme', 'dark'));
  // Capture the theme attribute before any module script runs.
  await page.addInitScript(() => {
    document.addEventListener('readystatechange', () => {
      if (document.readyState === 'interactive')
        (window as unknown as { __first: string | null }).__first = document.documentElement.getAttribute('data-theme');
    });
  });
  await page.goto('/');
  const first = await page.evaluate(() => (window as unknown as { __first: string | null }).__first);
  expect(first).toBe('dark');
});

test('the interface switches between Portuguese and English', async ({ page }) => {
  await open(page, '/settings', { lang: 'pt-BR' });
  await expect(page.getByRole('heading', { level: 1, name: 'Configurações' })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', 'pt-BR');
  await page.getByRole('radio', { name: 'English (US)' }).check();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await page.reload();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
});

test('reduced motion turns animations off', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await open(page, '/');
  const dur = await page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue('--dur-med').trim(),
  );
  expect(parseFloat(dur)).toBe(0);
});
