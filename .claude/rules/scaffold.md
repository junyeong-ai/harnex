---
paths:
  - "plugins/harnex/templates/scaffold.toml"
  - "crates/harness-core/src/scaffold.rs"
  - "crates/harness-core/tests/scaffold_manifest.rs"
  - "crates/harness-core/tests/plugin_scaffold_validates.rs"
  - "crates/harness-core/tests/adopted_scaffold_matches_templates.rs"
governs:
  concept: the composition manifest and its guards
  live_truth:
    - plugins/harnex/templates/scaffold.toml
    - crates/harness-core/src/scaffold.rs
---

# scaffold — the composition manifest

The header of `plugins/harnex/templates/scaffold.toml` owns what each
`content.kind` means, how a fragment unions into its destination and what
happens where a destination is already occupied; `scaffold.rs` owns the types
and what loading refuses. Nothing in Rust names a template or a destination path
(Constitution VII), and no document lists the files a second time.

`scaffold::fragment_landed` is the one answer to whether a `merge` fragment is
present: `ProjectAuditor`'s coverage and the self-dogfood test both read it, and
a second containment rule would be the one that drifts.

## Operability

A scaffold must be runnable, not merely well-formed, so what the generated rules
send their reader to belongs to the foundation tier. `harness.toml` is there
because without it every command those rules name answers CONFIG_NOT_FOUND, the
`workspace` allow floor because without it each of them prompts, and
`harness-curate` because a rule can carry neither `allowed-tools` nor a trigger
that fires when someone sits down to run the sweep.

The fixture reads every policy from the scaffolded `harness.toml`, never from a
literal. A restated policy is one no real project has: the fixture would pass
under settings the scaffold does not ship.

## Adding an artifact

1. Add the `[[artifact]]` block with its `content.kind`. `executable` = written
   0o755.
2. Nothing else changes for a per-language artifact: `{lang}` resolves against
   the `<lang>-dev` members of `PermissionProfile::ALL`.
3. `tests/scaffold_manifest.rs` holds the relations both ways — every named
   template exists for every language, every per-language template is claimed,
   every non-merge destination is claimed once, and the foundation tier wires
   only foundation artifacts.
