# Regenerate — the managed regions, against the current templates

Read § Hooks and § Settings of [spec-facts.md](spec-facts.md), verified against
the live docs where a managed entry depends on them — the case a frozen binary
cannot serve — and language-matrix.md § Detection fingerprint for the stacks
present.

For each file with sentinel markers:

1. Read the existing file. Extract project-authored regions (everything
   outside managed sentinels).
2. Render the managed regions fresh from the current template + language
   profile.
3. Write the file back with project-authored regions preserved verbatim.

For `.claude/settings.json`: re-derive only the harnex-owned ENTRIES
([file: SKILL.md § Invariants (every mode)], invariant 6, names them) and
MERGE — never drop an entry harnex did not
author (operator `extend` additions and incumbent hand-rolled entries must
survive). On a conflict (an incumbent entry occupies a base slot with different
content), surface it for operator review rather than overwrite. Preserve every
other top-level key (`autoMemoryEnabled`, `skillOverrides`, `env`, etc.).

Report what changed and why.
