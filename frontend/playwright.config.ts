import { defineConfig, devices } from '@playwright/test';

/** End-to-end tests run the real backend (debug build by default) against a
 * temporary fixture home with a few skills; see e2e/serve.mjs. */
const port = Number(process.env.GINHUB_E2E_PORT ?? 48484);

export default defineConfig({
  testDir: './e2e',
  timeout: 30_000,
  fullyParallel: false,
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['github'], ['list']] : 'list',
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    trace: 'retain-on-failure',
  },
  projects: [
    // The full Chromium build (not the headless shell) honors notification permissions.
    {
      name: 'desktop',
      use: { ...devices['Desktop Chrome'], channel: 'chromium', viewport: { width: 1440, height: 900 } },
    },
    { name: 'mobile', use: { ...devices['Pixel 7'], channel: 'chromium' }, testMatch: /responsive\.spec\.ts/ },
  ],
  webServer: {
    command: `node e2e/serve.mjs ${port}`,
    url: `http://127.0.0.1:${port}/api/health`,
    reuseExistingServer: false,
    timeout: 60_000,
    stdout: 'pipe',
  },
});
