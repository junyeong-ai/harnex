---
description: "Periodic harness hygiene pass: surface what the oracle's ledgers have accumulated, judge each candidate against the governance rubric, land the promotions and retirements, and record every decision. Reads `harnex lifecycle candidates`, `harnex lifecycle observations`, `harnex telemetry report` and `harnex lifecycle retire`; writes rules, deletes retired artifacts, and appends decisions."
when_to_use: "Run on the team's own cadence — a retro, a release, the landing of a large change — or when the corpus has visibly drifted: a rule cites a symbol that no longer exists, two rules state the same contract, the same retirement candidate keeps reappearing. Manual only, because it edits rules and deletes artifacts and an unintended pass is not undone by re-running it. Distinct from `harnex check` (the gate, run every commit) and `harnex audit` (spec drift in generated wiring, read-only) — this is the corpus, and it writes."
argument-hint: "[--tag <topic>]  — omit to sweep every tag"
disable-model-invocation: true
allowed-tools: Read Edit Write Glob Grep AskUserQuestion Bash(harnex *) Bash(git log *) Bash(git show *) Bash(git diff *) Bash(git status *) Bash(git add *) Bash(git commit *) Bash(git rm *)
---

# harness-curate

The promotion-and-retirement loop `.claude/rules/governance.md` describes,
executed. That rule owns the rubric and the thresholds; this skill drives the
commands and lands the results, and never restates a bar the rule already sets.

## 1. Surface

Deterministic, and none of it invents text:

```
harnex lifecycle candidates    # groups past the thresholds, and the ledger they came from
harnex lifecycle observations [--tag <topic>]  # every wording by tag, widest breadth first
harnex telemetry report        # per-Kind counts; never a retirement verdict
harnex lifecycle retire        # Stale / NoConsumers / Silent verdicts
```

Read `observations_read` before the candidates. Zero is an unwritten ledger:
the emit half of this loop never fired and this pass has read nothing, so say
that and go find where the observations went — a candidate recorded only in a
commit body, which no surfacing reads, is the usual answer. `groups_considered` and
`groups_resolved` split the rest between what the thresholds saw and what an
earlier pass already closed, and `decisions_read` says whether the ledger
behind that second number was found at all — zero there, on a corpus this loop
has run on before, means the pass is about to resurface everything the operator
already settled.

The sweep judges only what it classifies. Apply the retirement conditions in
`.claude/rules/governance.md` by hand to every other artifact: each one no
glob of a kind in `kinds_processed` covers — all of them when the sweep
carries the `retire-no-kinds` warning, which also means reporting that it did
not run, never that nothing is ready to retire — and each one of a
non-foundation kind in `kinds_skipped`, with that entry's reason stated as the
limit of the judgment.

No candidates over a written ledger is the exact-wording bar holding, not
yet a finished pass. The thresholds count recurrence per wording, and one
claim recorded in two wordings is two groups under the bar — so read the open
wordings tag by tag, in `tags` widest breadth first, and bring a cluster that
makes one claim from independent `sources` to the rubric exactly as you would
a candidate. Read a tag's open wordings beside the ones in its `resolved` whose
`decision` is deferred, each with its own `sources`: a deferral waits for its
claim to recur, and a recurrence in another wording is still that claim. A
tag with nothing open has nothing new, and its deferred wordings wait. No
candidate and no cluster over a read ledger leaves nothing to promote — say
so, and still take the open wordings to the operator in step 2. A sweep that
always finds something is a sweep that has started inventing.

## 2. Judge

Read `.claude/rules/governance.md` and apply its promotion gate to each
candidate, and its retirement section to each retirement verdict and each
artifact step 1 sent to be judged by hand. Two failure modes to name out loud rather than resolve silently:

- **A candidate that only the model wants.** The rubric's bar is evidence
  across independent contexts, and `sources` is where a candidate says how many
  it has. `instance_count` counts appends, which one source raises on its own by
  recording twice — a candidate whose sources are one entry is one vivid
  session, which is an observation.
- **A retirement verdict on a foundation artifact.** Those are exempt. If the
  sweep keeps proposing one, the exemption list is what needs the edit.

Bring the operator the candidates and your reading of each. The decision text
is theirs, not yours — record what they said, not a paraphrase that improves it.

Then bring the open wordings no candidate or cluster took up. Each waits on
recurrence, and one left open is read again, unchanged, by every later pass;
deferring it closes it until it is observed again, with every sighting still
counted when it reopens. Which of them to defer, reject or leave open is the
operator's call.

## 3. Land

**Promoting**: write the artifact in the tier the rubric assigns —
enforced-vs-advisory decides between a hook, a `permissions.deny` rule, and a
path-scoped rule. A promotion that lands in the wrong tier is worse than none:
guidance in a blocking gate produces false positives, and an invariant in prose
produces nothing.

**Retiring**: delete the artifact as the retirement section of
`.claude/rules/governance.md` says, then remove every reference to it —
`CLAUDE.md`, `.claude/settings.json`, other rules, hook wiring. Grep the slug
before you claim it is gone. An artifact that is deleted but still cited is
worse than one that was left alone, because the citation now leads nowhere.

## 4. Record

```
harnex lifecycle {promote|reject|defer|demote} --tag <t> --text <text> \
  --decision-text "<the operator's rationale, verbatim>"
```

Pass each wording as `harnex lifecycle observations` prints it. The command
refuses a wording the ledger does not hold, because a decision under a
paraphrase would close nothing.

A decision closes one wording, a deferral until that wording is observed
again: close a cluster by recording the decision under each wording it
settles, so none of them resurfaces as open. Then one commit per decision, so
a promotion that turns out wrong is revertible without unpicking the rest of
the pass.

A retirement is not a wording the ledger observed: record it in the body of
the commit that removes the artifact, as governance's retirement section says.

## 5. Verify

`harnex check` must pass on the result. A pass that leaves the harness failing
its own gate has not finished.
