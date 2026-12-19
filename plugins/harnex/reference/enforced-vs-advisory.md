# Enforced vs advisory (the organizing principle)

- [Enforced surfaces](#enforced--deterministic-non-bypassable-by-the-model)
- [Advisory surfaces](#advisory--shapes-behavior-no-guarantee)
- [Placement rules](#the-rule-harnex-generates-by)
- [Stages](#which-stage-refuses-what)
- [Unmeasured results](#unmeasured-is-not-passed)
- [Freshness gates](#the-advisory-class--freshness-gates-findings-never-do)
- [Generated harnesses](#what-this-means-for-a-generated-harness)

The single axis that decides where a guardrail belongs. Quality scales across
many different developers only through the enforced layer — it is the only
thing that survives a confused, careless, or adversarial agent turn.

## Enforced — deterministic, non-bypassable by the model

| Surface | Why it holds |
|---|---|
| **Hooks** (PreToolUse / PermissionRequest exit 2 or `permissionDecision: deny`) | Run as the client at lifecycle events "regardless of what Claude decides." The only block that a reasoning model cannot talk itself past. |
| **`permissions.deny` / `ask` / `allow`** | Client-enforced; deny wins, first match, merges across scopes. |
| **Managed settings** | Highest precedence, cannot be overridden; org floors (`allowManagedPermissionRulesOnly`, `disableAllHooks`, `strictPluginOnlyCustomization`). |
| **Sandbox** | Filesystem/network isolation for Bash, enforced by the OS on every process a command starts — the only layer that bounds what a shell command writes, so where the enforcement-floor pattern is installed, the floor's Bash half is held in `sandbox.filesystem.denyWrite`. It holds only in a session the sandbox runs in. |

## Advisory — shapes behavior, no guarantee

| Surface | Reality |
|---|---|
| **CLAUDE.md / `.claude/rules/`** | Delivered as a user message after the system prompt — "no guarantee of strict compliance." |
| **Skills** | Instructions + `allowed-tools` pre-approval (grants, not restricts). |
| **Auto-memory** | Model-written notes. |

## The rule harnex generates by

1. **Must-happen → enforced.** Anything that must occur at a point in the
   loop (format-on-edit, block `rm -rf` / secret read, scan before commit)
   becomes a hook or a `permissions.deny` rule — never a CLAUDE.md sentence.
   The memory doc itself redirects: "write it as a hook instead."
2. **Guidance → advisory, minimal, path-scoped.** Architecture intent,
   conventions, where-things-live go in short CLAUDE.md + `.claude/rules/*.md`
   with `paths:` frontmatter so each developer's context stays lean.
3. **Workflow → skill.** Repeatable multi-step procedures (the harnex modes
   themselves) are skills: the body costs nothing until invoked, while the
   description is in every session's listing unless
   `disable-model-invocation: true`, which a side-effectful flow sets.
4. **A declared control names its computer.** A cap, floor, threshold, or
   convergence criterion stated in prose is an intention until something
   computes it — a hook, a test, a validator, or a recorded count the next
   step must read before proceeding. State the computer beside the control;
   one with no computer is a lesson for the commit body of the change that
   met it, not a rule. The review loop names its own: a fix lands only where
   an authority other than the loop confirms the finding, and convergence is
   the verdict of a fresh-context reviewer over the whole change. And the computer decides
   what a control can be: a count of passes bounds nothing a reviewer finds,
   so a review loop returns to the operator on where its findings land, never
   on how many passes ran.

## Which stage refuses what

An enforced check belongs at the latest stage that can still undo what it
finds, because each earlier one charges its cost to every write or commit that
had nothing wrong with it.

- **A write is judged by where it lands, never by what it holds** — a frozen
  file, a path outside the project. A content check there runs on every edit,
  reads a change that is half made, and never sees what a shell command wrote.
- **A commit refuses only what no later commit can repair**: a secret, which
  the history keeps. The next commit repairs format, lint, types and tests, and
  checking them on every commit makes each one wait.
- **One later stage owns the rest**, and refuses when it cannot reach a
  verdict: CI on the branch that lands. A check with two owners drifts between
  them, so an earlier copy of it only informs.

A project with no CI has no such stage. Its commit owns the checks that finish
fast enough to wait for, through `hooks/pre-commit.d/`; a slower one is a
command the project documents, and the report says that nothing enforces it.

## Unmeasured is not passed

A gate reports what it measured, and the answer it must never invent is the one
it did not reach. Inventing a pass is the dangerous direction, because zero
findings across a corpus the gate never opened is byte-identical to zero across
one it read closely and the reader takes the stronger claim; inventing a
finding is the same error facing the other way, and costs whatever acting on it
costs.

Failing open is not this. A gate may decline to run — an absent scanner, a
named hatch the operator set — and stay honest by saying so where the operator
reads. What it may not do is decline silently, in the shape of a verdict.

Give the answer a name in the type rather than a caveat in the prose around
it. Every enforced surface harnex ships names its own:

| Surface | The answer it refuses to invent | What it says instead |
|---|---|---|
| `lifecycle retire` | silence inferred from a record that could never have named the artifact | `unmeasured`, which fires no signal |
| `hooks/pre-commit` | a secret scan that failed, exiting like one that found a secret | a code of its own for findings, so a failure is `unjudged` rather than a finding |

Two shapes produce it, and a generated gate is worth checking against both. A
**default standing in for a measurement** — an empty configuration read as
"yes", an absent record read as zero — decides on the reader's behalf and
tells them nothing. A **read that came back short** — a directory absent for
some reason other than emptiness, a record the scan's own filter skipped —
shortens the result instead of failing, so the count is smaller than the
corpus and nothing marks the difference.

## The advisory class — freshness gates, findings never do

Between the two tiers sits the measurement neither can hold: expensive,
stochastic, or judgment-shaped (a contrast audit, a behaviour eval, a
performance snapshot). Gating on its findings absorbs its flakiness into the
gate; leaving it advisory prose lets it silently rot. The resolution inverts
what gates: **the advisory never blocks — the freshness of its basis does.**

- The project's own instrument measures; `harnex evidence record --id <id>`
  writes the baseline with content digests of the declared inputs and of the
  instrument itself. The residual is stated, not implied: only in-tree
  content is identity — an engine that shells out to an npm or system
  binary re-points with no tree diff, so declare its lockfile or version
  pin beside it, and an out-of-tree instrument is outside this basis
  entirely.
- `harnex check` asks only "does the evidence still describe its inputs" —
  a moved digest, a moved instrument, a moved declaration, or no recording
  at all (`advisory-unmeasured` — never a fabricated zero) is the finding.
  It never asks "did it get worse"; the payload is the project's to judge.
- `--unattended` (a push gate, CI) gates staleness only where the entry
  declares `unattended_remeasure` — a push gate may only block on drift the
  pusher can clear in the same sitting.
- An advisory's own findings enter reports with a disposition, not a
  severity: `mention` (say it where the operator reads) or `route` (hand it
  to its named reader). A disposition is not a soft severity — it names the
  reader instead of ranking the alarm. This is report vocabulary the prose
  holds; nothing in the oracle reads the payload, by design.

Declared under `[[evidence.advisories]]`; the baseline is a committed
`evidence/<id>.json` the schema of which is closed.

## What this means for a generated harness

- The enforced tier is the part that genuinely equalizes quality across a
  team of vibe-coders. Generate it correctly and language-appropriately
  (formatter hook, secret-deny block, destructive-op deny, hook-wrapper
  routing) — this is the highest-leverage output.
- Do not encode an enforcement intent as advisory prose and call it done. A
  "always run lint before committing" line in CLAUDE.md is not enforcement; a
  pre-commit hook is.
- Do not over-fill the advisory tier (see keep-soften-cut.md): every line is a
  recurring per-session token cost and a context-rot contributor.
