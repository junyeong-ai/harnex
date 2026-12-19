# Scaffold — a harness for a repo with no `harness.toml`

- [Step 1 — Deep project analysis](#step-1--deep-project-analysis)
- [Step 2 — Compare with what already instructs the agent](#step-2--compare-with-what-already-instructs-the-agent)
- [Step 3 — Compose artifacts from templates and analysis](#step-3--compose-artifacts-from-templates-and-analysis)
- [Step 4 — Finalize](#step-4--finalize)

For a repo with no `harness.toml`, whether or not it has a `.claude/` of its
own. Where the file exists the foundation is in place: `extend` adds to it,
`audit` reports what it lacks, and `regenerate` re-derives its managed regions.

Read [exploration.md](exploration.md), [language-matrix.md](language-matrix.md),
[keep-soften-cut.md](keep-soften-cut.md), and § Settings of
[spec-facts.md](spec-facts.md).

## Step 1 — Deep project analysis

Run exploration.md's Phase 1 (the structural fingerprint that selects the
templates) and Phase 2 (the project profile, one row per concern and what it
feeds). Every generated file is pre-filled from what they observe, not from
blank placeholders. For a monorepo, analyze per workspace member when packages
differ in toolchain or test framework (Phase 3) — a single root profile
flattens real per-package differences.

## Step 2 — Compare with what already instructs the agent

Skip this step in a repo that instructs no agent and runs no git hook yet.
Elsewhere, read what a session there is given before writing anything:
`harnex context resolve` with no target names the files every session loads
where the binary is installed, and they are otherwise `CLAUDE.md` or
`AGENTS.md`, what it imports, and each rule whose `paths:` scope nothing. Read
the path-scoped rules and the skills after them. Hold each against what Step 3
would add, the rules with no `paths:` first because they load beside the
project's own in every session, and report each conflict with both sides
quoted:

- **Two instructions that cannot both be followed** — a project that asks
  before every commit, beside `agent-conduct.md`, under which a commit to a
  working branch proceeds without asking.
- **One instruction stated twice** — every session pays for both, and the two
  drift apart.
- **A command the project tells the agent to run that a `permissions.deny`
  entry refuses.**
- **A convention the seeded `harness.toml` holds the project's own rules to** —
  a rule without `paths:` missing from `always_loaded_slugs`, or path-scoped
  rules that declare no `governs:` under `require_governs`. Left alone, each is
  a Major finding on the first `harnex check`; listing the rule, and
  `require_governs = false` until the rules declare one, are what settle them.
- **Git hooks that already run from elsewhere** — a hook manager, or a
  `core.hooksPath` set to another directory. Git runs one hook directory, so
  arming `hooks/` turns those off. Either their checks move into
  `hooks/pre-commit.d/`, or `hooks/pre-commit` and `hooks/commit-msg` are left
  out; with neither there the session-start hook has nothing to arm and says
  nothing.

The operator settles each: theirs stands and the template's side is left out,
theirs changes, or both stay. Write nothing a conflict touches before that
answer, write the rest, and never edit a project's instruction on your own
reading of a conflict. A rule left out leaves `always_loaded_slugs` as well.

## Step 3 — Compose artifacts from templates and analysis

**The file set is `templates/scaffold.toml`, not this list.** Read it and emit
every artifact it declares, dispatching on `content.kind`. Into a destination
that does not exist, `copy` is written verbatim, and `seed` and `managed` with
every `harnex-fill` marker replaced from Step 1. `merge` contributes its JSON
fragment at `content.key` as the recursive union the manifest header defines,
reporting each collision it leaves in place. `chmod 0o755` where `executable`
is set.
Emit the `foundation` tier always, and the `language` tier once per detected
stack, resolving `{lang}` to that language each time. The manifest is the
single home for that set — a second list here would be the one that drifts,
and the fixture test builds from the same declaration.

**Check every destination before writing it.** Even a repo with no `.claude/`
usually has a `CLAUDE.md`, because Claude Code reads one without that
directory, and a repo with git hooks may already have `hooks/`. An existing
file is the project's: keep it, emit nothing there, and say so. `merge` is the
only kind that writes into an occupied destination, because it never owns one.
Report every collision you left in place, naming the template the operator can
merge from by hand.

`content.kind` also says what happens to each artifact afterwards, which is
what the operator needs to hear when you report: `copy` is machinery to leave
alone, `seed` is theirs to edit from the first commit, `managed` is theirs
outside the sentinels, `merge` shares its destination with the other tier and
with their own entries.

The manifest declares template-derived artifacts. Three emissions are outside
it because their content comes from the project rather than from a template:

- For Rust, `rustfmt.toml` carrying the edition declared in `Cargo.toml` —
  per-file `rustfmt` does not read the manifest and would otherwise format to
  a different style than `cargo fmt` (language-matrix).
- Composing into `permissions` the strict profiles exploration Phase 2's
  cloud and infrastructure CLI row names for the CLIs it found.
- The gate-driver grant, from the task declaration Step 1 read (the
  language-matrix fingerprint table). A project whose gates run through `just`,
  `make`, `poe` or `task` prompts on every gate invocation without it, and the
  language toolchain grant does not cover the runner that wraps it. No signal,
  no grant — an undeclared runner is the same guess as the wrong formatter.

Git hooks and Claude Code hooks coexist in `hooks/`: git runs only files named
after git events (`pre-commit`, `commit-msg` — plus the arms `pre-commit`
dispatches from `hooks/pre-commit.d/`), Claude Code runs the
`_runner.sh`-dispatched scripts.

Content the manifest cannot supply, because it comes from Step 1's analysis:

- `CLAUDE.md` — **LLM fills from analysis, not blank placeholders.** Use a
  fixed source precedence so two operators on the same repo converge:
  - `# <project-name>` — manifest `name` first; README title only if the
    manifest has none.
  - description line — manifest `description` first; else README's first
    paragraph.
  - `## Layout` — from directory scan. One line per top-level area;
    let the agent read manifests for detail rather than enumerating
    every file. Include workspace member directories if monorepo.
  - `## Build & test` — exact commands from the canonical task source, in this
    order: Makefile/Justfile > `package.json` scripts / `[project.scripts]` >
    CI config. List the project's declared gate sequence in its declared order
    (do not reinvent ordering). Format: `<command>` — `<what it does>`.
  - `## Conventions` — only decisions the formatter doesn't enforce.
    State the formatter/linter/type-checker in use (observed from config)
    and any project-specific patterns found in the codebase.
  - `## Enforcement` — harnex-managed region (from template).
- `.claude/rules/<lang>-conventions.md` — each marker gives way to what this
  codebase does and the file that declares it, as a marked claim
  (`templates/common/rule-template.md` carries the grammar): a convention with
  no named owner drifts the day someone changes the tool. Delete a section
  nothing was observed for, because a default nobody here chose reads as this
  project's decision. With no section left, leave the rule out and report it
  absent.

## Step 4 — Finalize

Set hook scripts executable (0o755), the extensionless git hooks included.
Where Step 3 wrote the git hooks, state the command that points git at them,
`git config core.hooksPath hooks`, for the operator to run; do not run git
config silently.
Report the enforced invariants Phase 2 found — the guards this project already
runs that no rule names yet. Each is an `extend rule <slug> <paths-glob>` worth
making, and naming them is what turns a floor into this project's harness.
Suggest them; do not write them unasked.

Verify: `bash -n` on every `.sh` and on every extensionless hook under
`hooks/`, JSON-parse settings.json. Probe the oracle with `harnex --version`
— the grant every harness carries — and run `harnex check` /
`harnex audit --plugin-root <skill-dir>` when it answers. A probe the runtime
refused did not run: report that, never
an absent binary. An absent binary is reported as missing with its installer,
`curl -fsSL https://github.com/junyeong-ai/harnex/raw/main/scripts/install.sh | bash -s -- --version <tag>`
with `<tag>` the newest release of that repository that `[meta] harnex_version`
admits, and at the least `v` with its lower bound written in full, a part it
leaves out as 0 (`>=0.35` starts
at `v0.35.0`). The installer puts it on the machine directly rather than behind
a tool manager's shim that every hook call would pass through; the skill never
installs it. On a repo that already had artifacts, the scaffolded `harness.toml`
points validators at them for the first time, so report those findings as part
of what the scaffold revealed rather than leaving them to be discovered. Report
what was generated and suggest `extend pattern` additions
based on what the analysis revealed (e.g., a `CODEOWNERS` file →
`extend pattern design-plan`).

The scaffold wires `PreSkillShellCommand`, so report the Claude Code version
spec-facts § Hooks gives that event.

Where Claude Code has already been used in the repo, name
`/harnex:measure --project <dir>` as what to run next. The seeded `[session]`
section lets it read the transcripts this machine keeps, and what the operator
retypes or corrects there is the evidence for which `extend` to make; a list
of additions drawn from the code alone is a guess at what goes wrong. A new
repo has no transcripts yet.
