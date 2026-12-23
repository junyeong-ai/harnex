---
paths:
  - "crates/harness-cli/src/**"
  - "crates/harness-core/src/envelope.rs"
governs:
  concept: the JSON envelope contract every command emits
  live_truth:
    - crates/harness-core/src/envelope.rs
    - crates/harness-cli/src
---

# JSON envelope

A CLI handler writes success through `commands::write_envelope_success`, or
`write_envelope_success_warned` where the command succeeded and the operator is
owed something anyway — a result that is correct and cannot yet be used. An
error flows up as the typed `Error`, and `main` writes it. Never write prose to
stdout.

Stderr carries no contract but three lines: `ask serve` writes `serving <url> for
<n> minutes` the moment it serves, since its envelope arrives only when the wait
ends and a `--no-open` caller reads the address there, `guard floor` writes the
reason of a Block, where the runtime reads it, and `probe open --raw` ends with
the copy's path where `prepare` ran.

## Commands that write something else

These are the only ones. Do not flag them as violations, and extend this list
with any new one:

- `export schema <t> --raw` and `completions <shell> --raw` write the bare
  artifact for committing to disk or sourcing.
- `context read --raw` writes one page as text, because an agent reads it in its
  command output, where an envelope would be one escaped line.
- `probe open --raw` writes the copy's path as one line, before `prepare` starts,
  so a shell can take it and an interrupted install leaves it known.
- `guard floor` speaks the PreToolUse hook contract: a Block exits 2 with its
  reason on stderr, a skip or a grant writes one `{systemMessage,
  suppressOutput}` object, and a plain allow writes nothing.
- `guard deliver` speaks the same contract and always exits 0: a delivery writes
  one `{hookSpecificOutput: {hookEventName, additionalContext}}` object, a skip
  the operator can act on writes one `{systemMessage, suppressOutput}` object,
  and anything else writes nothing.
- A `guard` invocation that does not parse writes one `{systemMessage,
  suppressOutput}` skip notice and exits 0. The runtime reads a hook's exit 2 as
  a Block, so the error envelope's exit 2 would let an arm and a binary that
  disagree refuse every tool call, or keep a session from stopping.
