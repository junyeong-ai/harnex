---
description: Read your own Claude Code transcripts and report what you delegated and how it went, what you keep retyping, and what your harness costs — with one thing to change
argument-hint: "[--since <rfc3339>] [--project <dir>] [--sample <n>]"
disable-model-invocation: true
allowed-tools: ["Bash(harnex *)", "Bash(jq *)", "Read", "Grep", "Agent", "AskUserQuestion"]
---

Report how the operator works with Claude Code, from the transcripts Claude Code
keeps. `harnex session` counts, `harnex:session-judge` reads what was typed, and
the report says which of the two each statement rests on.

When the shell finds no `harnex`, say so, give this command, and stop. A count
taken from the transcripts by hand repeats the records the runtime copies
between them.

```
curl -fsSL https://github.com/junyeong-ai/harnex/raw/main/scripts/install.sh | bash -s -- --version <tag>
```

`<tag>` is a release the project's `[meta] harnex_version` admits.

Give every command of the run the same `--project`, or none. Saved windows are
matched by their scope exactly, so one command without it answers about every
project on the machine.

What the operator typed stays on this machine and out of git. Save command
output in the session's scratch directory, outside any repository, and publish
the report or write it to a project file only when the operator asks for that.

## 1. Choose the window

`harnex session baseline trend` names the windows already saved for this scope.
Pass a `--since` just after the last `observed_to`: the record at that instant
was counted in the last window, and an equal `--since` counts it again. With no
saved window, leave `--since` out. One the operator gave wins.

Claude Code deletes transcripts older than `cleanupPeriodDays`, 30 days by
default. When the facts come back with an `observed_from` later than the start
you asked for, say that the records between may have been deleted, not that
nothing happened.

## 2. Take the facts

```
harnex session facts [--since <t>] [--project <dir>] --with-text > <scratch>/facts.json
harnex export schema session --raw | jq -c '."$defs" + {(.title): .} | map_values({is: .description, fields: ((.properties // {}) | map_values(.description // empty))})'
harnex session submissions [--since <t>] [--project <dir>] --with-text --sample <all> > <scratch>/submissions.json
```

Read the second command's output before using a number. It says what each field
counts, what it leaves out and which counts are floors, and the facts do not
repeat it. Report a floor as "at least", and a zero in one as "none recorded".

`<all>` is the `submissions` count of `prompts` in the facts, so that a
`submission_sample` set in `harness.toml` does not thin the list.

When a telemetry collector keyed by the session id is installed, ask it for the
same window. It can add what no transcript carries: price, time per tool call,
active time. Report its rows as the collector's, apart from the counts above.
Join a row to the instruction whose `prompt_ids` holds its prompt id, or to the
session when it has none, and never divide a session's cost among instructions.

## 3. Judge the instructions

Dispatch `harnex:session-judge` with at most 25 instructions to an agent,
batches in parallel. Write each batch to a file and give the agent its path:

```
jq '[.data.submissions[0:25][] | del(.prompt_ids, .rule_loads)]' <scratch>/submissions.json > <scratch>/batch-1.json
```

The operator's `--sample`, or else `submission_sample`, caps how many are
judged; take them at an even interval. When that still makes more than a handful
of batches, ask the operator for a cap before dispatching.

An instruction that is `steered_away`, or that has no `agent_turns` and is not
the last of its session, was corrected by the next one in that session. Put
these pairs in a batch of their own, taken from the whole list, and tell the
agent the file holds correction pairs. Neighbours in a sample are not pairs.

## 4. Offer to save the window

Ask the operator whether to run `harnex session baseline save --label <name>`,
with no `--since`: it starts where the last saved window ended, and a window that
overlaps another can never be compared with it. Ask before anything in the
harness changes. A baseline records the harness the tree holds when it is saved,
and one saved after a change says the window ran under it.

Recommend against saving a window of fewer instructions than `min_support`, 30
by default. The comparison withholds every rate taken over fewer, and the next
window starts where a saved one ends, so the two never join.

## 5. Report

Write in the language the operator instructs in. The window is one person on one
machine: compare an instruction with that person's own median, and conclude
nothing about how people work. A rate over a population of none is not zero: say
that there was nothing to count. When a section has nothing to say, say why.

**The window.** Its scope, span, sessions, instructions and models, then what it
cost and what it produced, a line each: elapsed time, output tokens and agent
turns, against files and commits. Put `authored_in_span` beside the commits. The
runtime records only some, and the rest would read as work that was not done.

When the window was saved, add the change since the one before it:
`harnex session baseline diff --from <label> --to <label>`, with the last two
labels `trend` gives for this scope. Without labels it compares the last two
windows of any scope.

- Give `method_change`, `harness_change` and the `models` of the two windows
  with every delta. Where the method changed, the delta is about the measuring,
  and where the models did, it is about them as much as about the harness.
- `harness_change` covers what the repository commits. A change in `~/.claude`,
  `settings.local.json` or `CLAUDE.local.md` does not show in it.
- Where `change` is absent, give the two rates and subtract nothing.
- `prompt_tokens_per_submission` counts the cached context again on every turn.
  It is not the size of a context.
- No rate is better for being higher or lower. Fewer questions with more
  steering means the agent decided what it should have asked.

**What was delegated, and how it went.** For each kind the judge named: how many
instructions, the median and the total of agent turns, output tokens and elapsed
time, and how many were cut short and how many shipped, as counts out of that
kind's own. A kind holds too few instructions for a share. A large total under
`continue` is good work left to run as often as work nobody stopped.

Then the three most expensive moments, each opened at its citation and told as a
case: the operator's words, the time, what the agent did, what shipped, and the
judge's `carried` and `gap`. `carried` is the wording to keep. `written` minus
`committed` is not wasted work: a commit the runtime did not record and a file
outside the project both sit in it.

Say where the operator steps in most, and leave what to delegate to them.

**What leaks every session.** A paragraph in `across_sessions` was typed into a
session that did not hold it, and one in `within_sessions` into a session that
did. Report the two apart, because a rule answers only the first. Give
`block_chars` as a share of `authored_chars` beside them: matching is exact and
skips short paragraphs, so a small share means little was examined, as it does
in a language that says the same in fewer characters.

Before you call a paragraph from `across_sessions` a candidate, open its
citation and check that:

- the operator typed it. An output style, an appended system prompt and a hook
  that rewrites the input all arrive inside the typed turn, unmarked.
- it is a constraint, not a pasted error, spec or code block.
- it is not already in force. Read the files `rule_loads` names; the same rule
  may stand there in another language.
- it belongs to this project. Under `--project`, look for it in the facts of a
  run without it. One that recurs in other projects is for the operator's own
  `~/.claude/CLAUDE.md`.

Give each candidate, and each gap the judge found in more than one session, with
the number of sessions it was seen in and their citations. Change no file for
it: what becomes a rule is the operator's decision, through `/harness-curate` or
`/harnex extend rule`.

Then, where the window has them: files edited again right after a commit, with
how many commits they spread over, since all of them behind one commit is one
early commit and not a habit; the two `recovery` rates together; the main
thread's largest `context` carriers, as shares of characters, which are not
shares of tokens; and `entered` over `governing` for each side of `delivery`,
with the `unresolved_files` it leaves out.

**What survived.** Only under `--project` in a git repository: `by_fate`,
`reverted_by`, and the instructions whose `commits` did not last. `unreachable`
says the checked-out branch does not hold the commit, which is also what a
rebase, an amend, a squash merge and an unmerged branch leave. `missing` says
only that this repository cannot resolve the recorded id. A change undone by hand
shows nowhere.

**What the harness costs.** Its `invocations`, `rule_loads`, `hooks` and
`denials`, with the time in hooks beside the time instructions took. The
transcript records what an element cost and never what it prevented. One with no
call or load is unused in this window, not useless, and removing it is the
operator's decision, through `/harnex retire`. Open a refusal before you name its
cause.

**One thing to change.** The one with the largest measured cost, as the exact
`/harnex extend` command, or as the text and the place when it lies outside the
project and the operator has to write it. Name the metric that will show whether
it worked: the first window that can is the one that starts after this save.
