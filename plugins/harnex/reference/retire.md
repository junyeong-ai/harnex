# Retire — removing an element the operator decides against

The verbs are `drop-hook <command>` and `drop-rule <path>`. For anything else, a
skill, a permission rule or a rule that should be shorter, report what the facts
show and leave the edit to the operator.

## Every verb

1. Run `harnex session facts --project <project>`. Without the scope a row adds
   up every project on the machine, and projects scaffolded alike run the same
   hook command.
2. Show the evidence the verb's section names, with the limit it states. Never
   call an element useless: the transcript records what it cost and not what it
   prevented.
3. Stop until the operator says to remove it. Evidence alone removes nothing,
   and the reason is theirs to give.
4. Find the one entry. With none, or more than one, report that and stop.
5. Remove only what harnex owns
   ([file: SKILL.md § Invariants (every mode)]). For anything else, say where it
   lives; a hook in `~/.claude/settings.json` is always the operator's to edit.
6. Commit the removal alone, with the evidence and the operator's reason, in
   their words, in the body.

## `retire drop-hook <command>`

The evidence is the hook's row in `harness.hooks`: `runs`, `total_ms` and
`stops_with_prevention`.

- `hooks` holds what ran at a Stop event. A hook on any other event has no row,
  however often it ran. Without a row there is no evidence: say so and stop.
- `stops_with_prevention` is zero for every hook that reports rather than
  blocks, a working gate among them.
- `total_ms` includes a child the hook started with `&` until that child closes
  the output it inherited. Read the command: redirecting the child returns that
  time without a removal.

The facts give the command as the runtime rendered it: the entry's `command`, and
its `args` after it, joined by spaces. Compare each settings entry, rendered the
same way, for exact equality. Never loosen the comparison to find a match, since
a near match removes the wrong hook. A hook that matches nothing may come from a
plugin or from the user's settings.

## `retire drop-rule <path>`

The evidence is that no row of `harness.rule_loads` lists the rule among its
`paths`. Compare the part of each path from `.claude/rules/` on, so that a load
from another checkout counts.

- When no rule of this project is in any row, the window never saw the project
  and every rule would look unused. Say so and stop.
- A session in a worktree outside the project directory is not in the scope. When
  `git worktree list` names one, take its facts too before you call the rule
  unloaded.
- A path-scoped rule loads only when a file it governs is read. Name the
  project's rules that did load, so the operator can see whether the window
  touched this one's files at all.

After the removal, grep for the rule's name and remove what still cites it.
