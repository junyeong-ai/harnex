---
paths:
  - ".claude/rules/**"
  - ".claude/skills/**"
  - ".claude/lenses/**"
governs:
  concept: when a harness artifact is added, promoted, or retired
  live_truth:
    - harness.toml
    - .claude/rules
    - .claude/skills
---

# Governance — when to add, promote, or retire a harness artifact

The harness improves by promoting the lessons that recur into rules, and by
retiring artifacts that stopped earning their context cost. The loop is
operator-driven and evidence-gated — never auto-applied, never AI-invented.

## Where a lesson goes

A lesson the work taught goes where the next session doing that work reads
while doing it:

| The lesson | Where it goes |
|---|---|
| holds on every edit of some files | a path-scoped rule, through the promotion gate below |
| holds while following a procedure | the step of the skill that directs it, through the same gate |
| holds while running a command | the message the command prints where the condition arises |
| is a constraint of one piece of code | that code's comment, or its test |
| was seen once and may recur | the body of the commit of the change that met it |
| says how a change came to be — what was measured, what happened | the change's commit body |

A second sighting brings a lesson to the promotion gate below: found in
another commit body anywhere in the history through `git log`, or, for an instruction the operator
keeps typing, in the transcripts through `harnex session facts`. Recurrence is
judged by the reader who finds the second sighting, so one claim in two
wordings is still one lesson seen twice.

A promoted lesson replaces the text that already owns its subject rather than
landing beside it, and it lands where the files it governs load it:
`harnex context resolve <paths>` names the instruction files a read of those
paths brings in, so a lesson placed in one of them reaches that work and no
other. A home chosen by judgment is one the next pass moves it out of.

Do not record lessons in always-loaded memory — that pays context cost every
session for a candidate that has not earned a rule yet.

A sighting in the operator's own words is evidence in its wording: quote it
verbatim, in the language it was written in, which is why
`harnex:session-judge` writes its own fields in the language the person wrote
in.

## Promotion gate

Pick the bar by what the artifact ENFORCES, not by how it is written.

**Advisory rule** (a path-scoped `.claude/rules/*.md`) — all four must hold:

1. **Invariant?** Enforces a boundary the model cannot self-verify, where a
   violation is irreversible or invisible. If the linter/formatter catches it,
   it is redundant.
2. **Recurring?** The same issue surfaced in ≥2 independent contexts. A
   one-off belongs in the commit, not a rule.
3. **Verifiable?** A reviewer confirms compliance by reading the output. Vague
   guidance ("write clean code") fails.
4. **Low false-positive?** Catch rate exceeds false-positive cost. Legitimate
   code that regularly trips it erodes trust.

**Enforced guardrail** (a hook or a `permissions.deny` rule) — non-bypassable,
so it clears a HIGHER bar: the four above PLUS

5. **Spec-cited** — names the Claude Code behavior it relies on (re-verified
   against the live docs, not memory).
6. **Mechanized + tested** — the rule lives in the oracle/template SSoT with a
   test, not as hand-authored control flow.
7. **Human-approved** — a person signs off; an enforced guardrail that
   misfires blocks real work, so it is never promoted by the model alone.

**Either kind names its exit.** The body of the commit that lands it states
the failure it targets and the measurement that will decide whether it stays
— what it caught over a stated window, read from git, telemetry or the
transcripts. It is not rewritten until that measurement reads: a control
redesigned within hours of its last version was judged on no evidence either
time, and one with no exit only accumulates.

## Surfacing candidates (the loop)

`/harness-curate` runs this whole section: it gathers the candidates, brings
each to the promotion gate above, and lands the result. Reach for it rather
than working the steps by hand.

Candidates are read where the work left them, and nothing here invents text:

- `/harnex:measure` — the instructions the operator repeats across sessions
  and the gaps they fill by hand, read from the transcripts Claude Code keeps.
  It reports candidates and records nothing.
- `git log` — commit bodies, where each lesson seen once was written by the
  change that met it.
- `harnex telemetry report` — per-Kind counts, for reading the telemetry
  ledger itself. Never a retirement verdict: it counts Kinds, not artifacts.
- `harnex lifecycle retire` — Stale / NoConsumers / Silent verdicts. Silence
  is reported only for a kind that declares the record naming its artifacts;
  every other kind reads `unmeasured`, which is not a candidate.

A promotion lands as the rule edit itself, and the body of its commit carries
the sightings it was judged on and the operator's reason, in the operator's
words, never the model's. A rejection needs no record: a candidate that recurs
is cheap to judge again.

## Rejection reasons

- Restates what the formatter or linter already enforces.
- Encodes a habit a capable model follows by default.
- Uses a natural-language pattern match in a blocking tier.
- Applies to a single package — use a path-scoped rule, not a project-wide one.

## Subagent lifetime follows role

A fan-out that leaves every finished context addressable accretes, and a
re-summoned context is not the fresh one its role promised.

- **Investigator / auditor** — one charge, one report, retired. Its context is
  not fresh for judging its own findings, so the next round spawns anew.
- **Fixer** — one per repository or independent track, continued by message
  across rounds. Re-spawning discards the file context that is its value.
- **Reviewer** — re-spawned fresh per round as `<scope>-r<N>`, never handed
  its own prior findings.

For the retiring roles the report is the agent's final message: the caller
consumes it and retires the agent. "Idle and addressable" is a re-summon
surface, not a resting state. A fixer's round report is a checkpoint.

Per round: one investigator or fixer per independent track, one reviewer per
repository. A session that exceeds that says why. All of it is default, not
floor (constitution: *Defaults bend; the floor does not*).

## Break glass

Every enforced guardrail names its escape hatch in its own source, where the
operator looks for it and not in the message a blocked loop reads, and using
one is loud and recorded. `.claude/settings.local.json` (gitignored, per-developer) is the
override home — `disableAllHooks: true` disarms the hook layer session-wide.
The committed `.claude/settings.json` carries only team-shared defaults, so a
fresh clone is policy-consistent with no per-developer setup.

A guardrail with no hatch gets bypassed by a worse route. A hatch with no
record is indistinguishable from a defect.

## Retirement

An artifact — rule, skill, lens, hook verifier — is a retirement candidate when
all of these hold. `harnex lifecycle retire` computes them for the artifacts it
classifies; verify them by hand for every other one — an artifact no declared
`[[kinds]]` glob covers, and the artifacts of a kind the sweep reports skipped.

- No recorded invocation of it in the silence window (Silent) and no change to
  it in 90+ days (Stale).
- No consumer (NoConsumers — the slug is cited nowhere). For a rule the runtime
  loads through `paths:`, this counts citations and not loads: a rule read on
  every file it governs still shows none. Read `harnex session facts`
  `harness.rule_loads` before retiring one.
- Not a foundation artifact: the always-loaded rules (constitution,
  agent-conduct) and this one, which defines the loop. Removing one is the
  operator's explicit decision.

To retire one, delete it: git history keeps its text, and the commit body
records the retirement and its reason. Keep no archive in the tree — the
runtime reads `.claude/rules/` recursively, so a rule moved under it keeps
loading, and a copy anywhere else is one nobody reads. In the same commit,
remove the references to it from `CLAUDE.md`, the settings and other
artifacts, and any check of the artifact itself — a test that reads its file,
a hook that exists to quote it. A check of the behaviour it described stays:
a rule retired because a test already holds its invariant leaves that test as
the only protection.
