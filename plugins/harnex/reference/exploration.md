# Exploration — what the project already enforces

## The enforcer sweep

Noticing four invariants in a repository that runs thirty gives a harness that
looks finished and covers a corner of the project. List every entry of each
source before judging any:

| Source | What to list |
|---|---|
| CI workflows | every job, and every step that runs a project script |
| Task runner and package scripts | every target that checks, and the ordered chain an aggregate gate expands to |
| Git hooks and hook managers | every hook, and whether `core.hooksPath` points at them |
| Lint configuration | every rule set to error, and every disallowed symbol |
| Structural tests | every test that enumerates members, pins a name, holds two representations in sync or asserts a boundary |
| Closed vocabularies in source | every enum, registry or allowlist with an exhaustive match or a round-trip test |
| Generated files | every check that regenerates and compares |

Report the count: `N enforcers; M named by a rule; N−M not, each with its
reason`. Without a total, a sweep that stopped early reads like a complete one.

Three reasons leave one out of a rule: the formatter, linter or type checker
reports it as the edit is made; a rule already names it; or nothing in the tree
enforces it. The last is the operator's to judge, so report it.

Write one rule for each decision the project made, not one for each enforcer:
three audits guarding one contract are one rule that names three enforcers.
