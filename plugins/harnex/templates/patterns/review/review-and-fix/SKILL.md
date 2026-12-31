---
description: "Reviews a change and fixes the Blockers an authority other than the reviewer confirms, pass after pass until one fixes nothing, then has a fresh reviewer read the whole change. Edits files."
when_to_use: "Use when asked to review and fix, or to converge a review. Takes a path, a glob or a revision range, and with none the uncommitted work. A request for findings without edits goes to the review skill."
argument-hint: "[<path> | <glob> | <base>...HEAD]"
allowed-tools: Read Edit Grep Glob Agent Bash(git diff *) Bash(git log *) Bash(git rev-parse *) Bash(git status *)
---

# Review and fix

Invoke the `review-criteria` skill first. It defines the scope, the lenses, what
a Blocker is and what a finding may cite.

Until the review ends, edit only to fix a finding. Other work gives every next
pass something new to read, and the loop does not end.

## A pass

1. Read the files in scope, put each lens to them, and file what stands.
2. Fix the Blockers that cite an authority, once you have seen it confirm them:
   the rule's text read, or the lint, test, gate or command run. Edit nothing
   for any other finding: a `judgment`, a Major, a Minor and everything under
   `Pre-existing` are reported.
3. Make the smallest fix that removes the cause, since nobody has reviewed what
   a fix adds:
   - Where this change added the part that holds the defect, and the request
     shows that nobody asked for it, take that part out with every use of it in
     the change. Nothing else relies on it yet, and what is gone cannot fail
     again.
   - Otherwise correct the one place that decides the behavior, or cut back a
     text that promises more than the code is for. Do not take out a function,
     an option, a behavior or what an interface promises its callers, because
     what else relies on it is not all in the tree. Where that is the better
     repair, leave the finding open and recommend it.

   Fix every site of the cause that the change introduced or set out to fix: the
   callers, the sibling branches, the other spellings of the same condition. A
   fix for the one case the finding shows comes back in the next pass, one case
   over. List the sites as a `- sites:` bullet under the finding, and a site
   that had the defect before the change under `Pre-existing`. Leave code that
   only looks alike.
4. Prove each fix by what confirmed the finding, the command run again or the
   rule read against the result, and record what it showed. Keep a test only
   where a later change could bring the defect back and no type, gate or test
   would notice: an assertion in the test that already exercises the contract,
   or a new test where none does. Assert the contract and not the edit, or the
   next refactor deletes the test with the line.
5. Run the fast gate. Undo a fix that breaks it by reversing your own edit,
   never with git: the same file may hold the operator's uncommitted work, and
   git cannot tell the two apart. Record
   `- attempted: <what you tried> — broke <gate>` under the finding, and do not
   try that fix again.
6. Read next only what these fixes touched: the files they edited, the callers
   of any declaration whose signature or behavior changed, and the instructions
   that go with those files.

<!-- harnex-fill: the fast gate command step 5 runs — name it here and grant
     it in allowed-tools above -->

End each pass with every finding so far and what became of it, so that a
compaction between passes loses none.

Keep going while passes fix something. There is no limit on their number. When
one fixes nothing, go to the final read.

## When a pass does not go this way

Read the matching section of [convergence.md](convergence.md) when one of these
happens:

- A Blocker is in lines an earlier fix wrote.
- A Blocker is of a kind an earlier fix was meant to close.
- A pass fixes nothing while a Blocker that cites an authority, from any pass,
  is still not fixed.
- The evidence contradicts a Blocker the final read filed.
- The operator asks for a deeper review, or the change is too large for one
  reviewer to read whole.

## The final read

Start these two together, and wait for both before the next fix:

- **One `reviewer` agent over the whole change**: every file the scope named
  and every file a fix touched. Tell it which files, how to see the whole diff
  with your uncommitted fixes in it, and what the change was asked to do, in the
  words of the request. Tell it nothing about what you found
  or fixed, or it repeats your view. Spawn it without a `name`: its final
  message then comes back on its own, and a named agent's does not.
- **The full gate**, the one CI or the landing step runs. A failure here is a
  finding that cites that gate.

<!-- harnex-fill: the full gate — the command CI or the landing step runs —
     named here and granted in allowed-tools above, or "none beyond the fast
     gate" -->

A report without a `VERDICT:` line is a review that did not run, not a clean
one. Spawn the reviewer once more. If no report comes back again, end with
`Final read: unavailable — <reason>`, and do not count your own reading in its
place.

Take the findings of both through the same steps as a pass, and check the fixes
with passes over what they touched. Where a fix followed the full gate, run
that gate again, since its result was for an earlier state. The review ends
there. Do not have the whole change read a second time: each whole read finds
Blockers at about the rate of the one before, so repeating it until one comes
back clean stops by chance. Another is the operator's decision.

## Report

Open with whether the review converged. It converged when the final read and
the full gate both ran, and every Blocker that cites an authority, from them or
from any pass, is fixed. Otherwise say which of these failed.

Then give:

- the Blockers that cite `judgment`, which are the operator's to decide;
- every other finding from every pass, each with what became of it:
  `[fixed: <what proves it>]`, `[refuted: <the evidence>]`, its `- attempted:`
  line, or open. A finding that is merely missing reads as fixed;
- how many passes the change took, those of an earlier review of it included.
  Where `[trend] review_trailer` in `harness.toml` names a trailer, the commit
  that lands the change carries the number in it;
- `Final read:` and `Full gate:` with their results, and any fix made after the
  final read, with the pass that checked it;
- the state that was reviewed, from `git rev-parse HEAD` and
  `git status --short`, because a later change is outside this review;
- anything in scope that was not read, and why.
