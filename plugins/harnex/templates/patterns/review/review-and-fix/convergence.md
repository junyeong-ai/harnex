# When a review does not simply converge

Each section stands alone. Where one says stop, give the report of
[file: .claude/skills/review-and-fix/SKILL.md § Report], say what ended the review and
whether the rest of the change stands without the part at fault, and leave the
next step to the operator. Taking out a part the request asked for is theirs to
decide.

## A Blocker in lines an earlier fix wrote

Undo or simplify the earlier fix. Do not add a condition to it: a loop that
patches its own patches finds a new Blocker in every pass and never converges.
Record the undone fix as an `- attempted:` bullet under the finding it was for.

Where the new Blocker cites `judgment`, leave the fix in place and report the
two together.

Where no simpler fix holds, stop and report both findings side by side.

## A kind an earlier fix was meant to close

The earlier fix covered cases, and the cases share a seam it did not reach. Fix
it at that seam, add one check that covers the whole kind, and name the earlier
fix this one replaces.

Where the cases share no seam, stop and report the earlier findings of that
kind beside this one. Another fix for a single case would be the same fix
again.

## A Blocker still not fixed

Its fix broke the gate, could not be applied, or is a removal left to the
operator. Stop, without the final read if it has not run, and report the finding
with what was attempted or recommended.

## A final-read Blocker the evidence contradicts

Record `[refuted: <the evidence>]` on the finding. Fix and check the other
Blockers of the final read, then stop and give the operator the finding and
your refutation together. Do not ask that reviewer or another one to settle it:
that adds one more opinion to the same disagreement.

## More than one reviewer

Widen the one final read; do not repeat it. Pick what the change needs:

- **By area.** Each reviewer answers for one subsystem and still gets the whole
  diff, because what this split misses is the defect between two areas, such as
  a caller not updated with its callee.
- **By question.** Each reviewer gets different lenses, so that each looks for
  what another would not.
- **By provider.** An engine from another provider catches what models of one
  family miss together. Have it read `.claude/skills/review-criteria/SKILL.md`
  and `.claude/agents/reviewer.md` themselves, not your summary of them.

Tell none of them what another one filed. Put their findings in one list, and
test each against the code before acting on it. Name any reviewer that returned
no report.
