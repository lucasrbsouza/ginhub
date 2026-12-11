// Starts the GinHub backend for end-to-end tests with a throw-away fixture:
// a fake home directory with skills for Claude Code and Codex, one authorized
// project with a local skill, and an empty data directory. The background
// worker is off so the tests never reach the network.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const port = process.argv[2] ?? '48484';
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ginhub-e2e-'));
const home = path.join(root, 'home');
const projects = path.join(root, 'projects');

function skill(dir, name, description) {
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(
    path.join(dir, 'SKILL.md'),
    `---\nname: ${name}\ndescription: ${description}\n---\n\n# ${name}\n\nUse it when testing GinHub.\n`,
  );
}

skill(path.join(home, '.claude/skills/hello-skill'), 'hello-skill', 'Says hello in a friendly way.');
skill(path.join(home, '.agents/skills/shared-skill'), 'shared-skill', 'A skill shared by Codex and OpenCode.');
fs.mkdirSync(path.join(home, '.codex'), { recursive: true });
fs.writeFileSync(path.join(home, '.claude/settings.json'), '{}\n');
const demo = path.join(projects, 'demo-app');
fs.mkdirSync(path.join(demo, '.git'), { recursive: true });
skill(path.join(demo, '.claude/skills/local-skill'), 'local-skill', 'Only for the demo project.');

const bin = process.env.GINHUB_BIN ?? path.resolve(here, '../../backend/target/debug/ginhub');
const child = spawn(bin, [], {
  stdio: 'inherit',
  env: {
    ...process.env,
    GINHUB_BIND: `127.0.0.1:${port}`,
    GINHUB_DATA_DIR: path.join(root, 'data'),
    GINHUB_STATIC_DIR: path.resolve(here, '../dist'),
    GINHUB_HOST_HOME: home,
    GINHUB_PROJECT_ROOTS: projects,
    GINHUB_WORKER: '0',
    GINHUB_WATCH: '0',
    GINHUB_LOG: 'warn',
  },
});

const stop = () => {
  child.kill('SIGTERM');
  fs.rmSync(root, { recursive: true, force: true });
};
process.on('SIGTERM', stop);
process.on('SIGINT', stop);
child.on('exit', (code) => process.exit(code ?? 0));
