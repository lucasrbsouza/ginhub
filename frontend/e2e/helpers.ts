import { expect, type Page, type APIRequestContext } from '@playwright/test';

const H = { 'X-GinHub-Request': '1', 'Content-Type': 'application/json' };

/** Runs an inventory scan and waits until the fixture skills are listed. */
export async function scanInventory(request: APIRequestContext) {
  await request.post('/api/inventory/scan', { headers: H, data: {} });
  await expect
    .poll(async () => (await (await request.get('/api/inventory/summary')).json()).integrations ?? 0, {
      timeout: 15_000,
    })
    .toBeGreaterThan(0);
}

export async function registerDemoProject(request: APIRequestContext) {
  const list = await (await request.get('/api/projects')).json();
  if (list.items.length) return;
  const suggestions = await (await request.get('/api/projects/suggestions')).json();
  const demo = suggestions.items.find((s: { name: string }) => s.name === 'demo-app');
  await request.post('/api/projects', { headers: H, data: { path: demo.path, name: 'demo-app' } });
}

/** Starts the app in a known language and theme. */
export async function open(
  page: Page,
  url: string,
  opts: { lang?: 'pt-BR' | 'en-US'; theme?: 'light' | 'dark' | 'system' } = {},
) {
  await page.addInitScript(
    ([lang, theme]) => {
      if (!sessionStorage.getItem('e2e-init')) {
        localStorage.setItem('ginhub.lang', lang);
        localStorage.setItem('ginhub.theme', theme);
        sessionStorage.setItem('e2e-init', '1');
      }
    },
    [opts.lang ?? 'en-US', opts.theme ?? 'light'],
  );
  await page.goto(url);
  await expect(page.locator('main')).toBeVisible();
}

/** No element makes the page wider than the viewport. */
export async function expectNoHorizontalScroll(page: Page) {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(1);
}
