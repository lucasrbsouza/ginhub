<p align="center">
  <img src="frontend/public/icons/icon-192.png" width="72" height="72" alt="" />
</p>

<h1 align="center">GinHub</h1>

<p align="center">
  One local place to see, install, update and monitor the Skills and Plugins of your AI coding tools:
  Claude Code, OpenAI Codex, OpenCode and Antigravity.
</p>

<p align="center">
  <a href="README.pt-BR.md">Português</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="docs/ADAPTERS.md">Tool support</a> ·
  <a href="docs/API.md">API</a> ·
  <a href="SECURITY.md">Security</a>
</p>

<p align="center">
  <a href="https://github.com/lucasrbsouza/ginhub/actions/workflows/ci.yml"><img src="https://github.com/lucasrbsouza/ginhub/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License" /></a>
</p>

<p align="center">
  <img src="docs/screenshots/dashboard-light.png" alt="GinHub dashboard listing the four detected AI tools, pending updates and unread notifications" width="900" />
</p>

---

## The problem

If you use more than one AI coding tool, Skills and Plugins pile up in many folders: `~/.claude/skills`,
`~/.agents/skills`, `~/.config/opencode`, `~/.gemini/config`, plugin caches, and the same folders again inside each
project. After a few weeks it is hard to answer simple questions:

- What is installed, in which tool, globally or in which project?
- Where did it come from, which version is it, and is there a newer one?
- Is the same skill installed twice with different versions?
- How is it used in Codex, as opposed to Claude Code?

GinHub answers those questions from one web interface that runs on your machine, and lets you act on the answers:
install from a Git URL, update one installation or many, enable, disable, remove, and roll back. A background service
keeps checking while the page is closed and notifies you, including with system notifications through Web Push.

GinHub is local-first: no account, no cloud service. It only reaches the network to read public package registries and
Git repositories, and to hand notifications to your browser's push service.

## Features

**Inventory**

- Discovers Skills and Plugins of the four tools, global and per project, with one independent adapter per tool
  ([docs/ADAPTERS.md](docs/ADAPTERS.md) lists every path and mechanism with its official source).
- For each installation: tool, scope, project, path, origin repository, branch, tag or commit, installed version,
  status, update state, last check, documentation and compatibility.
- Dates are never invented. GinHub tells apart a proven install date (recorded by the tool or by GinHub), an estimate
  from file times (labelled as such), the date GinHub first saw it and the last modification.
- Flags duplicates across tools, global and local copies of the same skill, different versions across projects,
  installations without a known origin, locally modified files and items not installed by GinHub.
- One physical folder can be loaded by several tools (OpenCode also reads `~/.claude/skills` and `~/.agents/skills`).
  GinHub models each tool/folder pair and lists every tool an operation affects.

**Management**

- Install from a Git URL (GitHub or any HTTPS Git host), on a branch, tag or commit. GinHub analyses the repository,
  finds Skills and Plugins, shows a compatibility matrix, lets you pick tools, scope and project, shows exactly which
  files will be written, and asks for confirmation.
- Installs are controlled file copies. Scripts, hooks and commands from repositories are **never** executed. When a
  tool requires its own CLI, GinHub shows the official command and explains why. Claude Code marketplace plugin
  updates (`claude plugin update`) are run by GinHub itself after you confirm, when it can run commands on your
  computer ([official commands](#official-tool-commands-host-agent)).
- Enable and disable through each tool's documented setting (`skillOverrides` in Claude Code, `[[skills.config]]` and
  `[plugins.*]` in Codex). Where a tool has no such mechanism, GinHub says so.
- Remove from one tool, from one project, or from every tool at once, in batch.
- Every change is planned first (affected installation, tool, scope, project, files and configuration keys), then
  confirmed, backed up, applied atomically, verified and recorded. Any operation can be rolled back while its backup
  exists.

**Updates**

- Detects new commits on the followed branch and newer version tags, with the commit list and GitHub release notes
  when available.
- Installations pinned to a tag or commit are never moved unless you ask for it.
- Update one installation, a selection, or filter by type, tool, scope or project. Each installation is independent:
  updating Claude Code's copy leaves Codex's copy alone.
- Before updating, GinHub compares your files with the version it installed and shows files added, removed or changed
  upstream and locally. You choose whether upstream wins (your edits stay in the backup) or local edits are kept.
  Files you added yourself are always preserved.
- Detects new versions of the AI tools themselves (npm registry, Antigravity's RPM repository) and updates Claude Code,
  Codex and OpenCode with their official update command (`claude update`, `codex update`, `opencode upgrade <version>`)
  after you confirm. The command, its output and the version read afterwards are recorded in the history; an update
  that leaves the version unchanged is reported as failed. Antigravity is
  installed as a system package that needs administrator rights, so GinHub only links to its instructions. Nothing is
  ever updated automatically.

**Monitoring and notifications**

- A background worker inside the server, independent of the browser: inventory scan every 15 minutes, Skill and
  Plugin updates every 6 hours, AI tool updates every 12 hours, cleanup daily. Intervals are configurable.
- Also watches for archived or removed source repositories, license changes, published security advisories (GitHub),
  invalid tool configuration, missing folders, conflicting global and local copies, and failed checks.
- Notification center with read, unread, archive, dismiss, filters by category, priority and tool, search, and a
  recommended action for each event. New events arrive live (Server-Sent Events).
- System notifications through Web Push, also when the GinHub page is closed (see
  [limitations](#web-push-what-works-and-what-does-not)). Several browsers and devices can subscribe.
- Preferences per category, tool and integration; push only above a priority; snooze; quiet hours; a per-hour push
  limit; deduplication.

**Interface**

- Light, dark and system themes, Portuguese (Brazil, default) and English, responsive from small phones to ultrawide
  monitors, keyboard accessible, tested with axe against WCAG 2.2 AA.

## Screenshots

These are real screenshots of GinHub running against a sample home folder created by
[`frontend/scripts/screenshots.mjs`](frontend/scripts/screenshots.mjs).

| | |
|---|---|
| ![Inventory table with integrations, tools, scope and notes](docs/screenshots/inventory.png) | ![Dark theme compatibility matrix](docs/screenshots/compatibility.png) |
| ![Updates page in Portuguese with four available updates](docs/screenshots/updates.png) | ![Notification center in the dark theme](docs/screenshots/notifications.png) |
| ![Integration page, compatibility tab with evidence](docs/screenshots/integration.png) | ![Dashboard on a phone](docs/screenshots/mobile.png) |

## How it works

```
 browser ──HTTP/SSE──▶ ┌──────────────── GinHub container ────────────────┐
   ▲                   │ Axum API ─ adapters (Claude Code, Codex,         │
   │ Web Push          │            OpenCode, Antigravity)                │
   │                   │ background worker ─ scheduler ─ push delivery    │
 push service ◀────────│ SQLite (data/ginhub.db) · backups · VAPID key    │
                       └──────┬───────────────────────────────────────────┘
                              │ bind mounts at the same absolute paths
                ~/.claude  ~/.codex  ~/.agents  ~/.config/opencode  ~/.gemini
                          + the project folders you authorize

 host agent (optional, on your computer) ◀── data/host-agent/ ──▶ GinHub
   runs only: claude update · codex update · opencode upgrade · claude plugin update
```

- **Backend**: Rust, Axum and Tokio, SQLite with versioned migrations (sqlx), structured logs (tracing). Modules:
  `adapters`, `inventory`, `installation`, `uninstallation`, `activation`, `update_manager`, `tool_updates`,
  `compatibility`, `documentation`, `projects`, `filesystem`, `operations` (plans, backups, rollback),
  `notifications`, `notification_delivery` (Web Push, RFC 8291/8292), `scheduler`, `background_worker`, `api`.
- **Frontend**: Svelte 5 and TypeScript, a small design system (`src/lib/ds`), i18n dictionaries, a service worker
  for push.
- **Same-path mounts**: inside Docker every host folder is mounted at the absolute path it has on the host, so paths
  recorded by the tools stay valid without translation.

More: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) · [docs/API.md](docs/API.md) · [docs/ADAPTERS.md](docs/ADAPTERS.md)

## Requirements

- Docker Engine 24+ with Compose v2, or Docker Desktop.
- Linux or macOS. On Windows, run GinHub inside WSL 2 next to the tools installed there; native Windows paths
  (`C:\Users\…`) are not supported yet.
- A browser for the interface. For system notifications: a desktop browser with Web Push (Firefox, Chrome, Edge,
  Safari 16.1+ on macOS).

## Quick start

```bash
git clone https://github.com/lucasrbsouza/ginhub.git
cd ginhub
scripts/setup.sh --project-root ~/code     # the folder that holds your projects; repeatable, optional
docker compose up -d --build
```

Open <http://localhost:8484>. The first inventory scan runs right away.

`scripts/setup.sh` writes two git-ignored files:

- `.env`: your user and group IDs (so files GinHub writes keep your ownership), your home folder, the authorized
  project roots and the published address.
- `docker-compose.override.yml`: one bind mount per tool folder that exists on your machine
  (`~/.claude`, `~/.codex`, `~/.agents`, `~/.config/opencode`, `~/.gemini`), read-only mounts used only to detect
  versions, and your project roots.

Re-run it after installing another tool or to add a project root. If you prefer to configure by hand, copy
`.env.example` to `.env` and `docker-compose.override.example.yml` to `docker-compose.override.yml`.

Useful commands:

```bash
docker compose logs -f ginhub        # structured logs
docker compose ps                    # health status
docker compose down                  # stop (data stays in ./data)
docker compose up -d --build         # update after git pull
```

### Official tool commands (host agent)

A container cannot start programs installed on your computer, so from Docker GinHub cannot run `claude update` or
`codex --version` by itself. The **host agent** is the optional piece that can. It is the same GinHub binary, started
as a user service on your computer:

```bash
scripts/install-host-agent.sh              # Linux (systemd --user) and macOS (launchd)
scripts/install-host-agent.sh --uninstall
```

Run it after `docker compose up -d --build`: on Linux the script takes the binary from the `ginhub:local` image, so the
agent matches the running container; otherwise it uses `backend/target/release/ginhub` (on macOS build it first with
`cd backend && cargo build --release`). Binaries from GinHub versions without the agent are skipped. It refuses to run
as root.

What the agent does, and nothing else:

- Runs, as your user, only these commands, with validated arguments and without a shell: `claude update`,
  `codex update`, `opencode upgrade <version>` and `claude plugin update <plugin@marketplace> --scope <scope> --json`. Each run
  is something you confirmed in GinHub; the output is stored in the history.
- Records the `--version` of each CLI into `data/host-probe.json` at start, every 5 minutes and after an update, so the
  versions GinHub shows stay current.
- Talks to GinHub only through files in `data/host-agent/` (folder mode 0700, files owned by your user). It opens no
  network port.

*Settings → Official commands* shows whether the agent is connected. Without it, GinHub keeps showing the commands for
you to run. When GinHub runs directly on your computer (outside Docker), it runs these commands itself and needs no
agent. Set `GINHUB_HOST_COMMANDS=false` to only show commands.

If a Claude Code marketplace declares a command of its own for an update, Claude Code refuses to go on until a person
approves that exact command. GinHub shows it and runs the update again with `--accept-command <sha256>` only if you
approve; it never passes `--yes`.

Without the agent, tool versions can still be recorded with the host probe (it writes `data/host-probe.json` and
nothing else):

```bash
scripts/host-probe.sh          # Linux/macOS
scripts/host-probe.ps1         # Windows PowerShell
```

## Using GinHub

**Projects.** Local installations are found only in projects you register on the *Projects* page, and only inside the
roots passed to `setup.sh` (`GINHUB_PROJECT_ROOTS`). GinHub never scans your disk on its own. A project that
disappears is reported, not deleted.

**Installing.** *Install* → paste a repository URL (and optionally a branch, tag or commit) → GinHub lists what it
found, with documentation and a compatibility matrix → pick tools, scope and project → review the files and settings
that will change → confirm. Plugins that run code inside a tool (OpenCode plugins, for example) require an explicit
acknowledgement.

**Updating.** *Updates* lists every installation with a newer version, the commits or release notes in between, and
what changes. Use the per-row button, select several rows, or *Update all*. A pinned installation appears in its own
tab and is only moved when you include it explicitly. Results, failures and skipped items are shown per installation,
and every update can be rolled back from *History*. Updates done by a tool's own CLI (Claude Code marketplace plugins) have
no GinHub backup; the tool keeps its previous version in its own cache.

**Updating AI tools.** *Tools* → *Update Claude Code* (or Codex, OpenCode) shows the exact command and runs it after you
confirm, then reads the installed version again. From Docker this needs the
[host agent](#official-tool-commands-host-agent).

**Enabling, disabling, removing.** From an integration's page or the inventory's bulk bar. The confirmation dialog
lists the tool, scope, project, files and configuration keys involved. When a tool has no supported mechanism, the
dialog explains it and shows the documented alternative.

**Notifications.** *Settings → Notifications* sets what reaches the notification center and what is pushed to the
system, per category and tool, plus quiet hours, snooze and the hourly limit. *Settings → System notifications* turns
on Web Push for the current browser and lists every subscribed browser or device.

### Notification priorities

| Priority | Used for | Pushed by default |
|---|---|---|
| Critical | Security advisories rated high or critical; a failed operation whose automatic restore also failed | Yes, even during quiet hours or snooze |
| High | Other security advisories; failed operations; source repository removed or unreachable; invalid tool configuration; broken installations; a monitored folder or project that disappeared; an operation interrupted by a restart | Yes |
| Medium | New version of a Skill or Plugin; new version of an AI tool; archived repository; license change; local modifications detected; global and local copies that differ; incompatibility found; repeated check failures | Yes |
| Low | New installations found; pinned installation with a newer version available; a single failed check | No (center only) |

The push threshold is configurable. Repeated events are merged (deduplication window, 24 hours by default) and an
event that describes a state (such as "version X is available") is reported once.

## Background monitoring

The worker starts with the server and does not depend on the frontend. Jobs are stored in SQLite with their schedule,
last result and next run. A lease in the database guarantees that a single instance runs them, even if two containers
share the data folder.

| Situation | Monitoring | Notifications |
|---|---|---|
| Container running, page open | Active | Center, live updates and push |
| Container running, page closed | Active | Push, where supported |
| Container running, browser closed | Active | Push in the background, where the browser and OS support it |
| Container stopped | Stopped | None |
| Container restarted | Resumes on its own; schedules are kept | Stored notifications and pending deliveries are kept |

After an unclean stop (power loss, `docker kill`), work that was running is marked *interrupted* and reported, and the
worker takes over again once the previous lease expires (90 seconds).

What was validated (December 2026, Docker 29, Linux): the worker detected a new upstream commit of an installed skill
with no page open (0 SSE clients), stored the notification, and delivered it through Mozilla's push service to Firefox
159 with no GinHub tab open; the service worker displayed it as a system notification, and the notification was in the
center after reopening the page. Graceful restarts and `SIGKILL` recovery were also checked. To repeat the push part
on your machine: [`frontend/scripts/validate-background-push.mjs`](frontend/scripts/validate-background-push.mjs).

### Web Push: what works and what does not

Web Push is a browser feature, not something Docker can do by itself: the container hands the encrypted message to
your browser vendor's push service, and the browser shows it.

- It requires the notification permission, a supported browser, a registered service worker, outbound internet access
  from the container to the push service, and a secure context (`https://` or `http://localhost`).
- With the page closed, notifications arrive as long as the browser process is running. With the browser fully closed,
  delivery depends on the browser and OS: Chrome and Edge keep receiving pushes after the last window closes when their
  "continue running background apps" setting is on; otherwise the push service queues the message and the browser
  shows it the next time it starts (GinHub asks the push service to keep each message for 24 hours).
- Chromium builds without Google API keys (such as Playwright's Chromium) create subscriptions that the push service
  rejects. Use a branded Chrome, Edge, Firefox or Safari.
- System appearance (sound, grouping, banners) is controlled by the OS. Do Not Disturb or focus modes may hide them.
- If a push fails, the notification is still in the center. Subscriptions the push service reports as expired are
  disabled automatically.
- The VAPID key is created on first start in `data/vapid_private_key.pem` (mode 0600). Deleting it invalidates every
  subscription.

## Access from other devices

By default GinHub listens on `127.0.0.1` only. To open it from your phone or another computer:

1. Put it behind HTTPS. Browsers only allow service workers and push on secure origins, so plain
   `http://192.168.x.x:8484` shows the interface but cannot receive system notifications. A reverse proxy with a
   certificate your devices trust works well, for example Caddy with an internal CA:
   ```
   ginhub.lan {
     tls internal
     reverse_proxy 127.0.0.1:8484
   }
   ```
2. Add the host name to `GINHUB_ALLOWED_HOSTS` in `.env` (requests with other `Host` headers are rejected to block DNS
   rebinding).
3. Set `GINHUB_ACCESS_TOKEN` (`scripts/setup.sh --lan` generates one). The browser asks for it once and keeps it in an
   HTTP-only cookie.
4. Only if the proxy runs on another machine, publish the port on the network with `GINHUB_PUBLISH=0.0.0.0:8484`.

Anyone who can reach GinHub with the token can change files in your tool folders. Do not expose it to the internet.

## Configuration

All settings are environment variables, documented in [.env.example](.env.example). The most relevant:

| Variable | Default | Purpose |
|---|---|---|
| `GINHUB_HOST_HOME` | — | Your home folder (absolute path) |
| `GINHUB_PROJECT_ROOTS` | empty | Folders under which projects can be registered (`:`-separated) |
| `GINHUB_EXTRA_ROOTS` | empty | Other folders GinHub may write to |
| `GINHUB_PUBLISH` | `127.0.0.1:8484` | Where Docker publishes the port |
| `GINHUB_ACCESS_TOKEN` | empty | Token required for every API call |
| `GINHUB_ALLOWED_HOSTS` | `localhost,127.0.0.1` | Accepted `Host` headers |
| `GINHUB_GITHUB_TOKEN` | empty | Raises GitHub's API rate limit (no scopes needed) |
| `GINHUB_VAPID_SUBJECT` | project URL | Contact sent to push services |
| `GINHUB_WORKER` / `GINHUB_WATCH` | `true` | Background worker and file watchers |
| `GINHUB_HOST_COMMANDS` | `true` | Run official tool commands after confirmation (from Docker: needs the host agent) |
| `GINHUB_LOG` / `GINHUB_LOG_FORMAT` | `info` / `json` | Log filter and format |

## Security

GinHub edits files that belong to other tools, so it is deliberately conservative:

- It writes only inside the tool folders and the roots you authorize, after resolving symlinks and rejecting path
  traversal; it never deletes a file that is not part of the identified installation.
- Repository content is copied, never executed. Symlinks and `.git` folders in packages are not copied.
- Every change is planned, confirmed, backed up and logged; configuration files are edited with format-preserving
  editors and written atomically.
- The API accepts only allowed host names, requires a custom header and same-origin requests for changes (CSRF), and an
  optional access token. The container runs as your user, without capabilities, on a read-only image.
- Official tool commands run only after confirmation, from a fixed list, with validated arguments and no shell. The
  optional host agent accepts nothing else, never runs as root and opens no network port.

Details and how to report a vulnerability: [SECURITY.md](SECURITY.md).

## Development

```bash
# backend (http://127.0.0.1:8484)
cd backend && cargo run

# frontend with hot reload (http://localhost:5173, proxies /api to the backend)
cd frontend && npm ci && npm run dev
```

Checks run by CI:

```bash
cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd frontend && npm run format:check && npm run check && npm test && npm run build && npx playwright test
```

The Playwright suite starts the real backend against a throw-away home folder and checks navigation, themes,
languages, responsive layouts, keyboard use and WCAG 2.2 AA rules with axe. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Status and roadmap

Version 0.1.0. Everything listed under *Features* is implemented and covered by automated tests or by the validation
described above. Known limitations:

- Inside Docker, running tool updates and reading versions of tools that keep no version file need the host agent (or
  the host probe, for versions only).
- Native Windows paths are not supported (use WSL 2).
- OpenCode skills and Antigravity skills cannot be enabled or disabled automatically: neither tool documents a stable
  mechanism (see [docs/ADAPTERS.md](docs/ADAPTERS.md)).
- Marketplace plugins of Claude Code and Codex are installed and removed with the tools' own CLI; GinHub shows the
  commands. Codex marketplace plugins have no documented update command, so their update is also shown as commands.
- Antigravity is updated by the system package manager or its own updater (administrator rights); GinHub only shows
  how.

Roadmap:

- Prebuilt multi-arch images and signed releases.
- Native Windows support.
- More tools (Gemini CLI, Cursor, Windsurf) through new adapters.
- Import and export of the inventory.

## Contributing

Issues and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md); adding a tool starts with
[docs/ADAPTERS.md](docs/ADAPTERS.md). Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

[MIT](LICENSE)
