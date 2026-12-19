---
description: "The vocabulary every review in this project judges by: severity, the citation that decides whether a finding may be fixed unattended, the authorities a finding may cite, the refutation regime for a change set and for a design, filing discipline, the finding format and the default lenses."
when_to_use: "Load before reviewing, critiquing or auditing a change set or a design document — including a review asked for in conversation with no review skill invoked. The reviewer agent preloads it, and the review loop invokes it before its first pass."
user-invocable: false
---

# Review lens framework

A convergent review loop walks every registered lens over a change set, ranks
findings by severity, fixes what a cited authority confirms, and re-walks what
the fixes touched until they stop. Around it, forked passes restore the one thing
an in-session loop structurally lacks: a context that did not watch the work
form its opinion.

It loads when a review starts, not in every session: the reviewer agent
preloads it, the review loop invokes it, and its description reaches a review a
session runs on its own. A session that is writing code rather than reviewing
it carries none of it.

## Severity is priority. The citation decides what gets fixed.

A lens finding is a JUDGMENT, not a mechanical check — a lens calls "premature
abstraction" or "wrong name" by reasoning. Per keep-soften-cut, a prose
judgment must never drive a silent edit. So severity ranks attention, and a
second axis decides authority:

| Severity | citing an authority | citing judgment |
|---|---|---|
| `Critical` | the loop may fix it | reported, never fixed |
| `Blocker` | the loop may fix it | reported, never fixed |
| `Major` | reported, never fixed | reported, never fixed |
| `Minor` | reported, never fixed | reported, never fixed |

`judgment` is the author's own opt-out into the right column, and using it is
never a weaker finding — it is an honest one.

## What a finding blocks

A finding blocks the change under review only where that change introduced it
or set out to fix it. A defect the change did not touch is pre-existing:
report it after the change's own findings under a `Pre-existing` heading, at
its severity, as follow-up. The loop never fixes it and never counts it
toward convergence — folding it in widens the change, and every file it adds is
one more the passes and the terminal read must cover.

## A blocking finding names its harm

A witness shows that a defect is real; a harm says why it may stop the
change. A Critical or Blocker names one harm from this list, with the party it
reaches, the input and the wrong result. A finding that names none is Major at
most, however sure its witness:

| Harm | The change would |
|---|---|
| `user` | give a person using the product a wrong result, or lose their work |
| `data` | corrupt or expose data, or widen what a permission or credential reaches |
| `release` | break the build, a release, a deploy or a migration |
| `contract` | break an interface, schema or approved decision another party relies on |
| `instruction` | ship an instruction or claim that, followed as written, leads an agent or a person into one of the harms above |

<!-- harnex-fill: harms this project adds — a regulated record, a published
     SLA, a cost ceiling — or "none observed yet — the five above" -->

Wording, formatting, a record's shape, a plan's prose and a test that guards
nothing a reader relies on reach no party, so they are Minor. `instruction`
is no wider door for them: it holds only where the harm it leads to would
qualify on its own, and the finding names that harm too.

The list is closed so a finding can be checked by exact match: whatever reads
the findings treats a blocking one without a harm as malformed, rather than
weighing its prose.

## Authorities

An authority is something other than the reviewing context that can confirm a
claim. A lens anchor names one as `<source>:<id>`; a finding cites the bare
`<id>`:

| Source | `<id>` names |
|---|---|
| `rule` | a `.claude/rules/<slug>.md` stem, where that rule's text states the constraint the finding says is broken |
| `lint` | a lint or type-check code the project runs |
| `test` | a named test |
| `gate` | a named CI or pre-commit gate |

<!-- harnex-fill: sources this project's own tooling adds — a schema check, a
     codegen guard, a structural fitness function -->

The column is incomplete and stays that way: `lint` and `test` ids belong to
vocabularies no file here can enumerate, so the boundary degrades toward the
conservative side — a citation naming an authority this file does not know is
surfaced, never rejected and never auto-fixed. A closed check over an
incompletable set would reject a real finding the first time a reviewer
reached for the next vocabulary.

## Two refutation regimes, chosen by subject

Every candidate finding is tested against ground truth before it is filed —
something read or run, never a re-derivation of the claim's own reasoning.
What differs by subject is which direction of error costs more:

- **A code finding feeds an auto-fixer**, so the expensive error is the false
  positive. Ground truth that contradicts the finding drops it. An attempt
  that settles nothing — a race no read can trigger, a branch no fixture
  reaches — **down-calibrates** instead: keep it, note what blocked the
  check, cap it at Major. Critical and Blocker are the tier that edits files
  and stops a gate, and neither may rest on a claim the pass could not
  establish. A failed attempt is evidence about the attempt, exactly as a
  search that misses is evidence about the token — dropping the finding there
  files a verdict nobody reached, silently, which is the half that costs.
- **A design decision is reviewed before code exists**, so the expensive
  error is the false pass — a wrong decision discovered after it is built is
  the costliest correction there is. **Default-refute**: a decision that
  cannot be ground-truthed as sound is a finding, and uncertainty resolves
  toward filing it, never toward the silence of a pass — what an unsettled
  doubt does not do is block, which the witness rule below settles. A
  refutation that cannot cite an authority carries `judgment` and is surfaced
  for the operator — the valve that stops a reviewer from coercing a design
  toward its own preferences.

Under both regimes a Critical or Blocker rests on a **witness**: something
read or run that shows the defect — the line a decision contradicts, an input
and the wrong result it produces, a failing command. A path reasoned to exist
that no input the reviewer can construct or observe reaches is not a witness.
The regime decides only what happens to a candidate without one: the code
regime down-calibrates it, the design regime files it, and both at Major at
most. The blocking tier stops a gate and starts a fix, and a finding that has
not shown its defect can justify neither.

The subject is the question asked, not the file extension: a change set under
review takes the first regime even for the plan and prose files inside it,
because an auto-fixer acts on the result; a design not yet built takes the
second. Side by side the two read as contradictory; they are one rule about
asymmetric error cost, applied to two subjects.

## The bookend trigger

A forked pass over a design earns its cost only where the blast radius does.
`design-review` fires on a deterministic disjunction of NAMED signals read
from the change's declared surface — never a tuned score, so two evaluators
reach the same answer:

- `multi-module` — the work spans more than one module or package boundary
- `contract` — a wire contract, schema, public API, or config key moves
- `harness-change` — `.claude/**`, hook scripts, or the gate definitions move
- `rule-tension` — the design itself marks a conflict with a loaded rule

<!-- harnex-fill: this project's own signals, from the enforcer sweep — a
     migration surface, an auth or tenancy path, a generated-file guard -->

The signals read the surface the document itself declares — the files,
modules, and contracts it names as what the work will touch. No signal firing
means the forked pass is skipped and says so — an always-on forked pass over
every change is scaffolding a self-correcting loop does not need. A document
that cannot be read, or that declares no surface at all, fails closed: the
pass fires, because a design that does not say what it touches cannot show
that its blast radius is small.

The mutating loop's own terminal pass is NOT gated on this trigger: an
applied edit is its own blast radius, so verifying one is always warranted —
only a trivial, reversible diff skips it
([file: .claude/skills/review/SKILL.md § The terminal pass]). A pipeline that wants an additional forked confirmation
over a landed diff gates it on this same trigger rather than defining a
second one.

## Filing discipline

- **Coverage precedes verdict.** Name what was read before saying what was
  found. A zero-finding pass with its coverage shown is a complete result; the
  same words without it are an assertion.
- **An absence is claimed from the read, not from a search that missed.** A
  search returning nothing is evidence about the search term.
- **An author's completeness claim is itself a finding to check.** "The
  correction has landed", "the deferred cases are recorded" — each is an
  assertion about work, not the work, and the author is structurally blind to
  the gap between the two. Read the claim against the artifact it describes.
- **Refutation runs before filing**, under the regime the subject selects
  (above).

## Finding format

```
- **[<severity>]** path:line — <what is wrong> [<authority-id>|judgment] harm:<harm>
```

The citation is a bare id from the authorities column — any source, its
prefix left to lens anchors — or `judgment`. `harm:` is a Critical or
Blocker's, from the harm list, and absent below them. For a Critical or
Blocker, `<what is wrong>` names its witness and the party the harm reaches.

## Default lenses

Six lenses ship as the baseline review vocabulary. Each leads with a
high-signal review question and may add a few clarifying facets — never a
linter-style exhaustive checklist or a list of model-default checks (those
belong to the formatter, type checker, and the model's own defaults, per
keep-soften-cut). Add, remove, or customize lenses to match your project's
priorities.

| Lens | High-signal question |
|---|---|
| **completeness** | Does the change address the whole requirement, including failure paths? |
| **best-practice** | Does it honor the project's own architecture rules (cite the rule)? |
| **extensibility** | Will the next change here be cheap — without premature abstraction? |
| **logic** | Is behavior correct on the paths tests did not exercise? |
| **naming** | Do new names match the project's recorded vocabulary? |
| **root-cause** | Does the fix remove the cause, or hide the symptom? |
