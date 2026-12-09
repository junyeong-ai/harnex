---
description: "Writes the design file for a change that someone other than its author must approve before it lands, or that lands across several commits: the problem, the decision with each rejected alternative, acceptance criteria and open questions, and nothing the work produces. The landing of its last work deletes the file."
when_to_use: "Use before starting a change that needs another person's approval before it lands or will land across several commits — \"write a plan\", \"plan this change\", \"draft the design for approval\" — and to revise a plan when its design or remaining work changes. Not for a change that lands at once with no approval step: that one is planned in the session, and its commits record it."
---

# Design plan

A plan is one file, `plans/<slug>.md`, for a change that someone other than
its author must approve before it lands, or that lands in more than one
commit. Any other change is planned in the session, in Claude Code's plan
mode, and recorded in its commit body.

Directly under its title, the plan carries one line:

```markdown
# <title>

Deleted by the commit that lands its last work.
```

A later session implementing from the file reads its exit there, without this
skill loaded.

A plan holds the design and nothing the work produces:

- **Problem** — what is wrong or missing, in terms an outsider can check.
- **Decision** — the approach, the files or modules the change touches, and
  each alternative rejected with the reason. The files it touches are the
  surface `design-review` reads its trigger against, and a plan naming none is
  a finding there.
- **Acceptance** — numbered criteria, each with the command or reading that
  answers it.
- **Open questions** — what the operator decides, asked before the work
  starts.

Progress, task lists, review findings, measurements and release steps stay
out. The session's task list, the review's report and the commit bodies hold
them, and a plan rewritten by every commit is a second copy of the code. Edit
a plan only when the design or the remaining work changes; a landing that
leaves part of the design unconstrained deletes that part.

The commit that lands the plan's last work deletes the plan, and git history
keeps it. Abandoning a plan deletes it too, with the reason in that commit's
body.
