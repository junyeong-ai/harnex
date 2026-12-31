# Why work slows

1. **Read what the last pass changed**, before any new count:

   ```bash
   git log --grep '^Expected-Effect:' --format='%h %cs%n%B'
   ```

   Look in step 2 for each effect that fell due since the newest of these
   commits; the pass that made it read the earlier ones. A change that did not
   have its effect is taken back or replaced, never joined by a second one.
   Where an effect is still to come, leave that place alone, or neither change
   can be read.

2. **Count the weeks since.** `harnex trend` reads them from git. Where
   `harness.toml` has no `[trend]`, write one, whose keys
   `harnex export schema config --raw` describes, and show the operator which
   files each group is to hold.

   | Question | Count |
   |---|---|
   | Do reviews end? | `passes`, and the `longest` of each week, beside how many landings are `unrecorded` |
   | Do tests grow faster than the code they test? | the `bytes` of the two groups, side by side |
   | Do instructions or documents pile up? | their `bytes`, and `files` where a limit on one file only splits it |
   | What does the operator keep correcting? | the candidates of a `/harnex:measure --project` report, which only the operator can run |
   | What does the work keep teaching? | the lessons in the commit bodies of those weeks, each searched for in the whole history with `git log --grep`, where the first sighting may be older and worded otherwise |

   <!-- harnex-fill: what a change waits for here — the slowest CI jobs or
        gates, and the command that lists their times — as one more row, or
        delete this comment -->

   Without `review_trailer` no review is counted. Where the project reviews its
   changes, propose the trailer and the step of its review procedure that writes
   it, and count what its own records show until then.

   One deletion or one long branch can make a week, and the last week is
   usually unfinished. A jump at one merge may be a `git pull` that was pushed:
   its merge took in what others had landed, and the weeks before it show the
   puller's work alone. Name what made each jump before you call it a trend.

3. **Take the one cost that hurts most and read its cases whole**: the longest
   reviews, the tests the last weeks added, the documents that grew. A count
   says where to look and never why. Where nothing got worse and nobody
   complains, stop here and report it.

4. **Change the one place that causes it**, and take out before you add. A cap
   on passes, tests or documents hides the cause. A test leaves only after you
   put back each fault it catches and saw something that stays refuse it, since
   its name does not say what it catches.

5. **Land that change alone**, since two at once cannot be told apart, and end
   its commit with the effect the next pass is to look for:

   ```
   Expected-Effect: <the count> <falls | stops growing> by the week of <Monday>
   ```
