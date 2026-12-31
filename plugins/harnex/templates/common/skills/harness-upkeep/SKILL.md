---
description: "Harness upkeep in two passes. One counts why work slows (reviews that do not end, tests and documents that pile up, corrections that come back) and changes its cause; the other reads the instructions whole and takes out what is false, repeated or unused."
when_to_use: "Use when the operator asks to check the harness, asks why reviews or changes take so long, or wants the instructions tidied or pruned. Never start it unasked: a wrong sentence met in other work is fixed in a change of its own."
argument-hint: "[work | texts]"
allowed-tools: Read Edit Write Glob Grep Agent AskUserQuestion Bash(harnex *) Bash(git log *) Bash(git show *) Bash(git diff *) Bash(git add *) Bash(git commit *) Bash(git rm *)
---

# harness-upkeep

Counting shows that reviews take too long, never which sentence is at fault.
Reading shows that a sentence is false, never that reviews take too long. Take
the one pass that can answer what was asked:

| Asked | Pass |
|---|---|
| How work goes: reviews that do not end, tests or documents that pile up, the same correction again | [work.md](work.md) |
| What the texts say: tidy, shorten, correct, find what contradicts or repeats | [texts.md](texts.md) |

A request that names neither, or both, takes the work pass alone. What it finds
says which texts to read hardest, and reading them all is long and costly, so
offer the second once the first has landed.

Before either, read the whole rule that holds
[file: .claude/rules/governance.md § Where a lesson goes]. It says what an
addition has to show and what the operator decides. Ask for those decisions
together, each with its evidence and what that evidence cannot show.

<!-- harnex-fill: the project's own text on where a lesson goes, named above in
     place of governance.md where it has one, or delete this comment -->

Make one commit per decision, so that a wrong one reverts alone, and leave out
of it what the operator typed in a session unless they agree to it: the history
is shared. `harnex check` passes on the result.

Report what was counted or read, what changed, what was left alone and why, and
what could not be judged. A pass that changes nothing is complete. Nothing
starts the next one by itself, so name the week it can read this one's effects,
and offer to schedule it or to record it where the project keeps dated work.
