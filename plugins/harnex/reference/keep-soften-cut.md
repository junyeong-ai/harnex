# Keep, soften, cut — what earns a place in a harness

Every instruction is judged by one question: **what goes wrong without this
sentence**, for a current model, in this project. Keep it only when you can
name the failure. That a sentence is true, useful or said nowhere else is not
an answer.

## Keep

- What a session cannot find out in time: a decision the code does not show, a
  command that differs from the obvious one, a file that is generated.
- What is hard to undo or silent when it fails, however rarely it applies: data
  that is deleted, a check that passes without running, a setting ignored where
  it is written. How often a sentence is used is no measure of it.
- The mechanism, in a clause, where the instruction alone would be applied too
  widely or too narrowly.

## Cut

- What a current model does unprompted, such as reading a file before editing
  it or matching the code around it.
- What the formatter, linter or type checker already reports.
- What the reader can look up: a manifest, a directory listing, a `--help`.
- The argument for a decision already made and the history of how it was made.
  Those belong in the commit body.
- A finding or a notice that asks for nothing.

A sentence is whole or gone. Shortening one that should go leaves its cost and
loses its meaning.

## Soften — what a check may block

A check blocks only when a correct change cannot trip it: membership in a
closed set, a reference that resolves, a schema, a secret scan, a refused
command. Anything read out of prose or source by pattern has false positives,
so it advises, and it carries a way past. The same holds for a limit on length:
a long file is not a defect. What loads into every session is the exception,
because every session pays for it, so a budget over that may block.

State an instruction as narrowly as it is meant. A model takes "never" as
absolute and holds it against the operator's own request.
