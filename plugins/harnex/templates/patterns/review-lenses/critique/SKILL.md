---
description: "Reviews a change in a fresh context and returns findings. Edits nothing."
when_to_use: "Use when asked to audit, critique or review a change without fixing it. Takes a path, a glob or a revision range, and with none the uncommitted work. A request to fix as well goes to the review skill."
argument-hint: "[<path> | <glob> | <base>...HEAD]"
context: fork
agent: reviewer
background: false
---

Review the change the argument names, resolved as
[file: .claude/skills/review-lenses/SKILL.md § Scope] says, and return your
report.
