# Changelog

All notable changes to GinHub are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Update Claude Code, Codex and OpenCode from the *Tools* page with their official update command (`claude update`,
  `codex update`, `opencode upgrade`), after confirmation. The command output and the version read afterwards are kept
  in the history.
- Update Claude Code marketplace plugins with `claude plugin update`, including the approval of a command declared by
  the marketplace (`--accept-command`).
- Host agent (`ginhub host-agent`, `scripts/install-host-agent.sh`): lets GinHub in Docker run those commands on your
  computer and keeps tool versions current. *Settings → Official commands* shows its state.
- `GINHUB_HOST_COMMANDS` to turn command execution off.

### Fixed

- OpenCode updates run `opencode upgrade <version>` with the version GinHub shows. Without it, OpenCode 1 tried to move
  to OpenCode 2, which its installer refuses.
- A tool update that exits with code 0 but leaves the installed version unchanged is reported as failed.
- Command output is stored without terminal escape codes.
- Claude Code marketplace plugins pinned to a commit by their marketplace are no longer reported as outdated when the
  plugin repository has newer commits, and a `claude plugin update` that changes nothing is recorded as such.
- GinHub does not use a host agent installed from an earlier version; *Settings → Official commands* asks to install
  it again.
- The *Tools* page no longer stays blank before the first inventory scan.
- Links to sections of the *Settings* page (`/settings#…`) scroll to the section.

## [0.1.0] - 2026-12-10

First public version.

### Added

- Adapters for Claude Code, OpenAI Codex, OpenCode and Antigravity: discovery of global and project Skills and
  Plugins, status, versions, origins and per-tool capabilities, based on each tool's documentation
  ([docs/ADAPTERS.md](docs/ADAPTERS.md)).
- Inventory with duplicates, global/local conflicts, version differences, unknown origins, local modifications and
  date confidence (proven, estimated, first seen, last modified).
- Installation from Git URLs (branch, tag or commit) with repository analysis, compatibility matrix, tool/scope/project
  selection, a reviewed plan, backups and verification. Repository content is never executed.
- Enable and disable through each tool's documented setting; removal per tool, per project or from every tool; batch
  operations; rollback from backups; operation history.
- Update Manager: new commits and version tags, release notes, pinned installations, individual and batch updates by
  type, tool, scope or project, local modification detection with a choice between upstream and local files.
- AI tool update checks (npm registry, Antigravity RPM repository) with links to the official instructions.
- Background worker with persisted schedules, a database lease, timeouts, retries with backoff and recovery after
  restarts; file watchers for the tool folders.
- Notification center, live updates over Server-Sent Events, Web Push (VAPID, RFC 8291 encryption) to several browsers,
  preferences per category, tool and integration, quiet hours, snooze, hourly limit and deduplication.
- Per-tool documentation extracted from the repositories, with sources.
- Svelte 5 interface with light, dark and system themes, Portuguese and English, responsive layouts and WCAG 2.2 AA
  checks.
- Docker image and Compose setup with same-path mounts, `scripts/setup.sh`, and an optional host probe for tool
  versions.
