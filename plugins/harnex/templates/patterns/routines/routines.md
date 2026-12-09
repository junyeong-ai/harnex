---
paths:
  - ".claude/routines/**"
governs:
  concept: the scheduled harness tasks
  live_truth:
    - .claude/routines
---

# Routines — recurring harness work on a cadence

A routine is a file under `.claude/routines/`: frontmatter schedules it,
`prompt:` is the work addressed to whichever session picks it up, and the
body holds what the next tick compares against. `harnex lifecycle routines`
answers where each stands today; the SessionStart hook surfaces what is
overdue, so a session opens knowing what the harness is owed.

## The contract

- **The commit that does a tick's work is its record.** Set the next
  `when:` by hand in that commit and carry the result in its body: git keeps
  every tick, so a tick writes no file of its own. A date derived from when
  the last run happened to land drifts the cadence toward slippage.
- **Replace the body each tick; never append to it.** It holds only what
  the next tick must compare against. An appended entry per tick grows
  without end, and the history is already in the commits that set `when:`.
- **Overdue never gates.** Schedule state surfaces at session start and in
  the query; it is deliberately not a `check` finding, because a gate whose
  verdict moves with the clock alone fails a tree nothing changed.
- **Retire a routine by deleting its file.** Give the reason in the
  deleting commit's body; git history keeps its text.
- **A routine with no `when:` fails.** `check` fails it under the
  `[validate.routines]` section in `harness.toml`, and `harnex lifecycle
  routines`, the SessionStart hook with it, refuses to read the schedule
  while it is there, whatever `harness.toml` declares. One installed and
  never given its first tick is never due, so nothing else would name it —
  give it a date or delete it.
