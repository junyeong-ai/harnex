---
description: "Writes plans/<slug>.md, the design of a change that someone other than its author must approve before it lands, or that lands across several commits. The file holds the design alone and is deleted when its last work lands."
when_to_use: "Use before starting such a change (\"write a plan\", \"draft the design for approval\"), and again when its design or remaining work changes. A change that lands at once with no approval step is planned in the session, and its commits record it."
---

# Design plan

Write one file, `plans/<slug>.md`. Put this line directly under its title,
where a later session that implements from the file sees when the file ends:

```markdown
Deleted by the commit that lands its last work.
```

The file holds four sections:

- **Problem**: what is wrong or missing, in terms someone outside the work can
  check.
- **Decision**: the approach, the files or modules it touches, and each
  alternative rejected with the reason.
- **Acceptance**: numbered criteria, each with the command or the reading that
  answers it.
- **Open questions**: what the operator decides. Ask them before the work
  starts.

Keep progress, task lists, review findings, measurements and release steps out
of it. The session's task list, the review's report and the commit bodies hold
them, and a plan that every commit rewrites is a second copy of the code.

Edit the plan only when the design or the remaining work changes. When part of
the work lands, delete what the rest no longer depends on.

An approval covers the text that was shown and nothing written since. Record one
in the body of the commit it lets through: who gave it, in their words, and
which version of the plan they read. What you decided in someone's place is
recorded as your decision, never as their approval.

The commit that lands the last work deletes the file, and git history keeps it.
Abandoning the change deletes it too, with the reason in that commit's body.
