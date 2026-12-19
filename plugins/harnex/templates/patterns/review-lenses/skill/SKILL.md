---
description: "Convergent review loop. Walks every lens in .claude/lenses/ over a scope and fixes what a cited authority confirms, until a pass fixes nothing and one fresh-context reviewer has read the whole change. Modifies files — findings-only audits live in the critique skill."
when_to_use: "Invoke on fix-and-converge intent over a change set — \"review and fix\", \"converge the review\", \"walk the lenses over <path>\". Takes a path, a revision range (main..HEAD), or a glob. Read-only asks — findings without edits — route to the critique skill instead of entering the loop."
argument-hint: "<path> | <commit-range> | <glob>"
allowed-tools: Read Edit Grep Glob Agent Bash(git diff *) Bash(git log *) Bash(git rev-parse *) Bash(git status *)
---

# Convergent review

Walk the lenses, fix what is safe to fix, re-walk what the fixes touched until
a pass fixes nothing, then have one fresh context read the whole change. The
loop is the engine. Invoke the `review-lenses` skill
before the first pass: it owns the severity and citation vocabulary, the
authorities and the refutation regimes, and is the reference for every
judgment below.

Read [convergence.md](convergence.md) when the loop needs a decision the
sections here do not settle: what the next pass reads, the exits that return
the loop to the operator, failed fixes, and how the terminal pass scales.

## Resolve the scope

Parse the argument into a concrete file list:

- a path or glob — the files it names
- a revision range (`main..HEAD`) — `git diff --name-only <range>`
- nothing — `git diff --name-only HEAD`, the uncommitted working set

An empty list converges in zero passes. Say so and stop; do not invent a scope.

While the loop runs, the change under review takes no new work: work that
fixes no finding starts its own change, because each pass would read it as new
surface and the loop would not end.

**Pull each file's prose sibling in with it.** `harnex governs resolve
<files>` answers which rules are truth about the files in scope, from their
own `governs:` declarations — a rule can describe code it does not load
beside, which is what the declaration exists to say. Without the binary, the
approximation is the rules whose `paths:` frontmatter match. Either way the
nearest `CLAUDE.md` above each file enters too. Reviewing code without the
prose that describes it is how a renamed symbol keeps a paragraph that names
the old one — the single most common finding this addition surfaces, and one
no lens can reach if the file is not open.

<!-- harnex-fill: any other prose surface this project pairs with code — a
     package doc, an OpenAPI file, a schema kept beside its migration -->

## One iteration

1. **Walk each lens** in `.claude/lenses/` over the files in scope its
   `applies_to:` covers — a lens scoped to source has nothing to say about a
   plan, and walking it there is how a loop manufactures findings. A lens that
   fires produces findings in the `review-lenses` format; a lens that fires on nothing is
   a result, not a skipped step. Say which lenses were walked over what, since
   a narrowed lens is a narrowed pass.
2. **State the coverage before the verdict.** Name what was actually read —
   the files opened, the symbol search that ran, what a search could not reach.
   A pass that reports zero findings with its coverage shown is a complete
   result; the same report without it is an assertion.
3. **Refute each candidate before filing it**, under the code regime
   `review-lenses` defines: ground truth that contradicts a finding drops it; an attempt that
   settles nothing down-calibrates it to Major with a note naming what blocked
   the check.
4. **Fix only what an authority confirms, in what the change owns.** The
   severity table in the `review-lenses` skill decides, and its authorities
   column is the definition — including the sources this project
   added at install. Re-listing them here would be the copy that refuses a
   finding citing an authority the project declared. A finding citing
   judgment is reported, never edited: that citation is the author's own
   opt-out. A pre-existing finding is reported, never edited
   ([file: .claude/skills/review-lenses/SKILL.md § What a finding blocks]).
   A fix covers every site of the cause its finding names — the callers, the
   sibling branches, every spelling of the same condition — and records them
   as a `- sites:` bullet beneath the finding's row; a site that only shares
   the pattern stays out. A fix written for the witnessed case alone is the
   one the next pass finds again, one case over.
5. **Run the project's fast gate over the pass's fixes.** A failure is triaged
   to the offending fix, which is undone by applying the inverse of the edit
   that produced it — the loop knows exactly what it changed, and no git
   restore can tell a fix from the operator's own uncommitted work in the
   same file, so nothing here touches git state. The finding keeps its row,
   with the attempt recorded beneath it
   ([file: .claude/skills/review/convergence.md § A fix is proven or it is surfaced]);
   the other fixes stand. An inverse that no longer applies
   — a later fix overlapped it — escalates that fix as judgment rather than
   improvising a wider undo. A transient flake retries once; a second flake
   escalates that fix as judgment.
6. **Point the next pass at what this pass's fixes touched** — the files they
   edited, the callers of any declaration whose signature or behaviour they
   changed, and those files' prose siblings
   ([file: .claude/skills/review/convergence.md § The next pass reads what the fixes touched]).
   A pass that fixed nothing leaves the next one nothing to read, and the self
   passes end there.

<!-- harnex-fill: the fast gate command step 5 runs — name it here and grant
     it in allowed-tools above -->

## Termination

The self passes end when a pass fixes nothing. A fixable Critical or Blocker
any pass left standing — its fix undone by the gate, or not applied — then ends
the loop stalled ([file: .claude/skills/review/convergence.md § Stalled]).
Otherwise the terminal pass below reads the whole change, and converged means
it filed no Critical or Blocker the loop may fix, or every one it filed was
fixed and the self passes over those fixes ended with one that fixed nothing —
however the request phrased it. A
Critical or Blocker the loop may not fix — judgment-cited, or citing an
authority the `review-lenses` column does not know — is resolved by escalation rather
than edit: surface it with the convergence report for the operator's
disposition, because re-walking cannot close what the loop is forbidden to
fix, and counting it as failure makes convergence unreachable by
construction. Major and Minor remain as signal and never extend the loop.

Also stop at the other exits — stalled, diverged, returned, disputed
([file: .claude/skills/review/convergence.md § No count stops the loop]). No
count of passes is one. On each, report the reason, the findings that remain,
and what scope was covered. Then return the conversation: the operator decides.
Never report convergence for a loop that stopped early.

## The terminal pass

A loop that reviews its own fixes is grading its own work with the context
that produced them, so it can declare done while a fresh context still finds
a load-bearing defect. Before reporting convergence, dispatch **one** reviewer
subagent (`.claude/agents/reviewer.md`) over the whole change — every file the
resolved scope named and every file a fix touched — and let it reach
its own verdict. Give it the scope, the lenses, and nothing about what the
loop concluded. Its value is a fresh context, not a different model. Spawn it
without a `name`: its final message then comes back on its own, while a named
spawn with no `isolation` runs as a teammate, whose final message does not.

Skip it only for a trivial, one-line, reversible diff — a fresh pass there
costs more than it catches. Every convergence report carries a
`Terminal verify:` line — the reviewer's verdict, or the skip with its
reason. The state is never implicit.

**Run the project's full gate beside it.** When the reviewer is dispatched,
start the gate that CI or the landing step runs over the same files, and read
both results before the first fix that follows. A failure only the full gate
finds belongs to this round: found after the review, it costs another. The
report carries a `Full gate:` line — its verdict, or that the project runs no
gate beyond the fast one.

<!-- harnex-fill: the full gate the terminal pass runs beside the reviewer —
     the command CI or the landing step runs — named here and granted in
     allowed-tools above, or "none beyond the fast gate" -->

**A completion is not a result.** A reviewer that found nothing says so in
the close its contract mandates; a spawn that finished without a report did
not run the walk, and it satisfies "no Critical or Blocker" the same way a
clean pass does. Re-dispatch it once; if it again delivers no report, or
errors, or is unavailable, escalate with the degradation named
(`Terminal verify: unavailable — <reason>`) — never a silent convergence,
and never a quietly substituted reviewer.

**What comes back branches on its citation.** Critical or Blocker findings
citing an authority the `review-lenses` column knows enter the fix path, and
self passes over what those fixes touched verify them, as step 6 points every
pass. The loop then ends without a second terminal pass
([file: .claude/skills/review/convergence.md § One whole read at the end]). A
citation naming an authority the column does not know degrades to surfaced,
per its conservative boundary. A judgment-cited Critical or Blocker
escalates its whole batch to the operator immediately — it cannot be
auto-fixed, and a re-walk would drop it; judgment findings at Major and
below ride the report as signal. A finding the loop refutes goes on the record
with its refutation; once the batch's fixable Critical and Blocker findings are
fixed and verified, the loop ends disputed and hands it to the operator
([file: .claude/skills/review/convergence.md § A dispute]).

## Report

Per iteration: the coverage, the findings by severity, what was fixed, and what
the next pass reads. At the end: converged or why not, the state it converged
on — `git rev-parse HEAD` and the files `git status --short` lists, since a
change after it is outside the convergence — the `Terminal verify:` and
`Full gate:` lines, the fixes made after the terminal read and the pass that
verified them, and every finding still open. Write nothing outside the files
the fixes touch — persistence of residual findings belongs to whatever invoked
this, not to the loop.
