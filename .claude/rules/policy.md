---
paths:
  - "crates/harness-core/src/policy/**"
governs:
  concept: permission rule grammar and profiles
  live_truth:
    - crates/harness-core/src/policy
---

# policy — permission rules, profiles + versions

`profiles.rs` is the one source of permission rules, and the plugin's permission
templates are projections of it held by `policy_template_sync`. After editing a
profile, run `harnex policy permissions generate` under a `harness.toml` that
declares `[policy.permissions] profiles = ["<profile>"]`, one profile at a time,
and copy the array across. This repository's own `harness.toml` declares none.

A profile is named by scope, not by tool:

- `baseline` is the deny floor and `workspace` the allow floor, and neither
  carries a language dependency. A grant that belongs to the floor never goes to
  a language profile, or a stack without one scaffolds with an empty allow list.
- `<lang>-dev` is that ecosystem's mainstream toolchain, not a claim about which
  of it a project uses: an allow for an absent tool never matches, and a missing
  one prompts on every invocation. The project's own gate driver is granted by
  the skill on evidence, never guessed here.
- `<ecosystem>-strict` covers one cloud or tool surface.

Two rules look useful and do nothing, so emit neither: an allow for a built-in
read-only command, whose plain forms already run unprompted, and a
`Bash(cat …)` deny beside a `Read` deny, which already covers
`cat`/`head`/`tail`/`sed`.

Never match on a rule's string. Ask `policy/rule.rs`: `PermissionRule::effect`
for whether a permission check reads the rule at all, and
`PermissionRule::misleading` for whether it reaches other than it reads.
