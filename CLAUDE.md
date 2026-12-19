# harnex

Harness engineering for Claude Code projects. `plugins/harnex/` is the plugin,
read by the projects that install it and not by this repository's own sessions.
`crates/` is the `harnex` binary, the deterministic oracle the plugin's
templates are verified against.

- Run tests with `cargo nextest run`. It ends a test past the bound in
  `.config/nextest.toml` and, on SIGINT or SIGTERM, the tests it started.
  `cargo test` does neither, so a hung test it started keeps running when the
  runner alone is killed.
- `.github/workflows/ci.yml` holds the gates a change passes.
- `.claude/skills/release/SKILL.md` is how a release is made, and only the
  person starts one.
- `README.md` is the only document written for a person. There is no `docs/`
  directory; everything else here is read by Claude.
