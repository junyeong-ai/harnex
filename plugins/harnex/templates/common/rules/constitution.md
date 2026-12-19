# Constitution

<!-- harnex-managed:start constitution-articles -->
## I. What must hold is enforced, not written

Secrets, destructive operations, formatting and the end of a session are held
by `permissions.deny` and the hooks in `.claude/settings.json`, and by
`hooks/pre-commit`. Read those files for what is blocked. CLAUDE.md and rules
shape behavior and guarantee none of it, so a constraint that must hold becomes
a deny rule or a hook, never a sentence.

## II. Defaults bend; the floor does not

Review depth, check-in cadence, fan-out and worktree isolation are defaults:
an explicit instruction changes them. What this project enforces is the floor:
it bends for nobody and moves only through break-glass, recorded.
<!-- harnex-managed:end constitution-articles -->
