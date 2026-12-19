---
paths:
  - "plugins/harnex/**"
  - ".claude-plugin/marketplace.json"
governs:
  concept: the harnex plugin's editing contract
  live_truth:
    - plugins/harnex
---

# plugin — editing the harnex plugin

Everything under `plugins/harnex/` ships to installs, so guidance for editing it
lives here. Paths below are relative to that directory, and a bare `common/` or
`<lang>/` to its `templates/`.

- **Know who a template change reaches.** A `seed` artifact and a pattern's
  files are written once and then belong to the project, so a change to one
  reaches later installs only. `copy` and `managed` ones reach an existing
  harness when its owner acts on `audit`'s drift or runs `regenerate`.
- **Never edit a permission template.** `common/permissions.{deny,allow}.json`
  and `<lang>/permissions.allow.json` are projections of
  `crates/harness-core/src/policy/profiles.rs`; `.claude/rules/policy.md` says
  how to regenerate one.
- **Re-verify `reference/spec-facts.md` against the live Claude Code page before
  rewording a fact in it.** Its closed sets live in `harnex-managed` blocks held
  equal to the Rust constants by `spec_facts_sync`.
- **Keep harnex's part of a generated artifact where invariant 6 of
  [file: plugins/harnex/SKILL.md § Invariants (every mode)] says it is.** A
  region `regenerate` cannot find is one it never refreshes, and nothing
  reports it.
- **Leave `version` out of `.claude-plugin/plugin.json`.** Without it the commit
  SHA drives updates; with it an install stays where that number was last moved.
- **Put a procedure that generates no harness tooling in `commands/`.** Adding a
  `skills/` directory would end single-skill discovery.
- **Cite an envelope field in a code span, and add it to the `CONTRACTS` table
  of `plugin_prose_sync` as `Type.field`,** when a command or an agent comes to
  depend on it. Nothing else notices a document still reading a field that was
  renamed.
- **Ship a pattern's files with concrete defaults, never a blank.** Each
  `harnex-fill` marker stands beside one, because an install that resolves no
  marker has to work.
- **Give a new language its row in `reference/language-matrix.md`.**
  `scaffold_manifest` names every other file a `<lang>-dev` profile needs, and
  not that one.
- **Keep the extend menu closed.** A new verb takes its bullet in `SKILL.md`,
  its section in `reference/extend.md` and a tested template; a free-form one
  invites the model to write a hook or a permission rule from its own priors.
