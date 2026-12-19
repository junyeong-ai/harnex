---
paths:
  - ".claude/lenses/**"
  - ".claude/skills/review-lenses/**"
  - ".claude/skills/review/**"
  - ".claude/skills/critique/**"
  - ".claude/skills/design-review/**"
governs:
  concept: where the review procedures live and what a lens file declares
  live_truth:
    - .claude/lenses
    - .claude/skills/review-lenses
    - .claude/skills/review
    - .claude/skills/critique
    - .claude/skills/design-review
    - .claude/agents/reviewer.md
---

# Review lens files

What a review judges by is the `review-lenses` skill
(`.claude/skills/review-lenses/SKILL.md`) — the severities, what a finding
blocks, the authorities, the two refutation regimes and the witness both
require, and the trigger. This is the other half: which file holds which
procedure, and what a lens file must declare to be walked.

## Where each procedure lives

- `.claude/skills/review/SKILL.md` — the mutating loop. Edits files, closes
  with its own fresh-context terminal pass.
- `.claude/skills/critique/SKILL.md` — one forked, read-only lens walk over a
  change set. Findings are its only output.
- `.claude/skills/design-review/SKILL.md` — forked refutation of a design
  document before code exists, self-gated on the trigger below.
- `.claude/agents/reviewer.md` — the fresh context every forked pass runs as,
  with `review-lenses` preloaded.

## Lens file contract

Each `.claude/lenses/<id>.md` carries frontmatter:

```yaml
---
id: <kebab-case>
applies_to: [code, prose]
anchors: []   # authorities this lens cites, as <source>:<id> per the
              # review-lenses authorities column
---
```

`applies_to` is a closed vocabulary, and the loop skips a lens on a file the
lens does not claim — so a token nobody defines silently scopes a lens to
nothing:

| Token | The files it covers |
|---|---|
| `code` | source and its tests — whatever this project's formatter and type checker run over |
| `prose` | the documentation beside code: `CLAUDE.md`, `.claude/rules/*.md`, package docs. The loop pulls these in as a code file's sibling, so a lens that omits `prose` cannot see the stale-paragraph finding that pairing exists to surface |
| `plan` | a design document — a plan under `plans/`, or a record in this project's design-record directory |

<!-- harnex-fill: any file class this project reviews that these three do not
     name — a schema, a migration, an infrastructure definition -->

A lens claiming every token is not thereby thorough; it is unscoped, and the
loop will walk it somewhere it has nothing to say.

An anchor is a rule whose own text states what the lens asks. Anchored to one
that says nothing of it, every judgment the lens makes would carry an
authority's citation and be fixed unattended. A lens with no anchor files under
the `lint`, `test` or `gate` id that confirms the finding, or as `judgment`.

Body: a high-signal question, optionally with a few clarifying facets —
never a linter-style exhaustive checklist. Findings cite an authority's
bare `<id>`, never a file path, or `judgment` — no finding without a citation.
