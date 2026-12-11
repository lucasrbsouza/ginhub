# Contributing to GinHub

Thanks for helping. GinHub changes files that belong to other tools, so correctness and honesty about what is
supported matter more than feature count. This guide explains how to set up, what is expected from a change, and how
to add support for a tool.

## Ground rules

- **Never guess.** Paths, commands, configuration keys and behaviors of a tool must come from its official
  documentation or from the files it writes, cited in [docs/ADAPTERS.md](docs/ADAPTERS.md). If something is not
  documented, model it as *Unsupported* or *Command* instead of improvising.
- **Never execute repository content.** Installation is a controlled file copy. Commands are shown, not run.
- **Never invent metadata.** Unknown dates, versions and origins stay unknown; estimates are labelled as estimates.
- **Plan, confirm, back up, verify.** Every change to user files goes through a plan the user confirms, a backup and a
  verification step, and is recorded as an operation that can be rolled back.
- Be welcoming and follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Setup

Requirements: Rust (stable, edition 2024), Node.js 22, Git, and Docker for the container build.

```bash
# backend: http://127.0.0.1:8484, data in backend/data
cd backend
GINHUB_DATA_DIR=./data cargo run

# frontend: http://localhost:5173 with hot reload, /api proxied to the backend
cd frontend
npm ci
npm run dev
```

The backend reads your real `~/.claude`, `~/.codex`… by default. To work against a sandbox, point
`GINHUB_HOST_HOME` at a test folder and `GINHUB_PROJECT_ROOTS` at a folder of sample projects. `GINHUB_WORKER=0`
disables background jobs (no network), `GINHUB_ALLOW_LOCAL_SOURCES=1` lets you install from `file://` repositories.

## Checks

Run these before opening a pull request; CI runs the same ones.

```bash
cd backend
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

cd ../frontend
npm run format:check
npm run check          # svelte-check + TypeScript, warnings fail
npm test               # vitest
npm run build
npx playwright install chromium
npx playwright test    # end-to-end against the real backend and a throw-away home folder
```

The Playwright suite needs the debug backend binary (`cargo build` in `backend`), or set `GINHUB_BIN`.

## What a good change looks like

- Small and focused, with a clear description of the problem and of how you verified the fix.
- Tests: backend logic in unit tests next to the code, API flows in `backend/tests/`, frontend logic in
  `frontend/tests/`, user-visible behavior in `frontend/e2e/`.
- Every user-visible string goes through the i18n dictionaries in both `pt-BR.json` and `en-US.json`
  (`frontend/src/lib/i18n/locales/`). The test suite fails on missing or mismatched keys. Text produced by the backend
  in English and shown in the UI has a Portuguese entry in `server.pt-BR.json`.
- UI changes work in light and dark themes, at phone and desktop widths, with the keyboard, and pass the axe checks.
  Use the design-system components in `frontend/src/lib/ds` and the tokens in `frontend/src/styles/tokens.css` instead
  of new colors or sizes.
- Database changes are new migration files in `backend/migrations/`; never edit a migration that was released.
- Update the documentation (README, docs/) when behavior changes, and add a line to `CHANGELOG.md` under
  *Unreleased*.

## Adding or changing a tool adapter

1. Research the tool: where it stores skills and plugins (global and per project), the manifest formats, how it
   enables or disables them, how it installs, updates and removes them, and where to read its version. Use official
   documentation; record the sources and the date in `docs/ADAPTERS.md`.
2. Implement the `ToolAdapter` trait in `backend/src/adapters/<tool>.rs` and register it in
   `backend/src/adapters/mod.rs`. Discovery must be read-only. For each operation return the right mechanism:
   `Hub` (GinHub does it with file operations), `Command` (show the official command), or `Unsupported` (explain why).
3. Add the tool's folders to `Config::tool_roots` only if GinHub must write there, and to `scripts/setup.sh`.
4. Add unit tests with a fixture home folder: discovery, scopes, status, and every operation's plan.
5. Add the tool to the frontend (`TOOL_IDS`, names and capability notes in both dictionaries) and to the compatibility
   rules if the formats differ.

## Commit messages

Use the imperative mood and explain why when it is not obvious, for example
`Detect pinned tags newer than the installed one`. Conventional prefixes (`feat:`, `fix:`, `docs:`) are welcome but not
required.

## Reporting bugs and proposing features

Use the issue templates. For security problems, follow [SECURITY.md](SECURITY.md) instead of opening an issue.

## License

By contributing you agree that your contributions are licensed under the [MIT License](LICENSE).
