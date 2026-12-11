// Takes the README screenshots from a real GinHub server running against a
// throw-away sample home folder. Only system-wide version sources outside the
// home folder (such as Antigravity's product.json on Linux) come from this machine.
//
//   npm run build && node scripts/screenshots.mjs
//
// Needs the backend binary (cargo build) and Playwright's Chromium. The
// background worker runs, so tool update checks query the public npm registry.
import { spawn, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from '@playwright/test';

const here = path.dirname(fileURLToPath(import.meta.url));
const out = path.resolve(here, '../../docs/screenshots');
const port = process.env.PORT ?? '48585';
const base = `http://127.0.0.1:${port}`;
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ginhub-shots-'));
const home = path.join(root, 'home');
const projects = path.join(root, 'projects');

const write = (file, text) => {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
};
const skill = (dir, name, description, body = 'Instructions for the agent.') =>
  write(path.join(dir, 'SKILL.md'), `---\nname: ${name}\ndescription: ${description}\n---\n\n# ${name}\n\n${body}\n`);
const git = (cwd, ...args) =>
  execFileSync(
    'git',
    [
      '-c',
      'user.name=Sample',
      '-c',
      'user.email=sample@example.invalid',
      '-c',
      'commit.gpgsign=false',
      '-c',
      'tag.gpgsign=false',
      ...args,
    ],
    { cwd },
  );

// Sample home folder with the four tools.
skill(
  path.join(home, '.claude/skills/commit-messages'),
  'commit-messages',
  'Writes Conventional Commit messages from the staged diff.',
);
skill(
  path.join(home, '.claude/skills/sql-review'),
  'sql-review',
  'Reviews SQL migrations for locking and data-loss risks.',
);
skill(
  path.join(home, '.agents/skills/test-writer'),
  'test-writer',
  'Writes focused unit tests for the code you point at.',
);
skill(
  path.join(home, '.agents/skills/commit-messages'),
  'commit-messages',
  'Writes Conventional Commit messages from the staged diff.',
);
skill(
  path.join(home, '.config/opencode/skills/release-notes'),
  'release-notes',
  'Drafts release notes from merged pull requests.',
);
skill(
  path.join(home, '.gemini/config/skills/ui-audit'),
  'ui-audit',
  'Audits a page for contrast, focus order and touch targets.',
);
write(path.join(home, '.config/opencode/plugins/notify.ts'), 'export const Notify = async () => ({})\n');
write(path.join(home, '.claude/settings.json'), '{}\n');
fs.mkdirSync(path.join(home, '.codex'), { recursive: true });
const app = path.join(projects, 'storefront');
fs.mkdirSync(path.join(app, '.git'), { recursive: true });
skill(
  path.join(app, '.claude/skills/sql-review'),
  'sql-review',
  'Reviews SQL migrations for locking and data-loss risks.',
  'Project copy.',
);

// A sample source repository, installed through the API and then updated upstream.
const repo = path.join(root, 'sources/api-docs');
skill(repo, 'api-docs', 'Keeps OpenAPI descriptions in sync with the handlers.', 'Version 1.');
write(
  path.join(repo, 'README.md'),
  '# api-docs\n\nA skill that keeps OpenAPI descriptions in sync with your handlers.\n\n## Usage\n\nAsk the agent to "sync the API docs".\n',
);
git(repo, 'init', '-q', '-b', 'main');
git(repo, 'add', '.');
git(repo, 'commit', '-qm', 'v1');
git(repo, 'tag', 'v1.0.0');

const bin = process.env.GINHUB_BIN ?? path.resolve(here, '../../backend/target/debug/ginhub');
const server = spawn(bin, [], {
  stdio: ['ignore', 'ignore', 'inherit'],
  env: {
    ...process.env,
    GINHUB_BIND: `127.0.0.1:${port}`,
    GINHUB_DATA_DIR: path.join(root, 'data'),
    GINHUB_STATIC_DIR: path.resolve(here, '../dist'),
    GINHUB_HOST_HOME: home,
    GINHUB_HOST_COMMANDS: 'off',
    GINHUB_PROJECT_ROOTS: projects,
    GINHUB_ALLOW_LOCAL_SOURCES: '1',
    GINHUB_WATCH: '0',
    GINHUB_LOG: 'warn',
  },
});
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const api = async (method, p, body) => {
  const r = await fetch(base + '/api' + p, {
    method,
    headers: { 'Content-Type': 'application/json', 'X-GinHub-Request': '1' },
    body: body ? JSON.stringify(body) : undefined,
  });
  if (!r.ok) throw new Error(`${method} ${p}: ${r.status} ${await r.text()}`);
  return r.json();
};
const waitBatch = async (id) => {
  for (let i = 0; i < 200; i++) {
    if ((await api('GET', `/batches/${id}`)).done) return;
    await sleep(100);
  }
};

try {
  for (let i = 0; i < 100; i++) {
    try {
      await api('GET', '/health');
      break;
    } catch {
      await sleep(100);
    }
  }
  await api('POST', '/projects', { path: app, name: 'storefront' });
  const analysis = await api('POST', '/install/analyze', { url: `file://${repo}` });
  const pkg = analysis.packages[0];
  const plan = await api('POST', '/install/plan', {
    analysis_id: analysis.analysis_id,
    selections: ['claude_code', 'codex'].map((tool) => ({
      package_id: pkg.id,
      tool,
      scope: 'global',
      project_id: null,
    })),
  });
  await waitBatch((await api('POST', '/install/execute', { plan_id: plan.plan_id, confirm: true })).batch_id);

  skill(
    repo,
    'api-docs',
    'Keeps OpenAPI descriptions in sync with the handlers.',
    'Version 2: also checks response examples.',
  );
  git(repo, 'commit', '-qam', 'Check response examples');
  await api('POST', '/updates/check', {});
  for (let i = 0; i < 100; i++) {
    if ((await api('GET', '/updates?update=available')).total > 0) break;
    await sleep(200);
  }
  await sleep(1500);

  fs.mkdirSync(out, { recursive: true });
  // Full Chromium: the headless shell reports notification permission as denied.
  const browser = await chromium.launch({ channel: 'chromium' });
  const shots = [
    ['dashboard-light', '/', { width: 1440, height: 900 }, 'light', 'en-US'],
    ['dashboard-dark', '/', { width: 1440, height: 900 }, 'dark', 'en-US'],
    ['inventory', '/inventory', { width: 1440, height: 900 }, 'light', 'en-US'],
    ['compatibility', '/inventory?view=matrix', { width: 1440, height: 900 }, 'dark', 'en-US'],
    ['updates', '/updates', { width: 1440, height: 900 }, 'light', 'pt-BR'],
    ['notifications', '/notifications', { width: 1440, height: 900 }, 'dark', 'pt-BR'],
    ['mobile', '/', { width: 390, height: 844 }, 'light', 'pt-BR'],
  ];
  for (const [name, url, viewport, theme, lang] of shots) {
    const ctx = await browser.newContext({ viewport, deviceScaleFactor: 2, reducedMotion: 'reduce' });
    await ctx.addInitScript(
      ([t, l]) => {
        localStorage.setItem('ginhub.theme', t);
        localStorage.setItem('ginhub.lang', l);
      },
      [theme, lang],
    );
    const page = await ctx.newPage();
    await page.goto(base + url);
    await page.waitForLoadState('networkidle');
    await sleep(800);
    await page.screenshot({ path: path.join(out, `${name}.png`) });
    await ctx.close();
  }
  const ctx = await browser.newContext({
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 2,
    reducedMotion: 'reduce',
  });
  await ctx.addInitScript(() => localStorage.setItem('ginhub.lang', 'en-US'));
  const page = await ctx.newPage();
  const list = await api('GET', '/integrations?q=api-docs');
  await page.goto(`${base}/integrations/${list.items[0].id}?tab=compatibility`);
  await page.waitForLoadState('networkidle');
  await sleep(800);
  await page.screenshot({ path: path.join(out, 'integration.png') });
  await browser.close();
  console.log(`screenshots written to ${out}`);
} finally {
  server.kill('SIGTERM');
  await sleep(300);
  fs.rmSync(root, { recursive: true, force: true });
}
