// Validates background notifications end to end (README, "Background monitoring"):
//
//  1. starts a real GinHub server on a throw-away home folder, with a skill
//     installed from a local Git repository;
//  2. opens the Hub in Firefox, turns on system notifications (real Web Push
//     through Mozilla's push service), then closes every GinHub tab;
//  3. pushes a new commit upstream and lets the background worker detect it
//     with no page open;
//  4. checks that the notification was stored and delivered, that the service
//     worker displayed it, and that the center shows it after reopening.
//
//   cargo build (in backend) && npm run build && npx playwright install firefox
//   node scripts/validate-background-push.mjs
//
// Needs internet access to push.services.mozilla.com. Playwright's Chromium
// cannot be used: builds without Google API keys get push subscriptions that
// the push service rejects.
import { spawn, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { firefox } from '@playwright/test';

const here = path.dirname(fileURLToPath(import.meta.url));
const port = process.env.PORT ?? '48686';
const base = `http://127.0.0.1:${port}`;
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ginhub-push-'));
const home = path.join(root, 'home');
const project = path.join(root, 'projects/demo-app');
const repo = path.join(root, 'sources/push-demo');
const log = (...a) => console.log(new Date().toISOString().slice(11, 19), ...a);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const write = (file, text) => {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
};
const git = (...args) =>
  execFileSync(
    'git',
    ['-c', 'user.name=Sample', '-c', 'user.email=sample@example.invalid', '-c', 'commit.gpgsign=false', ...args],
    {
      cwd: repo,
    },
  );
const skill = (version) =>
  `---\nname: push-demo\ndescription: Skill used to validate background notifications.\n---\n\nVersion ${version}.\n`;

fs.mkdirSync(path.join(home, '.claude'), { recursive: true });
fs.mkdirSync(path.join(project, '.git'), { recursive: true });
write(path.join(repo, 'SKILL.md'), skill(1));
git('init', '-q', '-b', 'main');
git('add', '.');
git('commit', '-qm', 'v1');

const server = spawn(process.env.GINHUB_BIN ?? path.resolve(here, '../../backend/target/debug/ginhub'), [], {
  stdio: ['ignore', 'ignore', 'inherit'],
  env: {
    ...process.env,
    GINHUB_BIND: `127.0.0.1:${port}`,
    GINHUB_DATA_DIR: path.join(root, 'data'),
    GINHUB_STATIC_DIR: path.resolve(here, '../dist'),
    GINHUB_HOST_HOME: home,
    GINHUB_HOST_COMMANDS: 'off',
    GINHUB_PROJECT_ROOTS: path.dirname(project),
    GINHUB_ALLOW_LOCAL_SOURCES: '1',
    GINHUB_VAPID_SUBJECT: 'mailto:validation@example.invalid',
    GINHUB_WATCH: '0',
    GINHUB_LOG: 'warn',
  },
});
const api = async (method, p, body) => {
  const r = await fetch(base + '/api' + p, {
    method,
    headers: { 'Content-Type': 'application/json', 'X-GinHub-Request': '1' },
    body: body ? JSON.stringify(body) : undefined,
  });
  if (!r.ok) throw new Error(`${method} ${p}: ${r.status} ${await r.text()}`);
  return r.json();
};

let ctx;
let ok = false;
try {
  for (let i = 0; i < 100; i++) {
    try {
      await api('GET', '/health');
      break;
    } catch {
      await sleep(100);
    }
  }
  const proj = await api('POST', '/projects', { path: project, name: 'demo-app' });
  const analysis = await api('POST', '/install/analyze', { url: `file://${repo}` });
  const plan = await api('POST', '/install/plan', {
    analysis_id: analysis.analysis_id,
    selections: [{ package_id: analysis.packages[0].id, tool: 'claude_code', scope: 'local', project_id: proj.id }],
  });
  const { batch_id } = await api('POST', '/install/execute', { plan_id: plan.plan_id, confirm: true });
  while (!(await api('GET', `/batches/${batch_id}`)).done) await sleep(100);
  log('installed push-demo in demo-app (Claude Code, local)');

  ctx = await firefox.launchPersistentContext(path.join(root, 'firefox'), {
    permissions: ['notifications'],
    firefoxUserPrefs: {
      'dom.push.enabled': true,
      'dom.push.connection.enabled': true,
      'dom.push.serverURL': 'wss://push.services.mozilla.com/',
    },
  });
  const hub = await ctx.newPage();
  await hub.goto(`${base}/settings#push`);
  await hub.evaluate(() => localStorage.setItem('ginhub.lang', 'en-US'));
  await hub.reload();
  await hub.getByRole('button', { name: 'Turn on notifications' }).click();
  await hub.getByText('On in this browser').waitFor({ timeout: 60_000 });
  log('subscribed through', (await api('GET', '/push/subscriptions')).items.map((s) => s.endpoint_host).join(', '));

  const blank = await ctx.newPage();
  await hub.close();
  log('GinHub tabs open: 0 (Firefox keeps running with a blank tab)');

  write(path.join(repo, 'SKILL.md'), skill(2));
  git('commit', '-qam', 'v2');
  log('new commit upstream; running the update check in the background');
  const since = Date.now();
  await api('POST', '/jobs/check_integration_updates/run');

  let note;
  for (let i = 0; i < 120 && !note?.delivery?.sent; i++) {
    await sleep(1000);
    const list = await api('GET', '/notifications?event_type=integration_update_available');
    note = list.items.find((n) => n.params?.name === 'push-demo' && Date.parse(n.created_at) >= since - 1000);
  }
  const health = await api('GET', '/health');
  log(
    'stored:',
    Boolean(note),
    '| delivery:',
    JSON.stringify(note?.delivery ?? null),
    '| live clients:',
    health.sse_clients,
  );

  await sleep(3000);
  const again = await ctx.newPage();
  await again.goto(base + '/');
  const shown = await again.evaluate(async () =>
    (await (await navigator.serviceWorker.ready).getNotifications()).map((n) => n.title),
  );
  log('shown by the service worker:', JSON.stringify(shown));
  await again.goto(`${base}/notifications`);
  const inCenter = await again
    .getByText('push-demo')
    .first()
    .waitFor({ timeout: 10_000 })
    .then(() => true)
    .catch(() => false);
  log('in the notification center:', inCenter);
  await blank.close();

  ok =
    Boolean(note?.delivery?.sent) && shown.some((t) => t.includes('push-demo')) && inCenter && health.sse_clients === 0;
} finally {
  await ctx?.close();
  server.kill('SIGTERM');
  await sleep(300);
  fs.rmSync(root, { recursive: true, force: true });
}
console.log(ok ? 'PASS' : 'FAIL');
process.exit(ok ? 0 : 1);
