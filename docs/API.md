# GinHub HTTP API

The frontend uses this API, and so can scripts. Everything is JSON under `/api`, served by the same process as the
interface (default `http://127.0.0.1:8484`).

## Conventions

**Request protection.** Every request must use an allowed `Host` (`localhost`, `127.0.0.1`, `[::1]` or a name in
`GINHUB_ALLOWED_HOSTS`). Requests that change state (`POST`, `PUT`, `PATCH`, `DELETE`) must send
`X-GinHub-Request: 1`, and their `Origin`, when present, must match the host.

**Access token.** When `GINHUB_ACCESS_TOKEN` is set, every endpoint except `/api/health`, `/api/meta` and `/api/auth`
needs `Authorization: Bearer <token>` or the `ginhub_token` cookie set by `POST /api/auth`.

```bash
curl -s -X POST http://127.0.0.1:8484/api/inventory/scan \
  -H 'X-GinHub-Request: 1' -H "Authorization: Bearer $GINHUB_ACCESS_TOKEN"
```

**Errors** use the HTTP status and a stable code:

```json
{ "error": { "code": "plan_expired", "message": "The plan expired or was already executed.", "details": null } }
```

Codes include `host_not_allowed`, `csrf`, `cross_origin`, `unauthorized`, `not_found`, `invalid_url`,
`repository_unreachable`, `ref_not_found`, `clone_failed`, `analysis_expired`, `plan_expired`,
`confirmation_required`, `nothing_selected`, `unknown_package`, `unknown_project`, `unknown_tool`, `project_required`,
`outside_project_roots`, `path_not_absolute`, `path_not_found`, `not_a_directory`, `not_writable`, `project_exists`,
`no_project_roots`, `no_backup`, `backup_expired`, `already_restored`, `not_finished`, `invalid_subscription`,
`no_subscription`, `invalid_preferences`, `invalid_settings`, `invalid_job_config`, `unsupported`, `database_error`
and `internal_error`.

**Lists** accept `page` (from 1) and `page_size` (default 50, at most 200) and answer
`{ "items": [...], "total": n, "page": p, "page_size": s }`.

**Times** are RFC 3339 strings in UTC. **Tools** are `claude_code`, `codex`, `opencode`, `antigravity`.

## Plan, confirm, execute

Every change to files is two steps:

1. `POST …/plan` describes exactly what would happen (installations, tool, scope, project, files, configuration keys,
   mechanism, conflicts, blocked items) and returns a `plan_id`. Nothing is written.
2. `POST …/execute` with `{ "plan_id": "…", "confirm": true }` runs it in the background and answers
   `202 { "batch_id": "…" }`. A plan is single-use and expires after 30 minutes.

Follow progress with `GET /api/batches/{batch_id}` (`done` becomes `true` after the operations and the inventory scan
that follows them) or through the `operation` and `batch_finished` events.

Each unit has a `mechanism`: `hub` (GinHub performs it), `command` (the tool's own CLI must do it; `commands` lists the
official command and `reason` explains why) or `unsupported`. Only `hub` units are executed.

## Endpoints

### System

| Method | Path | Description |
|---|---|---|
| GET | `/health` | Server, database and worker state, task heartbeats, number of live clients |
| GET | `/meta` | Version, VAPID public key, whether a token is required, home folder and allowed roots |
| POST | `/auth` | `{ "token" }` → sets the `ginhub_token` cookie (30 days) |
| GET | `/events` | Server-Sent Events stream (see below) |
| GET | `/dashboard` | Data for the dashboard: counts, attention items, tools, jobs |
| GET | `/tools` | Detected tools: version and its source, latest version, update instructions, capabilities, paths |
| POST | `/tools/check` | Runs the AI tool update check now |
| POST | `/tools/{id}/update/plan` | Preview of a tool update: installed and latest version, the exact `command`, `runnable`, `run_via` (`direct` or `host_agent`), `runner_reason` when it cannot run, `reason` when GinHub does not update this tool (Antigravity), `manual_command`, links |
| POST | `/tools/update/execute` | `{ "plan_id", "confirm": true }` → `{ "batch_id" }`; one `tool_update` operation whose details hold the command, exit code, output and the version read afterwards |
| GET | `/host-commands` | Whether GinHub can run official commands: `mode` (`direct`, `host_agent`, `none`), `available`, `reason` (`disabled`, `agent_not_installed`, `agent_not_running`, `agent_outdated`), `in_container`, the agent's last heartbeat |
| GET, PUT | `/settings` | Hub settings: `check_on_open`, `check_on_open_min_minutes`, `backup_retention_days`, `missing_retention_days` |
| GET | `/jobs` | Background jobs: interval, enabled, last and next run, last result |
| PATCH | `/jobs/{id}` | `{ "interval_secs"?, "enabled"? }` (minimum intervals apply) |
| POST | `/jobs/{id}/run` | Runs a job now; `{ "started": false }` if it is already running |

Job ids: `inventory_scan`, `check_integration_updates`, `check_tool_updates`, `cleanup`.

### Projects

| Method | Path | Description |
|---|---|---|
| GET | `/projects` | Registered projects with status and installation counts |
| POST | `/projects` | `{ "path", "name"? }`; the path must be inside `GINHUB_PROJECT_ROOTS` |
| GET | `/projects/suggestions` | Folders under the roots that look like projects |
| PATCH | `/projects/{id}` | `{ "name" }` |
| DELETE | `/projects/{id}` | Stops monitoring the project (no files are touched) |

### Inventory

| Method | Path | Description |
|---|---|---|
| GET | `/integrations` | Integrations (one per logical Skill or Plugin) with their installations summarized |
| GET | `/integrations/{id}` | Details: installations, origin, dates, flags, compatibility, operations |
| GET | `/integrations/{id}/docs` | Documentation per tool, with the source file of each section |
| PUT | `/integrations/{id}/compatibility/{tool}` | Records your own test: `{ "works": true \| false \| null, "note" }` |
| GET | `/installations` | Installations (one per tool, path and scope) |
| GET | `/installations/{id}` | One installation |
| GET | `/inventory/summary` | Totals by tool, kind, scope, status and flags; last scan |
| GET | `/inventory/facets` | Values available for each filter |
| POST | `/inventory/scan` | Runs an inventory scan now |
| GET | `/compatibility` | Compatibility matrix (integrations × tools) |
| GET | `/updates` | Installations with update information |
| POST | `/updates/check` | `{}` checks every installation in the background; `{ "installation_ids": [...] }` checks those now |

Filters for `/integrations`, `/installations`, `/compatibility` and `/updates`: `q`, `tool`, `kind` (`skill`,
`plugin`), `scope` (`global`, `local`), `project_id`, `status` (`active`, `disabled`, `problem`, `unknown`), `update`
(`available`, `pinned_newer`, `error`, `not_checkable`, `unknown`, `up_to_date`, `any`), `origin`, `managed` (`hub`,
`external`), `flag` (`duplicates`, `conflicts`, `modified`, `problems`, `unknown_source`), `integration_id`,
`include_missing`, `sort` (`name`, `updated`, `installed`, `first_seen`, `tools`, `updates`), `order` (`asc`, `desc`).

### Installing

| Method | Path | Description |
|---|---|---|
| POST | `/install/analyze` | `{ "url", "ref"? }` → packages found, documentation, compatibility per tool, targets with mechanism, refs (branches and tags), warnings |
| POST | `/install/plan` | `{ "analysis_id", "selections": [{ "package_id", "tool", "scope", "project_id" }] }` → units with files, mechanism and the risks found in the package (the interface asks for an explicit acknowledgement when a package runs code) |
| POST | `/install/execute` | `{ "plan_id", "confirm": true }` |

### Updating, removing, enabling

| Method | Path | Description |
|---|---|---|
| POST | `/updates/plan` | `{ "installation_ids", "policy": "overwrite" \| "keep_local", "include_pinned"?, "accept_commands"? }` → per unit: versions, commits, file changes upstream and local, conflicts, preserved files, other tools that load the same folder, blocked reason. Units updated by a tool's CLI have `mechanism: "command"`, the `commands`, and `runnable`, `run_via`, `runner_reason` |
| POST | `/updates/execute` | `{ "plan_id", "confirm": true }` |
| POST | `/remove/plan` | `{ "installation_ids" }` → files and configuration keys that will change |
| POST | `/remove/execute` | `{ "plan_id", "confirm": true }` |
| POST | `/toggle/plan` | `{ "installation_ids", "enable": true \| false }` |
| POST | `/toggle/execute` | `{ "plan_id", "confirm": true }` |

Claude Code marketplace plugins are updated with `claude plugin update … --json` when `runnable` is true. If the
marketplace declares a command that needs approval, the operation fails with `details.approval = { command, sha256 }`.
To go on, the user reviews that command and the client plans again with
`"accept_commands": { "<installation id>": "<sha256>" }`; the command then carries `--accept-command <sha256>`.

### History and rollback

| Method | Path | Description |
|---|---|---|
| GET | `/operations` | Operation history; filters `kind` (`install`, `update`, `remove`, `enable`, `disable`, `rollback`, `tool_update`), `status`, `tool`, `batch_id`, `installation_id`, `q` |
| GET | `/operations/{id}` | One operation with files changed, errors and backup |
| GET | `/operations/{id}/rollback` | What a rollback would restore |
| POST | `/operations/{id}/rollback` | `{ "confirm": true }` → `202 { "operation_id" }` |
| GET | `/batches/{id}` | Batch progress: `done`, `total`, `succeeded`, `failed`, `skipped`, operations |
| GET | `/backups` | Backups; filter `installation_id` |

### Notifications and Web Push

| Method | Path | Description |
|---|---|---|
| GET | `/notifications` | Filters `status` (`unread`, `read`, `archived`, `all`; default: not archived), `category`, `priority`, `tool`, `event_type`, `q` |
| GET | `/notifications/counts` | Unread totals, by category and priority |
| GET | `/notifications/{id}` | One notification with delivery attempts |
| POST | `/notifications/{id}/{action}` | `action`: `read`, `unread`, `archive`, `unarchive`, `dismiss` |
| POST | `/notifications/read-all` | Marks every notification as read |
| POST | `/notifications/{id}/resend` | Queues the push again |
| GET, PUT | `/settings/notifications` | Preferences: global switch, per-category center/push, minimum push priority, muted tools and integrations, snooze, quiet hours, hourly limit, deduplication window, retention, push language |
| GET | `/push/public-key` | VAPID public key (base64url) |
| GET | `/push/subscriptions` | Subscribed browsers and devices (endpoint host only) |
| POST | `/push/subscriptions` | A `PushSubscription` as serialized by the browser, plus an optional `label` |
| POST | `/push/subscriptions/lookup` | `{ "endpoint" }` → the id of this browser's subscription |
| PATCH | `/push/subscriptions/{id}` | `{ "label"?, "enabled"? }` |
| DELETE | `/push/subscriptions/{id}` | Removes a subscription |
| POST | `/push/test` | Sends a test notification to one subscription (`{ "subscription_id" }`) or to all; answers `202 { "notification_id" }` |

Categories: `updates`, `security`, `compatibility`, `tools`, `integrations`, `projects`, `installations`, `system`,
`general`. Priorities: `critical`, `high`, `medium`, `low`. The criteria are in the README.

## Server-Sent Events

`GET /api/events` streams JSON messages, each with a `type`:

| Type | When | Payload |
|---|---|---|
| `notification` | A notification was created (`new: true`) or occurred again | `notification`, `new` |
| `notifications_changed` | Read or archive state changed | — |
| `operation` | An operation started, progressed or finished | `operation` |
| `batch_finished` | Every operation of a batch and the follow-up scan finished | `batch_id`, `summary` |
| `inventory_changed` | A scan changed the inventory | `summary` |
| `tools_changed` | Tool versions or update information changed | — |
| `job` | A background job started or finished | `job_id`, `status` |

The stream sends a keep-alive comment every 15 seconds. Clients reconnect on their own; after reconnecting, refetch what you display.
