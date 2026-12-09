---
paths:
  - "crates/harness-core/src/spec.rs"
  - "crates/harness-core/src/validate/**"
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

Every `KNOWN_*` set mirrors a surface of the Claude Code spec. The tests that
guard them compare each set to the plugin's reference doc — a closed loop,
because both sides are ours. `SpecSurface` closes it against the calendar:
each surface records the date its vocabulary was read from its page and a
digest of what was read.

The digest is what makes the date honest. `spec_stamps_match_live_vocabularies`
holds `digest` equal to the live constants, so editing a set without
re-reading the page fails the build — a stamp can never describe a vocabulary
it no longer covers.

Each module that mirrors a vocabulary declares its own sets in one `SPEC_SETS`
beside its constants, and the digest covers label-plus-values per set — so a
value moving between two sets, or a set being renamed, moves the digest.
Mirror only what the page lists: a set read from a build's code cannot be
re-read once the CLI ships none readable, so where the page is silent the
module takes the reading that errs the safe way for its check — the budget
counts every reading of an import, the floor credits only the protection the
page names — and its doc says so.

That a *new* constant reaches that list is **discipline-held**, and the reason
is a trade rather than an absence of options. Scanning this crate's source is
forbidden by `keep-soften-cut`, and `DANGEROUS_ALLOW_BASES` is a live instance
of the false positive such a scan would produce. Deriving each constant from
its `SPEC_SETS` row does work and costs nothing at runtime — but it puts every
vocabulary one hop from its values, and reading these constants against a
documentation page is the whole activity they exist for. Taxing that to defend
a registration row is the wrong way round, and an author can still declare a
bare constant regardless. The declaration therefore buys visibility, not
enforcement.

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

## Where staleness surfaces

At release time, never at command time.
`spec::tests::every_stamp_is_inside_the_window_today` fails when a stamp is
older than `MAX_AGE_DAYS`; it is `#[ignore]`d, so no ordinary run fails by the
date alone, and the release chain (`.claude/skills/release/SKILL.md` §3) and
the release workflow's `spec-stamps` job, which every build needs, run it by
name. An envelope carries no staleness: it is a property of this binary rather
than of the project a command was pointed at, and no one reading an envelope
can re-read a page.

## Refusals

No fetching (Article I keeps the network out of command time — a scheduled job
may fetch and open a pull request), and no re-deriving a set by parsing a
rendered page: extraction from prose has a false-positive floor, and a wrong
auto-update is worse than a stale one that says so.

`digest` is a hand-rolled FNV-1a because the value is committed to source.
`DefaultHasher` is explicitly unstable across releases, so a toolchain bump
would rewrite every stamp and the guard would read as drift.
