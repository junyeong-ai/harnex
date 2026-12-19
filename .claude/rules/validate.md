---
paths:
  - "crates/harness-core/src/validate/**"
governs:
  concept: the Claude Code surface validators
  live_truth:
    - crates/harness-core/src/validate
---

# validate — Claude Code surface checks

Each validator's module doc lists what it checks and what it refuses to judge;
`.claude/rules/spec.md` owns how a `KNOWN_*` vocabulary changes, and
`.claude/rules/check.md` how a validator is added. What follows holds across
them.

- **Read a block through `validate::frontmatter`**, never by finding the fences
  in a validator: `split` for a file Claude Code loads, which `always_loaded`
  splits with too, and `parse_owned` for a document whose grammar harnex owns.
- **Judge what the always-loaded listing shows by the owner the listing reads**:
  `frontmatter::flag` for whether a skill is hidden,
  `always_loaded::skill_listing_text` for the text it lists and
  `agents::name_is_valid` for an agent's name. A second reading would let the
  validator and the budget disagree about the same file.
- **Read a hook matcher through `settings::exact_matcher_tokens`.** The
  `SessionStart` check and `audit`'s MCP matcher check take their alternatives
  from it, and the second asks only on `TOOL_QUERY_EVENTS`, since elsewhere no
  tool name is what the matcher compares.
- **A caller declares `SkillScope`**; never infer it from a path.
- **A new `path_globs::DefectKind` stands on one of four grounds**: an entry
  whose comma split, brace expansion or trim — documented to happen, not how —
  could read otherwise than its syntax says; a disagreement between gitignore
  matchers, releases of `ignore` and git among them; a spelling that matches
  nothing it says; or an escape or bracket expression the module doc names. Draw
  those two by the grammar that reads them, never by tried contexts, because the
  next context breaks a line drawn by cases: escapes by class, since the regex
  grammar gives meaning only to an escaped letter or digit and `ignore` rewrites
  a few characters before it; brackets as a closed set, since a member's reading
  turns on its neighbours.
