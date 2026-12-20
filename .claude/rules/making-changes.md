# Making a change

Where they pull apart, correctness for every valid input comes first, then the
mechanism this repository or its ecosystem already uses, then simplicity.

Change what was asked and what it directly requires. Propose an adjacent
improvement instead of making it.

Write identifiers, comments, rules, technical documents and toolkit messages in
English. Preserve user text and multilingual fixtures. Localize page copy only
by an explicit locale.

Surface a failure; never hide a wrong state behind a fallback, a default or a
swallowed exception. Never bypass a gate, skip validation or delete coverage to
make a change pass.

## Verification

For a guard claiming something cannot happen, introduce that violation, observe
the test fail, then restore it. Verify the same test passes before the mutation:
a compilation failure or a rejected runner argument proves nothing about the
guard. Mutate each independently guarded member separately, and run a valid
input through the same harness to check for false positives. A behavior assertion
already proves its result and needs no mutation.

Test what harnex leaves for a later release or another program to read, such as a
saved baseline, from the text a release wrote. A test that writes and reads it
with one build passes whatever either side changes.

## Commits

Keep each decision revertible. Remove what a change replaces and update its
consumers in the same commit, with no compatibility shim.

A consumer installed outside this repository — a generated hook arm — cannot
change with it. A change that consumer meets keeps it working or makes it fail
loudly, never silently.

Say in the commit body when a change moves an external contract: public API,
schema, config, CLI, or what a gate reports on unmodified input.

- A break ships in a minor release, because under `0.y` the minor is the
  compatibility boundary, as Cargo reads it. The `[meta] harnex_version` harnex
  ships is a lower bound alone, so a project meets a break the day its machine's
  binary moves: make the break a finding or a refusal that names what changed.
- An addition that leaves every gate's verdict on unmodified input standing
  ships in a patch, and so does a correction: a newly detected pre-existing
  defect. `.claude/skills/release/SKILL.md` owns the patch exception for
  withdrawing a regression already shipped.
- A command that loads no `harness.toml` — `audit`, the floor tripwire — runs
  whatever range a project declares, so a generated arm that calls one is the
  consumer above.

For a defect, a boundary or a shared-state change, the body records the root
cause, the sites it covers and what verified it.
