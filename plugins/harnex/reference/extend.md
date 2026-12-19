# Extend — what each verb writes

- [Every verb](#every-verb)
- [extend hook](#extend-hook)
- [extend rule](#extend-rule)
- [extend skill](#extend-skill)
- [extend permission](#extend-permission)
- [extend pattern](#extend-pattern)

[file: SKILL.md § Mode: extend (additive — closed verb menu)] is the menu. Read
the section of the verb at hand; each names the references it needs.

## Every verb

Before writing, read the artifacts of the same kind the project already has —
the hook entries in `.claude/settings.json`, a neighbouring rule, an existing
skill — and match their runner pattern, frontmatter and gate order. Never
overwrite a `settings.json` top-level key outside the verb's scope.

## extend hook

Read [enforced-vs-advisory.md](enforced-vs-advisory.md), § Hooks of
[spec-facts.md](spec-facts.md), and the *Verifier forms to write* row of
[language-matrix.md](language-matrix.md).

`<event-name>` must be one of spec-facts' hook events. The runner selection is
safety-critical and
template-driven: `Stop` and `SubagentStop` dispatch through
`_stop_runner.sh` (forces exit 0 — for these events exit 2 specifically
prevents the stop and forces continuation, the re-stop loop; other non-zero
codes are non-blocking errors). Every other event — including `StopFailure`,
whose exit 2 is genuinely ignored — dispatches through `_runner.sh`
(propagates exit code). The verifier script's BODY is
project-specific check logic the operator authors — that is not free-
generated safety-critical control flow, which lives entirely in the two
runner templates. A PreToolUse check on `Edit|Write|MultiEdit` starts from
`templates/common/hook-template.sh`, which reads stdin once and states the exit
contract. Add the event entry to `.claude/settings.json` `hooks` —
project-owned, per invariant 6 — with the correct runner per the rule above;
for a PreToolUse/PermissionRequest matcher targeting MCP, use
`mcp__server__tool` / `mcp__server__.*`, never bare `mcp__server`.

## extend rule

Read [keep-soften-cut.md](keep-soften-cut.md), exploration.md
§ The enforcer sweep, and the two `paths:` bullets of
[spec-facts.md](spec-facts.md) § Memory.

Derive a path-scoped rule at
`.claude/rules/<slug>.md` from `templates/common/rule-template.md`, filling it
from what the code under `<paths-glob>` **already enforces**. A skeleton handed
to the operator is the blank page this skill exists to avoid, and a rule
written from the model's priors is worse — it states confident things about a
codebase nobody checked.

Read four sources under the glob, in this order:

1. **Enforcers that already run over these paths** — CI steps, task-runner
   targets, pre-commit entries, `.claude/settings.json` hook verifiers,
   project lint scripts.
2. **Structural invariants in the code** — a closed enum or registry with an
   exhaustive match, an allowlist, a base type every member implements, a
   single validation boundary, a custom error hierarchy.
3. **Tests that assert structure rather than behavior** — one that enumerates
   members, holds two representations in sync, or pins a naming shape. A
   test is an invariant someone already decided was worth guarding.
4. **What the formatter, linter and type checker already cover** — to
   *exclude*. The governance rubric rejects a rule that restates them.

Then one hard rule: **an invariant with no enforcer in the tree does not
become a rule.** It goes to the operator in your report, for the body of the
commit that lands this change, where a lesson seen once waits for a second
sighting.
This is what keeps derivation from becoming invention, and it is not a
matter of judgment — no enforcer, no bullet.

Every bullet names its enforcer as a marked claim — a `file:` marker holding
the path, and an anchor inside it where the owner is narrower than the file:
a line, or a heading where the owner is a document. `rule-template.md`
carries the grammar; write it from there rather than from memory, so the
evidence check resolves it and a rename fails the gate instead of leaving a
rule that points nowhere. Report the invariants you left without a bullet as
well as what you wrote; they are usually the more interesting half.

## extend skill

Read § Skills of [spec-facts.md](spec-facts.md).

Scaffold a spec-correct domain skill at
`.claude/skills/<name>/SKILL.md` from `templates/common/skill-template.md`.
Frontmatter
is composed correct-by-spec (within the `[validate.skills]` budgets,
`disable-model-invocation: true` so an unfinished or side-effecting skill
never auto-fires); the operator fills the procedure and,
for a knowledge skill Claude should auto-apply or an agent preloads through
`skills:`, removes `disable-model-invocation`. `name` is omitted (defaults to
the directory) so
it cannot drift from the folder. `harnex validate skills` verifies the
result — and the new skill is a first-class promotion/retirement target the
governance loop already recognizes (`.claude/skills/**`).

## extend permission

Read § Settings of [spec-facts.md](spec-facts.md).

Append the pattern to the `deny`, `ask` or `allow` array of `permissions` in
`.claude/settings.json`, as the verb names. It must
follow the spec grammar (`Bash(cmd *)`, `Read(path)`, `Edit(path)`,
`WebFetch(domain:...)`, `Tool(param:value)`, `mcp__server[__tool]`).
`harnex validate settings` rejects a rule no permission check consults, so
the pattern is verified rather than trusted. Refuse an `allow` for a read-only
built-in (`ls`, `grep`, `cat`, read-only `git`): it is a no-op.

## extend pattern

Read the pattern's entry in [patterns.md](patterns.md), exploration.md
§ Phase 1, and of [spec-facts.md](spec-facts.md) the section of each surface
the pattern writes: § Hooks for a settings hook entry, § Skills for a skill,
§ Settings for a permission or sandbox entry.

Install a proven engineering pattern,
**customized to the target project**. The pattern set and each pattern's
files + analysis steps are declared in
`templates/patterns/manifest.toml` (the SSoT; a drift
test keeps it in sync with the directories). Flow:

1. Read the manifest entry + skeleton from `templates/patterns/<name>/`.
2. Explore the project (Phase 1 fingerprint + the entry's `analyze` steps).
3. Customize the skeleton's defaults based on what you observe.
4. Write each `files` entry's `template` to its declared `destination`
   in the project (the manifest owns destinations).

The template provides proven structure + defaults; the LLM replaces
generic defaults with project-specific observations. Every
`<!-- harnex-fill: … -->` marker MUST be replaced — with an observed value,
or an explicit "none observed yet — <default behavior>" note. That token is
the only marker the templates carry and the only one `harnex audit` reads;
a marker may wrap across lines, so search for `harnex-fill` rather than for
a whole one-line comment. Never leave one in a generated file: a placeholder
that ships is the blank-page problem in disguise, and
`audit-fill-marker-unresolved` reports each survivor with the line and what
it asked for.
