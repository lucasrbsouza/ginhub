# Security policy

GinHub reads and changes files that belong to your AI coding tools, so security issues matter even though it runs
locally. Thank you for reporting them responsibly.

## Reporting a vulnerability

Please **do not open a public issue**. Use GitHub's private vulnerability reporting:
*Security* tab of the repository → *Report a vulnerability*.

Include what you can: affected version or commit, configuration (Docker or not, LAN exposure, access token), steps to
reproduce and the impact you expect. You should get a first answer within 7 days. Fixes are released as soon as
possible and credited in the changelog unless you prefer otherwise.

## Supported versions

Only the latest release and the `main` branch receive security fixes while the project is in 0.x.

## Threat model

GinHub is designed to run on your own machine, for one user, reachable from `localhost`. In scope:

- Another website open in your browser trying to drive the local API (CSRF, DNS rebinding).
- A malicious or compromised Skill or Plugin repository that you analyse or install.
- Paths in tool configuration files or repositories that try to make GinHub read or write outside its allowed folders.
- Push subscription endpoints used to make the server send requests to arbitrary hosts (SSRF).
- Anything that could make GinHub, or its host agent, run a program other than the official tool commands you
  confirmed, or pass them arguments you did not see.

Out of scope: an attacker who already runs code as your user, or who has the access token and network access to a
GinHub you exposed on purpose.

## Protections

**API**

- Binds to `127.0.0.1` by default; Docker publishes the port on `127.0.0.1` only.
- The `Host` header must be an allowed name (`localhost`, `127.0.0.1`, `[::1]` and `GINHUB_ALLOWED_HOSTS`), which
  blocks DNS rebinding.
- Every state-changing request needs the `X-GinHub-Request: 1` header, which a cross-site page cannot send without a
  CORS preflight (GinHub enables no CORS), and an `Origin`, when present, that matches the host.
- Optional access token (`GINHUB_ACCESS_TOKEN`), compared in constant time, sent as a bearer token or kept by the
  browser in an `HttpOnly`, `SameSite=Strict` cookie.
- Strict Content Security Policy (`script-src 'self'`, no inline scripts, `frame-ancestors 'none'`), `nosniff`,
  `no-referrer`, request body limit of 1 MiB.

**Files**

- Writes are allowed only inside the tool folders (`~/.claude`, `~/.codex`, `~/.agents`, `~/.config/opencode`,
  `~/.gemini/config`), registered projects inside `GINHUB_PROJECT_ROOTS`, and `GINHUB_EXTRA_ROOTS`. Paths are
  normalized, `..` is rejected, and symlinks are resolved before the check, so a link cannot lead outside the roots.
- Read-only locations (Claude Code's synced skills, Codex system skills, Antigravity built-ins) are never modified.
- Removal deletes only the folder or file that the identified installation consists of, never a parent or a sibling.
- Every change is planned (files and configuration keys are listed), confirmed, backed up, applied through sibling
  temporary paths and renames, verified, and recorded. Configuration files (JSON, JSONC, TOML) are edited with
  format-preserving editors and written atomically; a file that does not parse is left alone.
- Backups live in `data/backups` and are kept for 30 days by default.

**Repositories and packages**

- Repository URLs are validated (HTTPS Git hosts or GitHub `owner/repo`; no credentials in URLs, no other schemes).
  Local paths are refused unless `GINHUB_ALLOW_LOCAL_SOURCES` is set, which is meant for tests.
- Git runs without system or global configuration (so no credential helpers), with hooks disabled, symlinks checked out
  as plain files, terminal prompts off, the `ext` protocol refused, into GinHub's own cache and with a timeout. Nothing from the repository is executed: no install scripts, no hooks, no commands from READMEs.
- When a package needs a command (marketplace plugins, npm plugins), GinHub shows the command and its purpose. Plugins
  that run code inside a tool require an explicit acknowledgement before installation.

**Official tool commands**

- GinHub can run exactly four commands, built from a fixed list and never from text: `claude update`, `codex update`,
  `opencode upgrade [<version>]` and `claude plugin update <name@marketplace> --scope user|project|local --json`,
  optionally with `--accept-command <sha256>`. Plugin and marketplace names must match `[A-Za-z0-9._-]`, project
  folders must be absolute without `..`, the version must be a release number (`1.19.6`, `2.0.0-beta.1`) and the hash
  must be 64 hexadecimal characters.
- Each run follows a plan you confirmed (the exact command is shown first). Programs are started directly, without a
  shell, with stdin closed, a timeout, and without GinHub's own environment variables (so the access token and the
  GitHub token are not passed on). The output is stored in the operation history.
- GinHub never passes `--yes`. When a Claude Code marketplace declares a command of its own, Claude Code refuses the
  update; GinHub shows that command and only repeats the update with `--accept-command` and the hash Claude Code
  reported, after you approve it. If the command changes, the hash no longer matches and Claude Code refuses again.
- `GINHUB_HOST_COMMANDS=false` turns this off; GinHub then only shows commands.

**Host agent** (optional; needed only when GinHub runs in Docker)

- The same binary, started with `ginhub host-agent` as a user service. It refuses to run as root.
- It reads requests from `data/host-agent/requests/`, a folder with mode `0700`. It ignores files that are not regular
  files owned by its own user, requests older than two minutes, and anything that does not parse as one of the four
  commands; every request is validated again with the same rules as above. It runs one command at a time.
- It opens no network port. Whoever can write to GinHub's data folder as your user can ask it to run those four
  commands, which is no more than that user can already do.
- It also writes `data/host-probe.json` with the `--version` output of each CLI.
- A command interrupted by a stop of the agent is reported as failed and never re-run.
- Packages are copied without symlinks and without `.git`. Secrets found in tool configuration (tokens, API keys) are
  redacted before being stored or displayed.

**Web Push**

- The VAPID private key is generated on first start, stored in `data/vapid_private_key.pem` with mode `0600`, and never
  served; only the public key is exposed.
- Subscription endpoints must use HTTPS and belong to a known push service (Google, Mozilla, Apple, Microsoft); other
  hosts are refused unless `GINHUB_PUSH_ALLOW_ANY_HOST` is set. IP addresses and `localhost` are always refused.
- Payloads are encrypted end to end (RFC 8291); the push service cannot read them. They carry only the notification's
  id, title, body, priority, a grouping tag and an in-app link.
- Subscriptions reported as expired are disabled; notifications are stored before any delivery attempt, so a failed
  push loses nothing.

**Container**

- Runs as your UID/GID, with all capabilities dropped, `no-new-privileges`, a read-only root filesystem and `/tmp` as
  tmpfs. No privileged mode, no Docker socket.
- Only the folders listed in `docker-compose.override.yml` are visible. Note that a tool folder may also contain that
  tool's own credentials (for example `~/.codex/auth.json`); GinHub does not read them, but the container can see them.
- The container cannot start programs on your computer. Tool updates from Docker go through the host agent described
  above, only if you install it.

## Hardening tips

- Keep the default `127.0.0.1` binding. If you need other devices, follow "Access from other devices" in the README:
  HTTPS reverse proxy, `GINHUB_ALLOWED_HOSTS` and `GINHUB_ACCESS_TOKEN`.
- Authorize the narrowest project roots that work for you.
- Review the plan before confirming installations from repositories you do not know.
