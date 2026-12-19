---
paths:
  - ".claude/routines/**"
governs:
  concept: the scheduled harness tasks
  live_truth:
    - .claude/routines
---

# Routines — harness work on a date

- Commit a routine's work together with its next `when:`, and put the result in
  that commit's body, which is its only record. Count the next date from the
  last `when:`, not from the day the work landed, or the schedule slips each
  time.
- Keep in a routine's body only what the next run compares against, and replace
  it each time. An entry added per run grows without end.
- Give every routine a `when:`. One without it stops `harnex lifecycle routines`
  and the notice at session start for all of them.
