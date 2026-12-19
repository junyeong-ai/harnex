---
paths:
  - "harness.toml"
  - ".claude/settings.json"
governs:
  concept: the enforcement-surface freeze and the hook-bypass tripwire
  live_truth:
    - harness.toml
    - .claude/settings.json
---

# Enforcement floor — the files that define the gates are frozen

Fix a failing gate at its cause, never by weakening what it checks.

- Frozen against the edit tools: `harness.toml`, `.claude/settings.json`,
  `.claude/settings.local.json`, and the paths `[guard.floor] protected_paths`
  names. Add a path there together with the `sandbox.filesystem.denyWrite` entry
  that `harnex check` then asks for.
- Only the sandbox holds a Bash command to the freeze, and only in a session it
  runs in. Where it does not run, do not write a frozen file through Bash. Where
  it does, a checkout or a merge that has to rewrite one is the operator's to
  run.
- When changing a frozen file is the work itself, ask the operator. They open it
  with `HARNEX_ALLOW_FLOOR_EDIT: "1"` in the `env` of
  `.claude/settings.local.json` in the main checkout, where a linked worktree
  reads it too, and remove it afterwards. Never set it yourself: while it stands,
  a notice on each edit is the only sign that the freeze is open.
