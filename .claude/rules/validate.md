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

- **Read a block through `frontmatter::split`**, never by finding the fences in
  a validator: `always_loaded` splits with it too.
- **Judge what the always-loaded listing shows by the owner the listing reads**:
  `frontmatter::flag` for whether a skill is hidden,
  `always_loaded::skill_listing_text` for the text it lists and
  `agents::name_is_valid` for an agent's name. A second reading would let the
  validator and the budget disagree about the same file.
- **Read a hook matcher through `settings::exact_matcher_tokens`.** The
  `SessionStart` check and `audit`'s MCP matcher and hook wiring checks take
  their alternatives from it, and the MCP one asks only on `TOOL_QUERY_EVENTS`,
  since elsewhere no tool name is what the matcher compares.
- **A caller declares `SkillScope`**; never infer it from a path.
