---
paths:
  - "crates/harness-core/src/spec.rs"
  - "crates/harness-core/src/validate/agents.rs"
  - "crates/harness-core/src/validate/output_styles.rs"
  - "crates/harness-core/src/validate/settings.rs"
  - "crates/harness-core/src/validate/skills.rs"
  - "crates/harness-core/src/policy/rule.rs"
  - "crates/harness-core/src/always_loaded.rs"
  - "crates/harness-core/src/guard/floor/sandbox.rs"
  - "crates/harness-core/tests/spec_facts_sync.rs"
  - "plugins/harnex/reference/spec-facts.md"
governs:
  concept: measurement stamps for the Claude Code vocabularies
  live_truth:
    - crates/harness-core/src/spec.rs
---

# spec — measurement stamps for the Claude Code vocabularies

Every `KNOWN_*` set mirrors a surface of the Claude Code spec, and `spec.rs`
stamps each surface with the date its page was read and a digest of the sets.
`spec_stamps_match_live_vocabularies` fails when a set moves and its digest does
not.

Each module that mirrors a vocabulary declares its own sets in one `SPEC_SETS`
beside its constants. Nothing fails when a new constant is left out of that
list, so adding it there is the author's act.

Mirror only what the page lists: a set read from a build's code cannot be
re-read once the CLI ships none readable, so where the page is silent the
module takes the reading that errs the safe way for its check — the budget
counts every reading of an import, the floor credits only the protection the
page names — and its doc says so.

## Adding or changing a vocabulary

1. Re-read the surface's `doc` page against the live documentation.
2. Edit the constant.
3. Set `measured` to today and `digest` to the value the failing test prints.

Steps 1 and 3 are the same act. The test refuses to pass until `digest` moves
and checks nothing else: moving `measured` with it is the author's act, and
moving either without step 1 is the one failure no mechanism here can catch.

A stamp records when a surface was read and the commit records the build, so
comments and docs carry neither — a version stays only where it marks a
runtime boundary a reader must handle — and a re-read edits no prose.

An old stamp stops a release and nothing else: the release chain
(`.claude/skills/release/SKILL.md` §3) and the release workflow's `spec-stamps`
job, which every build needs, run the ignored
`spec::tests::every_stamp_is_inside_the_window_today` by name.
