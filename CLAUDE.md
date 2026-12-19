# harnex

Harness engineering for Claude Code projects. Two surfaces: the **harnex
plugin** (a skill that generates project-native harness tooling) and the
**`harnex` binary** (the Pure-Rust, deterministic oracle the
plugin's templates are verified against).

- `plugins/harnex/` is the plugin, consumed by the projects that install it and
  not by this repository's own sessions; `.claude-plugin/marketplace.json` is the
  marketplace it is installed from. `plugin.json` omits `version`, so the commit
  SHA drives updates.
- `crates/harness-core` holds every piece of the binary's logic and its
  `CLAUDE.md` the owners a change reuses; `crates/harness-cli` is the clap
  wrapper.
- `scripts/install.sh` installs the oracle — the released binary first, source
  where no release fits the platform or on request. The plugin never does, and
  reports it missing instead. `.github/workflows/release.yml` builds every asset
  that installer downloads; `release_install_sync` holds the two to one set of
  targets and one asset name.
- `.claude/skills/release/SKILL.md` is the milestone procedure — converged
  review, the version decision, and the chain out to a proven release — and only
  the person starts it.
- `schemas/harness.schema.json` is generated: `harnex export schema config
  --raw` writes it.
- `.github/workflows/ci.yml` holds the gates a change passes, and what a local
  run answers to. Tests run under `cargo nextest`, which ends a test past the
  bound in `.config/nextest.toml` and, on SIGINT or SIGTERM, the tests it
  started; `cargo test` does neither, so a hung test it started keeps running
  when the runner alone is killed.

There is no `docs/` directory: `README.md` is the only surface written for a
person, and everything else here is read by Claude.
