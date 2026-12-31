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
happens where a destination is already occupied. Name a template or a
destination path there and nowhere else: not in Rust (Constitution VII), and not
in a document, where a second list drifts.

What the generated rules send their reader to belongs to the foundation tier.
`harness.toml` is there because without it every command those rules name
answers CONFIG_NOT_FOUND, the `workspace` allow floor because without it each of
them prompts, and `harness-upkeep` because a rule can carry neither
`allowed-tools` nor a trigger that fires when the operator asks how the harness
is doing.

A fixture reads every policy from the scaffolded `harness.toml`, never from a
literal. A restated policy is one no real project has, so the fixture would pass
under settings the scaffold does not ship.
