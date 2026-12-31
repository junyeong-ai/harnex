---
paths:
  - ".claude/rules/**"
  - ".claude/skills/**"
  - ".claude/settings.json"
governs:
  concept: when a harness artifact is added, promoted, or retired
  live_truth:
    - harness.toml
    - .claude/rules
    - .claude/skills
---

# Governance — adding and retiring a harness artifact

The operator decides what becomes a rule, a skill or a hook, and what is
removed. Bring them the evidence, and put the reason they give in the commit
body, in their words. Never write a reason for them.

## Where a lesson goes

Most changes teach none: what the code or a test shows is not a lesson. One that
is goes to the first of these that fits:

1. **A text already states it, and it was missed.** Repair that text: say it
   more plainly, move it to where the mistake is made, or turn it into a check
   and delete it. A second statement would be missed the same way.
2. **It was seen once**, and the damage could be undone. It stays in the body of
   the commit that met it. In `CLAUDE.md`, or in a rule without `paths:`, every
   session would pay for it.
3. **A type, a test or the message of the command that failed decides it
   exactly.** It goes there, where nobody has to have read it.
4. **Anything else** goes where the work that needs it is read: the comment on
   the code it constrains, the step of the skill that directs the work, or a
   path-scoped rule when it holds for every edit of some files. `harnex context
   resolve <paths>` names the instruction files that load with those paths.

Rewrite the text that covers the subject instead of adding beside it, because
two texts on one subject come to disagree, and take out in the same commit what
the new sentence makes needless.

## Promotion gate

A rule or a skill step needs all of these:

1. Without it a session gets something wrong and does not find out in time: the
   code does not show it, and no formatter, linter or type checker reports it as
   the edit is made.
2. It came up in two independent contexts, or once where the damage could not be
   undone. Look for the second in commit bodies over the whole history, and for
   what the operator keeps typing in `harnex session facts`. One session that
   says it twice is one context.
3. A reviewer can tell from the output whether it was followed.
4. Ordinary work does not break it. A rule that legitimate code trips is soon
   ignored.

A hook or a `permissions` rule stops work, so it also needs:

5. The Claude Code behaviour it relies on, read in the live documentation and
   named in its source.
6. A test that shows it refusing its case and letting a legitimate one through.
   It decides on structure, never on the wording of prose.
7. A way past it that leaves a notice each time it is used. Name it in the
   source and not in the message the block prints, because an agent stuck on the
   block reads that message first.

The commit body says which failure the artifact is for and what would show that
it is no longer needed. Without that, nobody can judge later whether to keep it.

A personal override belongs in `.claude/settings.local.json`. In the committed
`.claude/settings.json` it disarms the guardrail for everyone.

## Retirement

An artifact is a candidate only when all of these hold: no change in 90 days, no
file that names it, and no use in the transcripts. `harnex lifecycle retire`
reports the first two for the artifacts that a `[[kinds]]` in `harness.toml`
covers; check any other by hand. `harnex session facts --project <dir>` shows the
third: a skill or an agent in `invocations`, a rule in `rule_loads`.

Even together they do not prove that an artifact is unused. The transcripts go
back only as far as Claude Code keeps them. A guard that never fired may be one
nobody has tripped yet, and a procedure for releases is silent between them.

Leave `constitution`, `agent-conduct` and this rule out of it. Removing one takes
the operator's own request.

Delete a retired artifact; git keeps its text. A copy anywhere under
`.claude/rules/` still loads, because that directory is read recursively. In the
same commit, remove every reference to it and any check that only reads its
file. Keep the checks of the behaviour it described: when a rule goes because a
test already holds its invariant, that test is the only protection left.
