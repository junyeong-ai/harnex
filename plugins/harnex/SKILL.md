---
name: harnex
description: Generates and maintains a project's own Claude Code harness — hooks, settings.json, CLAUDE.md, path-scoped rules and harness.toml — from verified templates. Use to scaffold one in a repo that has no harness.toml, extend it by one element, retire an element on the operator's decision, audit a harness against its templates, or bring its generated parts up to them.
disable-model-invocation: true
argument-hint: "scaffold | extend <verb> <args> | retire <verb> <args> | audit | regenerate"
---

# harnex

## Dispatch

Read the procedure of the mode at hand and no other, and of each reference only
the sections that procedure names.

| Mode | For | Procedure |
|---|---|---|
| `scaffold` | a repo with no `harness.toml`, its own instructions kept | [scaffold.md](reference/scaffold.md) |
| `extend <verb>` | one addition, from the menu below | the verb's section of [extend.md](reference/extend.md) |
| `audit` | a gap report that writes nothing | [audit.md](reference/audit.md) |
| `regenerate` | harnex's own parts, against the current templates, and what a later release added | [regenerate.md](reference/regenerate.md) |
| `retire <verb>` | a removal the operator decides on evidence | [retire.md](reference/retire.md) |

The references write the skill directory, `${CLAUDE_SKILL_DIR}`, as
`<skill-dir>`, and `templates/…` is below it. Write generated files under
`${CLAUDE_PROJECT_DIR}`.

## Invariants (every mode)

1. **Take every hook, permission rule and timeout from `templates/`.** One
   written from memory parses, validates and may never fire. Fill only what a
   template leaves open.
2. **What the project already has is the project's.** Never overwrite a file,
   drop a settings entry or edit an instruction because it conflicts with a
   template. Report both sides, and let the operator settle it.
3. **Never change git configuration or install a program.** Give the operator
   the command to run.
4. **Report the Claude Code version a hook event needs when you write one.**
   `PreSkillShellCommand`, which the templates wire, needs 2.1.332: an earlier
   version runs a skill's injected commands unchecked and warns at the start of
   each interactive session.
5. **Compare pins before writing into a project that has a `harness.toml`.**
   The templates are written for the release that
   `templates/common/harness.toml` pins. When the lower bound of the project's
   `[meta] harnex_version` is below it, write nothing and report raising that
   bound as the step that comes first: an older binary reads a newer template
   differently and does not say so.
6. **harnex owns only what it generated.** In a Markdown file that is the text
   between `<!-- harnex-managed:start <slug> -->` and
   `<!-- harnex-managed:end <slug> -->`. In `.claude/settings.json` it is the
   hook entries whose event, matcher and script match
   `templates/common/hooks.json` or a `templates/<lang>/hooks.format.json`, and
   the rules the `permissions.*.json` templates list. Everything else, an entry
   `extend` added included, is the project's. Compare with the templates
   themselves, because an entry judged from memory is written again beside
   itself.

## Mode: extend

The menu is closed. For any other addition, write nothing and name the verb
that comes closest.

- **`extend hook <event-name>`** — a hook that runs the operator's check.
- **`extend rule <slug> <paths-glob>`** — a path-scoped rule derived from what
  the code under the glob already enforces.
- **`extend skill <name>`** — a skill skeleton for the operator to fill.
- **`extend permission deny|ask|allow <pattern>`** — one permission rule.
- **`extend pattern <name>`** — a proven pattern from
  [patterns.md](reference/patterns.md), fitted to the project.

## The harnex binary

After writing, run `harnex check` and
`harnex audit --plugin-root ${CLAUDE_SKILL_DIR}`, and report every finding you
leave open.

Probe the binary with `harnex --version`, the form the harness grants. A probe
the permission layer refused did not run: report that, and never an absent
binary. When the binary is absent, say that nothing was verified and give the
operator its installer,
`curl -fsSL https://github.com/junyeong-ai/harnex/raw/main/scripts/install.sh | bash -s -- --version <tag>`,
where `<tag>` is the newest release `[meta] harnex_version` admits, in three
parts: `>=0.35` starts at `v0.35.0`.
