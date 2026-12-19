---
description: "Periodic harness hygiene pass: gather what recurred since the last pass — the repeated instructions and gaps `/harnex:measure` reports, and the lessons commit bodies carry — judge each candidate against the governance rubric, land the promotions as rule edits, and run the retirement sweep. Reads `git log`, `harnex telemetry report` and `harnex lifecycle retire`; writes rules and deletes retired artifacts."
when_to_use: "Run on the team's own cadence — a retro, a release, the landing of a large change — or when the corpus has visibly drifted: a rule cites a symbol that no longer exists, two rules state the same contract, the same retirement candidate keeps reappearing. Manual only, because it edits rules and deletes artifacts and an unintended pass is not undone by re-running it. Distinct from `harnex check` (the gate, run every commit) and `harnex audit` (spec drift in generated wiring, read-only) — this is the corpus, and it writes."
argument-hint: "[--since <date>]  — omit to read from the last pass"
disable-model-invocation: true
allowed-tools: Read Edit Write Glob Grep AskUserQuestion Bash(harnex *) Bash(git log *) Bash(git show *) Bash(git diff *) Bash(git status *) Bash(git add *) Bash(git commit *) Bash(git rm *)
---

# harness-curate

The promotion-and-retirement loop `.claude/rules/governance.md` describes,
executed. That rule owns the rubric; this skill gathers the candidates, drives
the commands and lands the results, and never restates a bar the rule already
sets.

## 1. Gather

Candidates are read where the work left them, since the last pass — the date
the invocation names, the commit that last moved the curate routine's `when:`
where the routines pattern schedules one, or else the date the operator gives:

- **What the operator repeats.** The candidates the latest `/harnex:measure`
  report names: instructions retyped across sessions and gaps the operator
  filled by hand, read from the transcripts Claude Code keeps. It is a command
  the operator runs — ask for its report, or for a run over the window with
  `--project` on this project, rather than reading transcripts by hand. Count
  only a report whose window section names that scope: an unscoped one spans
  every project on the machine, so it gives no sightings here.
- **What the work taught.** Commit bodies over the window,
  `git log --since <date>`, hold the new sightings: a lesson seen once is
  written there by the change that met it. For each, search the whole
  history's commit bodies for an earlier sighting of the same lesson —
  `git log --grep <term>` on its key terms, or `git log` read without
  `--since` — because a first sighting committed before the last pass pairs
  with one after it, and one lesson in two wordings is still one lesson. The
  same lesson in another commit, or in a measure candidate, is a second
  sighting.

Then the retirement side, deterministic, and none of it invents text:

```
harnex telemetry report        # per-Kind counts; never a retirement verdict
harnex lifecycle retire        # Stale / NoConsumers / Silent verdicts
```

Silence is reported only for a kind that declares the record naming its
artifacts; any other reads as unmeasured, which is not a candidate. The sweep
judges only what it classifies. Apply the retirement conditions in
`.claude/rules/governance.md` by hand to every other artifact: each one no
glob of a kind in `kinds_processed` covers — all of them when the sweep
carries the `retire-no-kinds` warning, which also means reporting that it did
not run, never that nothing is ready to retire — and each one of a
non-foundation kind in `kinds_skipped`, with that entry's reason stated as the
limit of the judgment.

No report scoped to this project and no commit over the window is a pass with
nothing to read — say so, with the window. A lesson seen once is not a candidate yet; it waits in
its commit body for a second sighting. A pass that always finds something to
promote is a pass that has started inventing.

## 2. Judge

Read `.claude/rules/governance.md` and apply its promotion gate to each
candidate, and its retirement section to each retirement verdict and each
artifact step 1 sent to be judged by hand. Two failure modes to name out loud rather than resolve silently:

- **A candidate that only the model wants.** The rubric's bar is evidence
  across independent contexts. Count the sessions and commits a candidate was
  seen in, not how often it was said: one vivid session quoted twice is one
  sighting.
- **A retirement verdict on a foundation artifact.** Those are exempt. If the
  sweep keeps proposing one, the exemption list is what needs the edit.

Bring the operator each candidate with its sightings and your reading of it.
The decision and its reason are theirs, not yours — carry what they said, not
a paraphrase that improves it. What they decline needs no record: a candidate
that recurs is cheap to judge again.

## 3. Land

**Promoting**: write the artifact in the tier the rubric assigns —
enforced-vs-advisory decides between a hook, a `permissions.deny` rule, and a
path-scoped rule. A promotion that lands in the wrong tier is worse than none:
guidance in a blocking gate produces false positives, and an invariant in prose
produces nothing. The body of its commit carries the sightings — where each
was seen — and the operator's reason, verbatim.

**Retiring**: delete the artifact as the retirement section of
`.claude/rules/governance.md` says, then remove every reference to it —
`CLAUDE.md`, `.claude/settings.json`, other rules, hook wiring. Grep the slug
before you claim it is gone. An artifact that is deleted but still cited is
worse than one that was left alone, because the citation now leads nowhere.
The commit body records the retirement and its reason.

One commit per decision, so a promotion that turns out wrong is revertible
without unpicking the rest of the pass.

## 4. Verify

`harnex check` must pass on the result. A pass that leaves the harness failing
its own gate has not finished.
