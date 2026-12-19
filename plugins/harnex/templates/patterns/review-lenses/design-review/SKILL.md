---
description: "Tests each decision of a design document against the tree before anything is built from it, in a fresh context. Edits nothing."
when_to_use: "Use when asked to review a design or plan document. Use it unasked before building from one that spans more than one module, moves a contract, schema, public API or config key, changes `.claude/**`, a hook or a gate, conflicts with a loaded rule, or does not say what it touches. Takes the document's path."
# <!-- harnex-fill: add this project's own signals to when_to_use above — a migration surface, an auth or tenancy path, a generated file — then delete this line -->
argument-hint: "<design document path>"
context: fork
agent: reviewer
background: false
---

Review the design document the argument names. Nothing is built from it yet, so
a wrong decision that passes here is found only after it is built.

Take each decision as wrong until something you read or run shows that it
holds. Open the code it relies on, or run a small check. Agreeing with the
document's own reasoning verifies nothing. File every decision you could not
establish, as a Major unless a witness shows it wrong.

After your close, end with one more line:

- `Design review: proceed` when you read the document and no Blocker stands.
- `Design review: block — the operator decides whether a revision is reviewed again`
  otherwise.
