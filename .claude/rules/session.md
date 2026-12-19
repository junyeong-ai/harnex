---
paths:
  - "crates/harness-core/src/session/**"
  - "crates/harness-cli/src/commands/session.rs"
governs:
  concept: transcript reading
  live_truth:
    - crates/harness-core/src/session
---

# session — reading Claude Code's own transcripts

Each module's doc argues what it refuses. Read it before changing the behaviour
it argues for.

An upstream string — a prompt source, a record subtype, a tool name, an input
key — is a guess until transcripts show the runtime writing it. Its doc comment
states the runtime behaviour it stands for, not a count taken on one machine's
transcripts. A signal the runtime writes on only part of a population is
published as a floor, and named for that.

## Invariants a change can break silently

- **A transcript's own order is authoritative; its timestamps are not.** A
  record can carry a timestamp earlier than the one before it, so
  `interleave_by_time`
  ([file: crates/harness-core/src/session/mod.rs :: fn interleave_by_time])
  never reorders within one file. Sorting the concatenation looks equivalent and
  is not.
- **One rule decides whether a rate can be compared.** `diff` withholds on
  `Measurement::supports`
  ([file: crates/harness-core/src/session/baseline.rs :: pub fn supports]) and
  `baseline save` discloses by it; a second copy of the floor check still
  returns plausible answers.
- **Coverage counts the window, not the file.** `read_transcript` applies
  `since` and `project` before counting, because `require_coverage` gates on the
  ratio coverage publishes.
- **One word, one meaning across the envelope.** `authored` in
  `Coverage::user_turns_by_authorship` and `PromptFacts::authored_turns` are the
  same population.
- **Verbatim operator content is opt-in.** Prompt text, and the input of a
  refused call, appear only under `with_text`. A harness element's own name is
  not operator content.
- **`serde_json` is `preserve_order` here**, pulled in by `schemars`, so a
  `Value` serialises in insertion order. Canonicalise before using one as a map
  key, as `canonical`
  ([file: crates/harness-core/src/session/harness.rs :: fn canonical]) does.
- **A commit is a floor, not a count.** The runtime attaches `gitOperation` to
  some commits and not others, so anything denominated in commits reads high;
  `repository.authored_in_span` reports what it is a floor against.
- **Never pipe stdin to a subprocess that also writes stdout.** Both sides block
  once the child's output fills the kernel buffer. The query that needs stdin
  passes it as a file
  ([file: crates/harness-core/src/session/repository.rs :: fn stdin_query]).
- **A name already written to a ledger keeps its meaning.** `SessionMetric`,
  `InterventionKind` and `CommitFate` are read back by later builds, so renaming
  one orphans every baseline that holds it.

Nothing here scores a prompt, names a cause or identifies a turn by its wording.
Judging is the judge's ([file: plugins/harnex/agents/session-judge.md]).
