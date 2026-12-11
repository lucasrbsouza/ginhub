## What and why

<!-- What does this change do, and which problem does it solve? Link the issue if there is one. -->

## How it was verified

<!-- Tests added or run, manual checks (themes, languages, mobile, keyboard), tools used. -->

## Checklist

- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass
- [ ] `npm run format:check`, `npm run check`, `npm test` and `npm run build` pass
- [ ] Playwright tests pass, or this change does not touch the interface
- [ ] New text is in both `pt-BR.json` and `en-US.json`
- [ ] Tool behavior is backed by official documentation, cited in `docs/ADAPTERS.md`
- [ ] No repository content is executed; file changes go through a confirmed plan with a backup
- [ ] Documentation and `CHANGELOG.md` are updated
