# Tool adapters — research notes and support matrix

This document records **what GinHub knows about each AI tool, where that
knowledge comes from, and what GinHub does (and refuses to do) with it**.
Every adapter in `backend/src/adapters/` follows these notes. When a tool
changes its layout, update this file first, then the adapter, then its tests.

Research date: 2026-12. Versions observed while writing the adapters:
Claude Code 2.1.x, Codex CLI 0.163, OpenCode 1.19, Antigravity IDE 1.23 /
`agy` CLI 1.5.

Legend for the "mechanism" columns:

| Mechanism | Meaning |
|---|---|
| **Hub** | GinHub performs the operation itself with controlled file operations (backup, atomic writes, verification). |
| **Command** | The operation belongs to the tool's own CLI or UI. GinHub shows the exact official command and why; it never runs it (the container has no access to host binaries). After you run it, a rescan picks up the change. |
| **Unsupported** | No documented mechanism exists. GinHub says so instead of improvising. |

---

## Claude Code

Sources: <https://code.claude.com/docs/en/skills>,
<https://code.claude.com/docs/en/plugins-reference>,
<https://code.claude.com/docs/en/plugins/loading>,
<https://code.claude.com/docs/en/discover-plugins>,
<https://code.claude.com/docs/en/settings>,
<https://code.claude.com/docs/en/plugin-marketplaces>.

### Skills

| Location | Scope | Notes |
|---|---|---|
| `~/.claude/skills/<name>/SKILL.md` | global (personal) | |
| `<project>/.claude/skills/<name>/SKILL.md` | local (project) | Loaded from the start directory and each parent up to the repo root. |
| `~/.claude/skills/synced/` | global, read-only | Reserved for skills synced from claude.ai. GinHub lists them but never modifies them. |
| `<plugin>/skills/<name>/SKILL.md` | via plugin | Shown as part of the plugin. |

`SKILL.md` = YAML frontmatter (`name`, `description`, plus optional
`when_to_use`, `argument-hint`, `disable-model-invocation`, `user-invocable`,
`allowed-tools`, `disallowed-tools`, `model`, `effort`, `context`, `agent`,
`hooks`, `paths`, `shell`, `metadata`, `license`, `compatibility`) followed by
Markdown.

**Enable / disable** — `skillOverrides` setting, keyed by skill name, values
`"on"`, `"name-only"`, `"user-invocable-only"`, `"off"`. Does not apply to
plugin skills. GinHub writes `"off"` (disable) or removes the key (enable) in
`~/.claude/settings.json` for personal skills and in
`<project>/.claude/settings.local.json` for project skills (the same file the
`/skills` menu writes).

### Plugins

* Manifest: `.claude-plugin/plugin.json` (`name` required; `version`,
  `description`, `author`, `homepage`, `repository`, `license`, `keywords`…).
* Installed copies: `~/.claude/plugins/cache/<marketplace>/<plugin>/<version>/`.
* Registry: `~/.claude/plugins/installed_plugins.json` (`version: 2`, map of
  `"<plugin>@<marketplace>"` → list of installs with `scope`
  (`user`/`project`/`local`), `projectPath`, `installPath`, `version`,
  `installedAt`, `lastUpdated`, `gitCommitSha`). `installedAt` is treated as a
  **proven** install date.
* Marketplaces: `~/.claude/plugins/known_marketplaces.json` (`source`,
  `installLocation`, `lastUpdated`, `autoUpdate`).
* Enabled state: `enabledPlugins` (`"<plugin>@<marketplace>": true|false`) in
  `~/.claude/settings.json` (user), `<project>/.claude/settings.json`
  (project) or `<project>/.claude/settings.local.json` (local).
* Skills-directory plugins: a folder with `.claude-plugin/plugin.json` under
  `~/.claude/skills/` or `<project>/.claude/skills/` loads as
  `<name>@skills-dir` (project ones only after the workspace trust dialog).
* Version resolution: `plugin.json` `version`, else marketplace entry
  `version`, else commit SHA (12 chars) for git sources.

| Operation | Mechanism |
|---|---|
| Discover | Hub (reads the registry files above, read-only) |
| Enable / disable marketplace plugin | **Hub** — edits `enabledPlugins` in the settings file of the install's scope |
| Install / update / uninstall marketplace plugin | **Command** — `claude plugin install|update|uninstall <plugin>@<marketplace> --scope <user|project|local>` (the registry and cache are owned by Claude Code) |
| Install a plugin from a Git URL | **Hub** — copies it as a skills-directory plugin (`~/.claude/skills/<name>/` or `<project>/.claude/skills/<name>/`) |
| Install / update / remove skills | **Hub** |
| Tool update check | npm registry, package `@anthropic-ai/claude-code`; official update command `claude update` |

---

## OpenAI Codex

Sources: <https://developers.openai.com/codex/skills> (now served from
learn.chatgpt.com/docs/build-skills),
<https://developers.openai.com/plugins/build/plugins>,
<https://developers.openai.com/codex/config-reference>.

### Skills

| Location | Scope |
|---|---|
| `<repo>/.agents/skills/<name>/SKILL.md` (from the working directory up to the repo root) | local |
| `~/.agents/skills/<name>/SKILL.md` | global (user) |
| `/etc/codex/skills` | admin (not mounted by default; read-only if mounted) |
| `~/.codex/skills/.system/*` | bundled system skills — listed read-only |

`SKILL.md` requires `name` and `description`. Optional `agents/openai.yaml`
(`interface.*`, `policy.allow_implicit_invocation`, `dependencies.tools`).

**Enable / disable** — Hub, in `~/.codex/config.toml`:

```toml
[[skills.config]]
path = "/absolute/path/to/skill/SKILL.md"
enabled = false
```

The last matching entry wins; Codex must be restarted to apply. GinHub edits
the file with a format-preserving TOML editor.

### Plugins

* Manifest: `plugin.json` at the plugin root (portable format) or
  `.codex-plugin/plugin.json` (compatibility fallback). Components:
  `skills/`, `mcp.json`, `assets/`, hooks.
* Installed copies: `~/.codex/plugins/cache/<marketplace>/<plugin>/<version>/`
  with `.codex-marketplace-install.json` (`source_type`, `source`, `ref_name`,
  `revision`) for git marketplaces.
* Enabled state: `[plugins."<plugin>@<marketplace>"] enabled = true|false`
  in `~/.codex/config.toml` (or a trusted project's `.codex/config.toml`).
* Marketplaces: `[marketplaces.<name>] source_type / source` in
  `config.toml`; marketplace files `.agents/plugins/marketplace.json` or
  `.claude-plugin/marketplace.json`.

| Operation | Mechanism |
|---|---|
| Enable / disable plugin | **Hub** — edits `[plugins."id"].enabled` |
| Install / remove plugin | **Command** — `codex plugin add …` / `codex plugin remove …`, marketplaces via `codex plugin marketplace add|upgrade|remove` |
| Install / update / remove skills | **Hub** |
| Tool update check | npm registry, package `@openai/codex`; official update command `codex update` |

---

## OpenCode

Sources: <https://opencode.ai/docs/skills>, <https://opencode.ai/docs/plugins>,
<https://opencode.ai/docs/config>, <https://opencode.ai/docs/permissions>.

### Skills

OpenCode searches (lowest → highest precedence): built-in skills,
`~/.claude/skills` and project `.claude/skills`, `~/.agents/skills` and
project `.agents/skills`, `~/.config/opencode/skills`, project
`.opencode/skills`, and extra `skills` entries from config. A source can hold
`<name>/SKILL.md` or a root-level `<name>.md`.

Because OpenCode also reads `.claude/skills` and `.agents/skills`, **one
physical skill folder can be active in several tools at once**. GinHub models
this explicitly: each (tool, path) pair is its own installation, and any
operation on a shared folder lists every tool it affects.

**Enable / disable** — OpenCode controls this with permission rules
(`skill` action with `deny`). The configuration schema accepts both the older
`permission` object and the newer `permissions` array, and which one a given
release honors is not documented per version. GinHub therefore shows the
documented snippet (**Unsupported** for automatic toggling) instead of risking
a silent no-op.

### Plugins

* Local plugins: `.js`/`.ts` files and package directories in
  `~/.config/opencode/plugins/` and `<project>/.opencode/plugins/`.
* npm plugins: `plugin` / `plugins` arrays in `opencode.json(c)`.
* Plugins run code inside OpenCode. GinHub always requires an explicit risk
  acknowledgement before installing one.

| Operation | Mechanism |
|---|---|
| Install / update / remove local plugin files | **Hub** |
| npm plugins | **Command** — `opencode plugin <module>` |
| Enable / disable | **Unsupported** (no documented per-plugin switch for local files in the installed release line) |
| Tool update check | npm registry, package `opencode-ai`; official update command `opencode upgrade` |

---

## Antigravity

Sources: the documentation bundled with the Antigravity CLI
(`~/.gemini/antigravity-cli/builtin/skills/agy-customizations/` and
`…/builtin/skills/plugin/SKILL.md`).

### Locations

| Location | Scope |
|---|---|
| `~/.gemini/config/skills/<name>/SKILL.md` | global |
| `~/.gemini/config/plugins/<dir>/plugin.json` | global |
| `<project>/.agents/` (also `.agent/`, `_agents/`, `_agent/`) `skills/` and `plugins/` | local |
| `~/.gemini/antigravity-cli/builtin/{skills,plugins}` | bundled — listed read-only, cannot be uninstalled |

Plugins are directories with `plugin.json` (JSONC; `name`, `description`,
`version`, `author`, `homepage`, `repository`, `disabled`…) and optional
`skills/`, `rules/AGENTS.md`, `mcp_config.json`, `hooks.json`.

**Enabled state** lives in `~/.gemini/config/config.json` under
`plugins.<dir>.enabled`. That file is written atomically by the Antigravity
language server and also holds permission grants; Antigravity's own
documentation says not to hand-edit it. GinHub reads it, and toggling is a
**Command**: `agy plugin enable <dir>` / `agy plugin disable <dir>`.

| Operation | Mechanism |
|---|---|
| Install / update / remove skills | **Hub** |
| Install / update / remove plugin folders | **Hub** (`agy plugin install|uninstall` also available) |
| Enable / disable plugin | **Command** (`agy plugin enable|disable <dir>`) |
| Enable / disable skill | **Unsupported** |
| Tool update check | Linux RPM repository metadata configured by the official installer (`antigravity` package); `agy update` for the CLI |

---

## Tool version detection inside Docker

The container cannot execute host binaries. GinHub detects versions with:

1. **Files** it can read through the mounts (e.g. Claude Code's
   `~/.local/share/claude/versions/`, Antigravity's `product.json`).
2. **The host probe** (`scripts/host-probe.sh`): an optional, read-only script
   you run on the host that records `--version` output of each CLI into
   `data/host-probe.json`. Nothing else is collected.

When neither source is available the version is shown as *unknown*.
