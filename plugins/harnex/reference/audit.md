# Audit — a read-only gap report

Read [enforced-vs-advisory.md](enforced-vs-advisory.md),
[keep-soften-cut.md](keep-soften-cut.md) and
[language-matrix.md](language-matrix.md) § Detection. Write nothing.

Report what the binary proves and what you judge under separate headings: the
first is wrong in any project, and the second may be held where you cannot see
it.

## What the binary proves

Run `harnex audit --plugin-root <skill-dir>`. Without the plugin root it skips
every check against the templates. Give each finding with its severity, location
and hint, and with what settles it here:

| Finding | What settles it |
|---|---|
| `audit-ms-timeout` | the operator confirms the timeout was meant in seconds |
| `audit-mcp-matcher-incomplete` | the matcher takes a tool part; until then the hook never fires |
| `audit-hook-script-missing` | the script is restored or the entry removed |
| `audit-hook-not-executable` | `chmod +x`; until then every call of the hook fails |
| `audit-hook-matcher-narrower` | the entry takes the matcher the hint gives, unless the operator narrowed it |
| `audit-managed-region-edited` | `regenerate`, after text the project wrote there moves outside the sentinels |
| `audit-managed-region-missing` | the sentinels are restored |
| `audit-copy-drift` | the operator says which it is: their own file, an edit of harnex's, or an older template |
| `audit-fill-marker-unresolved` | the marker gives way to what the project does, or its section goes |

An absent artifact is in `coverage` and is not a finding, so report it even when
the list of findings is empty.

## What you judge

Report each of these as an observation, with the text or file it rests on:

- **A guarantee the harness does not hold**: a foundation artifact, or a
  language-tier one for a detected stack, that `coverage` gives as absent. Name
  the guarantee and the file that would hold it. A contribution to
  `.claude/settings.json` is absent when any one of its entries is, so name the
  entry. CI, a server-side hook or managed settings may already hold it.
- **A control no computer holds**: a limit, a threshold or a "must" in the
  project's rules, skills and documents that no hook, test or validator
  computes. Name where its computer would live.
- **An instruction that fails keep-soften-cut.md**: quote it and say why.
- **A gap harnex has no template for.** Say so, and propose no substitute.
