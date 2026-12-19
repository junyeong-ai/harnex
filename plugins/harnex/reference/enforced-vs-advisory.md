# Enforced or advisory — where a guardrail goes

| What it is | Where it goes | What it guarantees |
|---|---|---|
| must hold at a tool call, a commit or a merge | `permissions.deny`, a hook, or CI | holds whatever the model decides |
| must hold over what a shell command writes | `sandbox.filesystem.denyWrite` | holds in a session the sandbox runs in, and in no other |
| guidance about some files | a rule with `paths:` | none: it shapes what the model does |
| a procedure | a skill | none, and it costs nothing until it runs |
| a measurement too slow or too variable to gate on | `[[evidence.advisories]]` in `harness.toml` | that its recorded inputs have not changed |

A control stated in prose names what computes it: a hook, a test, a validator,
or a recorded count the next step reads. Without one it is an intention, and
the next reader takes it for a guarantee.

## Which stage refuses what

Put a check at the latest stage that can still undo what it finds. An earlier
one charges its cost to every write or commit that had nothing wrong with it.

- **Judge a write by where it lands**, never by what it holds. A content check
  there reads a change that is half made, and misses what a shell command
  wrote.
- **Refuse a commit only for what no later commit can repair**: a secret, which
  the history keeps.
- **Leave the rest to one later stage**, CI on the branch that lands. A check
  with two owners drifts between them, so an earlier copy only informs.

A project with no CI has no such stage. Put the checks fast enough to wait for
in `hooks/pre-commit.d/`, and report that nothing enforces the slower ones.

## Unmeasured is not passed

A generated gate that could not reach a verdict says so in its own words, never
as a pass and never as a finding. Check each for the two shapes that invent
one: a default standing in for a measurement, such as an absent record read as
zero, and a read that came back short, such as a directory that was missing
rather than empty. `templates/common/git-hooks/pre-commit` is the model: a scan
that failed and a scan that found a secret carry different exit codes.
