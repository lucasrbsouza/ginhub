# Architecture

GinHub is one Rust process that serves the API, the built Svelte frontend and Server-Sent Events, and runs the
background worker. State lives in one SQLite database plus a data folder. This document explains how the parts fit
together and why.

## Repository layout

```
backend/            Rust server (Axum, Tokio, sqlx)
  migrations/       versioned SQL migrations (applied on start)
  src/
    adapters/       one module per AI tool + shared parsing (frontmatter, manifests)
    analysis/       inspects a cloned repository: packages, formats, features, risks
    inventory/      scan, storage and queries of integrations and installations
    installation/   analyze → plan → execute for installs from Git URLs
    update_manager/ update detection (check) and application (apply)
    uninstallation/ removal plans and rollback plans
    activation/     enable/disable plans
    operations/     operation records, batches, backups, swap-in
    compatibility/  compatibility rules and evidence
    documentation/  per-tool documentation extracted from packages
    projects/       authorized projects
    filesystem/     safe paths, atomic writes, format-preserving config editors
    sources/        hardened git client, npm/RPM/GitHub registries, HTTP cache
    tool_updates/   new versions of the AI tools themselves; tool update plans
    host_commands/  the official tool commands GinHub may run, direct runner, host agent
    notifications/  creation, preferences, deduplication, messages (pt-BR/en-US)
    notification_delivery/  push queue and Web Push (RFC 8291 encryption, RFC 8292 VAPID)
    scheduler/      job table, leases, retries
    background_worker/  job loop, watchers, startup recovery
    api/            HTTP routes, request guard, SSE
frontend/           Svelte 5 + TypeScript
  src/lib/ds/       design system components
  src/lib/components/  domain components (notification row, update changes…)
  src/pages/        one component per route
  src/lib/i18n/     dictionaries and formatting
  public/sw.js      service worker (push and notification clicks)
  tests/, e2e/      vitest and Playwright suites
scripts/            setup.sh (Docker mounts), install-host-agent.sh, host-probe.sh/.ps1
docs/               this folder
```

## Data model

`tools`, `projects`, `integrations` (one logical Skill or Plugin, grouped by normalized name and origin),
`installations` (one per tool, path and scope, with versions, dates and their confidence, status and update state),
`managed_packages` (what GinHub installed: source URL, ref, commit, subpath and the hash of every file, used to detect
local modifications), `operations` and `backups`, `compatibility` (status per tool with evidence), `docs_cache`,
`notifications`, `push_subscriptions`, `notification_deliveries`, `settings`, `jobs`, `job_runs`, `http_cache` and
`worker_lease`.

Migrations are numbered files applied in a transaction on start; a released migration is never edited, so upgrading
GinHub keeps existing data.

## Inventory scan

1. Each adapter lists installations it can see, read-only: global folders under the home folder and each registered
   project. It reports kind, format, path, scope, version and where the version came from, status, read-only
   locations, configuration problems, and per-tool capabilities (`hub`, `command`, `unsupported` per operation).
2. The scan merges these with what is stored: new installations get `first_seen_at`; vanished ones are marked missing
   (and removed after `missing_retention_days`); content hashes reveal changes.
3. Installations are grouped into integrations; flags are computed (duplicates, global/local conflicts, different
   versions, unknown origin, local modifications).
4. Compatibility is evaluated from the package format and features, documentation and your own test results, with the
   evidence stored.
5. Events (new, missing, broken, conflicting) become notifications; an `inventory_changed` event updates open pages.

Scans are serialized by a lock and run on schedule, after file watcher events (debounced), after each batch of
operations and on demand.

## Operations

Every change follows the same path: **plan** (pure, stored in memory for 30 minutes, single use) → **confirmation** →
**execute** in a background task, serialized by a lock so two batches never touch files at once:

1. Back up the affected path into `data/backups/<id>` (or record that it did not exist).
2. Stage the new content next to the target, then swap it in with renames (`operations::backups::swap_in`), so a
   failure leaves either the old or the new version, never a mix.
3. Edit configuration with the format-preserving editors (`filesystem::config_edit`) and atomic writes.
4. Verify the result (the installed files and the edited configuration are read back).
5. On failure, restore from the backup and record whether the restore worked.
6. Record the operation, then rescan and mark the batch done.

Rollback is recorded as an operation too: it swaps the backup back in (each backup can be restored once) and
restores GinHub's ownership record of the package. It affects only the installation of the original operation.

### Official tool commands

Some changes belong to a tool's own CLI: Claude Code marketplace plugin updates and the tools' self-updates.
`host_commands::HostCommand` is the closed list of what GinHub may run (`claude plugin update`, `claude update`,
`codex update`, `opencode upgrade <version>`); it validates the arguments and builds `argv` without a shell. `host_commands::run`
picks the runner from `host_commands::status`:

- **direct**: GinHub runs on the host (no `GINHUB_IN_CONTAINER`, `/.dockerenv` or `/run/.containerenv`) and starts the
  program itself, with `PATH` limited to the user's `PATH` plus the usual install folders (or `GINHUB_HOST_PATH`).
- **host_agent**: GinHub runs in a container. It writes the request to `data/host-agent/requests/<id>.json` and waits
  for `responses/<id>.json`. The agent (`ginhub host-agent`, a user service on the host) claims a request by renaming
  it into `active/`, validates it again, runs it and writes the response. It rewrites `agent.json` every 5 seconds;
  a heartbeat older than 30 seconds, or marked `stopped`, means the agent is not running. The heartbeat also carries
  the agent's request format (`protocol`); an agent older than `agent::PROTOCOL` is reported as `agent_outdated` and
  not used, because it would ignore fields it does not know.
- **none**: commands are only shown (`GINHUB_HOST_COMMANDS=false`, or no agent).

Update plans mark such units `runnable`. Executing them stores the command, exit code and output in the operation
details. For Claude Code, the JSON result of `claude plugin update --json` decides success; a marketplace command that
needs approval is returned in `details.approval` and approved by planning again with `accept_commands`; an
`up_to_date` result is recorded as skipped ("nothing changed"). Tool updates read the installed version again
afterwards (the agent refreshes `host-probe.json`): exit code 0 with an unchanged version, when an update was
available, is a failure. These operations have no backup:
the tool's CLI owns the change.

## Update detection

For installations with a known origin, `git ls-remote` gives the branch head and tags. If the installed commit differs
from the head of the followed branch, a blobless fetch into GinHub's cache gives the commits in between and the file
changes in the package's subfolder. Tag-pinned installations compare semantic versions; commit-pinned installations
report newer commits but are never moved without explicit consent. For GitHub repositories, release notes, archived or
removed status, license changes and published security advisories are read from the GitHub API (cached, rate-limit
aware, optional token).

## Background worker

- On start: migrations, VAPID key, startup recovery (job runs and operations left `running` are marked `interrupted`
  and reported), then the job loop, the push delivery loop and the file watchers.
- The job loop wakes every `GINHUB_TICK_SECS` (15 s) or when woken (manual run, watcher), takes or renews the
  `worker_lease` row (90 s), claims due jobs and runs each in its own task with a timeout. Failures are retried with
  exponential backoff; a job never runs twice at the same time; another instance sharing the database waits for the
  lease.
- Jobs and intervals: `inventory_scan` (15 min), `check_integration_updates` (6 h), `check_tool_updates` (12 h),
  `cleanup` (24 h: expired notifications, old backups, HTTP cache). Intervals are configurable within minimums that
  respect remote rate limits.
- Shutdown (`SIGTERM`) stops accepting work, lets running steps finish where possible and releases the lease.

## Notifications

1. A component emits an event with a type, category, priority, deduplication key and parameters.
2. Preferences are applied: global switch, category, muted tool or integration. Suppressed events are not stored.
3. Deduplication: an open notification with the same key is updated (`occurrences + 1`) instead of creating a new one;
   state events ("version X available") are reported once per state.
4. The notification is stored, then the push decision is taken: category push switch, minimum priority, snooze and
   quiet hours (critical events bypass them) and the hourly limit of pushes actually queued.
5. One delivery row per enabled subscription is queued in the same transaction, and `notification` is published on
   the event bus for open pages.
6. The delivery loop encrypts the payload for each subscription and posts it with a VAPID signature. 2xx marks it sent;
   404/410 disables the subscription; 429/5xx retries with backoff; other errors are recorded. Push texts are rendered
   on the server in the chosen push language.
7. The service worker shows the notification and, on click, focuses or opens the Hub at the related page. Clicking
   never triggers an operation.

## Frontend

- A small router maps paths to page components; filters live in the URL so they survive navigation and reloads.
- `Resource` objects load data, expose loading, error and data states, and reload when relevant SSE events arrive.
- All text comes from `pt-BR.json` and `en-US.json` through `t()`, with plural rules and `Intl` formatting. Text that the
  backend writes in English (explanations, reasons) is translated by `serverText()` using `server.pt-BR.json`.
- Theme tokens are CSS variables per theme; a tiny script in `index.html` applies the saved theme before the first
  paint.

## Docker

The image contains the server binary, the built frontend, `git`, CA certificates and `tini`. It runs as the host
user's UID/GID with a read-only root filesystem. Host folders are bind-mounted **at their host path**, so a path
recorded by a tool (for example `installPath` in Claude Code's registry) is valid inside the container as is. The
container cannot run host programs; tool versions come from files, from the optional host agent or from the host
probe, and tool commands run through the host agent (see *Official tool commands*).
