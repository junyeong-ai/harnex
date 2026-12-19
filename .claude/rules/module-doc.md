---
paths:
  - "crates/harness-core/src/**/mod.rs"
  - ".claude/rules/*.md"
governs:
  concept: the module doc contract
  live_truth:
    - crates/harness-core/src/ask
    - crates/harness-core/src/audit
    - crates/harness-core/src/config
    - crates/harness-core/src/context
    - crates/harness-core/src/evidence
    - crates/harness-core/src/guard
    - crates/harness-core/src/lifecycle
    - crates/harness-core/src/policy
    - crates/harness-core/src/session
    - crates/harness-core/src/telemetry
    - crates/harness-core/src/validate
---

# Module documentation

A `mod.rs` doc opens with what the module is for in one sentence, then how its
types divide the work, then `## What this module refuses to do`, which is the
part that stops a later change from widening it.

A module's doc argues its behaviour. A rule in `.claude/rules/` holds only what
crosses files and what no compiler or test forces. Neither restates the other.
