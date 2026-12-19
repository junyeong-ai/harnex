---
name: harnex
description: Generates and maintains project-fit, project-native Claude Code harness tooling — hooks, settings.json, CLAUDE.md, path-scoped rules — in the target project's own language, from verified spec-correct templates. Use to scaffold a harness in a repo that has none of harnex's, keeping the instructions it already has, extend one with a closed-verb additive change, retire an element on the evidence and the operator's decision, audit an existing harness for spec drift, or regenerate the managed regions against the current Claude Code spec.
disable-model-invocation: true
argument-hint: "scaffold | extend <verb> <args> | retire <verb> <args> | audit | regenerate"
---

# harnex

Engineer a Claude Code harness that fits THIS project, in ITS language. The
knowledge lives in `reference/`, the safety-critical pieces in `templates/`;
this skill composes them — it never free-generates a hook or a permission rule.

## Dispatch

Read the active mode's procedure and no other mode's. It opens with the
references it needs, and of [spec-facts.md](reference/spec-facts.md) the
sections it needs: read those, each a `## ` heading there, rather than the
whole page.

| Mode | For | Procedure |
|---|---|---|
| `scaffold` | a repo with no `harness.toml`, its own instructions kept | [scaffold.md](reference/scaffold.md) |
| `extend <verb>` | one addition, from the menu below | the verb's section of [extend.md](reference/extend.md) |
| `audit` | a gap report that writes nothing | [audit.md](reference/audit.md) |
| `regenerate` | the managed regions, against the current templates | [regenerate.md](reference/regenerate.md) |
| `retire <verb>` | a removal the operator decides on evidence | [retire.md](reference/retire.md) |

The skill directory is `${CLAUDE_SKILL_DIR}`: the references write it as
`<skill-dir>`, and name every template below it as `templates/…`. Generated
files are written to the project root, `${CLAUDE_PROJECT_DIR}`.

Measuring how the operator instructs Claude Code is `/harnex:measure`, a
command outside this skill. What it finds recurring it reports as candidates
for the governance rule's promotion gate, each ready for an `extend` the
operator decides on.

## Invariants (every mode)

1. **Compose templates; never free-generate safety-critical code.** Hook
   control flow, permission rules, and timeouts come from `templates/`. The LLM
   only selects the language profiles and fills declared parameters.
2. **Enforced over advisory.** Must-happen → hook or `permissions.deny`.
   Guidance → short path-scoped rules. Workflow → a skill. (enforced-vs-advisory)
3. **Specific-but-minimal, never crude heuristics.** Apply keep-soften-cut:
   emit the KEEP set, ship SOFTEN as opt-in with an escape hatch, emit nothing
   from CUT. No natural-language pattern-matching in a blocking tier.
4. **Spec-correct.** Every generated artifact obeys spec-facts. Specifics:
   - Hook `timeout` is in **seconds** (never milliseconds).
   - Stop/SubagentStop wrappers **exit 0** (exit 2 forces continuation).
   - Hook MCP matchers: `mcp__server__tool` or `mcp__server__.*` — bare
     `mcp__server` matches NOTHING (that form is permission-rule syntax only).
   - Permission wildcards: `Bash(cmd *)` with space-then-`*`.
   - Evaluation order: `deny > ask > allow`, first-match-wins.
   - Never emit a key `.claude/settings.json` does not take effect from.
   - A hook event spec-facts gives a minimum Claude Code version is reported
     with that version whenever it is written: an earlier version warns at
     the start of each interactive terminal session.
   When in doubt, re-read the live doc — freezing the spec is the failure.
5. **Every language present, and a floor without one.** Detect from
   lockfile+manifest and match *every* row whose signal is there — the answer
   is a set, and the language tier is emitted once per member. Never
   cross-wire (biome for TS, ruff for Python, rustfmt for Rust), and never
   resolve two present stacks by row order: that is the wrong-profile failure
   with extra steps. When no supported stack matches, emit the manifest's
   **foundation tier** — every artifact it marks language-agnostic, read from
   the manifest rather than from a list here — and report exactly which
   language-tier artifacts are unavailable and why. What is forbidden is a
   *wrong* profile,
   not an absent one: guessing a formatter is the meta-failure, while
   withholding a floor the stack never needed a profile for helps nobody.
   Never emit `node -e` / `python3 -c` into permissions. Never grant built-in
   read-only commands (`ls`, `grep`, `cat`, read-only `git`) — they never
   prompt, so an allow is a no-op; grant only commands that actually prompt.
6. **Managed-region contract.** A generated artifact is partitioned into
   harnex-managed regions (delimited by
   `<!-- harnex-managed:start <slug> --> ... <!-- harnex-managed:end <slug> -->`)
   and project-authored regions (everything else). `regenerate` only touches
   the managed regions; `extend` only adds new regions in the incumbent
   idiom; an audit flags edits inside managed regions for operator review.
   For `.claude/settings.json` (JSON, no comments), ownership is **item-level
   within** `permissions` and `hooks`, NOT whole-key: harnex owns only the
   entries it generated — the baseline + `workspace` + `<lang>-dev` permission
   rules and the base hook entries, each identified by its template shape
   (event + matcher + runner script). Read those shapes from
   `templates/common/hooks.json` and `templates/{lang}/hooks.format.json`
   rather than from a copy here: a matcher restated in prose is the one that
   goes stale, and a stale one makes regenerate read harnex's own entry as
   project-owned and write a second beside it. Entries an operator added via `extend`, and any incumbent
   hand-rolled entries, are project-owned and survive regenerate. Every other
   top-level key is project-owned.
7. **The project's pin starts at the templates' release.** Every template is
   written against the oracle release `templates/common/harness.toml` pins —
   the lower bound of its `[meta] harnex_version` — while the binary that reads
   a project's harness is any release the project's own pin admits, and an
   older one reads a newer template otherwise without saying so. Before
   writing any template into a project whose `harness.toml` exists, read its
   `[meta] harnex_version`; when its lower bound is below that release, write
   nothing, and report moving the pin, with that release's notes, as the step
   that comes first. A scaffold writing `harness.toml` fresh writes the
   templates' pin.

## Mode: extend (additive — closed verb menu)

Free-form additive generation invites free-form free-generation. The verbs
below are the closed set; refuse any other request and ask the operator to
re-phrase using one of them.

- **`extend hook <event-name>`** — wire a hook for one event, its verifier body
  the operator's.
- **`extend rule <slug> <paths-glob>`** — derive a path-scoped rule from what
  the code under the glob already enforces.
- **`extend skill <name>`** — a spec-correct domain skill for the operator to
  fill.
- **`extend permission deny <pattern>`**, **`extend permission ask <pattern>`**,
  **`extend permission allow <pattern>`** — one permission rule.
- **`extend language <lang>`** — run in the harnex repository, not an
  adopter's: a language profile ships with harnex. It adds the `{lang}`
  templates the language tier of `scaffold.toml` names and the matching
  `<lang>-dev` profile in the oracle's `profiles.rs`; `scaffold_manifest` and
  `policy_template_sync` fail until both sides exist.
- **`extend pattern <name>`** — a proven engineering pattern, customized to
  the project. [patterns.md](reference/patterns.md) lists what is on offer.

## Verify before finishing

Generated shell hooks pass `bash -n`; generated JSON parses; and the result
passes `harnex check`, `harnex validate settings` and
`harnex audit --plugin-root ${CLAUDE_SKILL_DIR}`. State what was emitted and
what the operator must run.
