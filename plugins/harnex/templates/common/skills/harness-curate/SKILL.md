---
description: "Harness hygiene pass: gathers the lessons that recurred since the last pass and the artifacts that may have outlived their use, puts each to the operator, and commits what they decide as rule edits and deletions."
argument-hint: "[--since <date>]  — omit to start at the last pass"
disable-model-invocation: true
allowed-tools: Read Edit Write Glob Grep AskUserQuestion Bash(harnex *) Bash(git add *) Bash(git commit *) Bash(git rm *)
---

# harness-curate

Read `.claude/rules/governance.md` first. It sets the bar for a promotion and
for a retirement; this skill gathers the candidates, takes the operator's
decision on each and lands it.

## 1. Gather

The pass starts at the date the invocation gives, or at the commit that last
moved the `when:` of the routine that schedules this pass. With neither, ask the
operator for a date.

- **What the operator repeats.** Take the candidates of the latest
  `/harnex:measure` report that was run with `--project` on this project. Only
  the operator can run that command, so ask for the report, or for a run. A
  report without that scope covers every project on the machine and gives no
  sighting here.
- **What the work taught.** Read the commit bodies since the start with
  `git log --since <date>`. For each lesson, search the whole history for an
  earlier sighting with `git log --grep <term>`: the first one may be older than
  the last pass and worded differently.
- **What may go.** Run `harnex lifecycle retire`. It judges only the kinds in
  `kinds_processed`. Judge by hand, as the rule's retirement section says, every
  artifact no such kind covers and every one of a kind in `kinds_skipped`, and
  give that entry's reason as the limit of the judgment. With the
  `retire-no-kinds` warning it judged nothing, which does not say that nothing
  is ready to go.

When the start leaves nothing to read, say so and promote nothing. A lesson seen
once stays in its commit body, unless the damage could not be undone.

## 2. Decide

Count the sessions and commits a lesson was seen in, not how often it was said.

Show the operator each candidate with its sightings, your reading of it and where
it would go, and each retirement with its signals and what they cannot show. Ask
for the decision and the reason. When they give no reason, the commit body says
that none was given.

## 3. Land

Make one commit per decision, so that a wrong one reverts alone. Its body names
where each sighting was, by commit or by session date, and the operator's reason.
Leave out what the operator typed in a session unless they agree to it: the
history is shared.

After a removal, grep for the slug. A reference that is left leads nowhere.

## 4. Verify

`harnex check` passes on the result.
