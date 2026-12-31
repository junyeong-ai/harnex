# Reading the texts

`harnex check` proves that a marked claim resolves, not that the sentence around
it is true or still needed.

1. **Choose the texts**: what the operator named, or else every `CLAUDE.md`,
   `AGENTS.md`, rule, skill, agent and output style, with no sample and no
   ranking, and the documents a work pass found growing. A sentence wrong for
   months stands in a file edited yesterday, and one text contradicts another
   only for a reader of both. Where they are more than one reader holds, give an
   agent the texts of one area with steps 3 and 4, and check what it finds at its
   source before you act on it.
2. **Walk the whole before the parts.** Follow a few real tasks through the
   texts in the order a session meets them: a one-line fix, a feature, a review
   that finds something. Where a task reads one thing twice, meets two answers,
   finds none or loads what it does not need, move or merge there first.
3. **Read each text from first line to last against what it describes**, and
   open every file it names.
4. **Judge each sentence by what goes wrong here without it.** Correct what is
   false, keep one of two that say the same, and delete one without which nothing
   does: what a model now does unasked, what the code or a command's output
   shows, how a rule was arrived at. What models do unasked changes with each
   one, so read the prompting guide of the maker of those in use, not your memory
   of it.
5. **Remove what is unused**, as the rule's section on retirement says.
   `harnex lifecycle retire` judges only the kinds in `kinds_processed`. Judge
   by hand every artifact no such kind covers and every one of a kind in
   `kinds_skipped`, and give that entry's reason as the limit of the judgment.
   Refused for want of a `[lifecycle]` section, or with the `retire-no-kinds`
   warning, it judged nothing, which does not say that nothing is ready to go.
   Delete a document that no longer binds rather than archive it or mark it as
   old: git keeps it, and a search takes whatever it finds for current. A kind
   the project ends otherwise, such as a decision record it supersedes, ends
   that way.
6. **Follow what left.** Search for the name of each text that went or moved. A
   duty it alone stated goes first to the text that should own it.
