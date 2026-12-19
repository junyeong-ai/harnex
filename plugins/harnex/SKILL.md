---
name: harnex
description: Generates and maintains project-fit, project-native Claude Code harness tooling — hooks, settings.json, CLAUDE.md, path-scoped rules — in the target project's own language, from verified spec-correct templates. Use to scaffold a harness in a repo that has none of harnex's, keeping the instructions it already has, extend one with a closed-verb additive change, retire an element on the evidence and the operator's decision, audit an existing harness for spec drift, or regenerate the managed regions against the current Claude Code spec.
disable-model-invocation: true
argument-hint: "scaffold | extend <verb> <args> | retire <verb> <args> | audit | regenerate"
---

# harnex

Engineer a Claude Code harness that fits THIS project, in ITS language. The
knowledge lives in `reference/`, the safety-critical pieces in `templates/`;
this skill composes them — it never free-generates a hook or a permission rule.

Read references under `${CLAUDE_SKILL_DIR}/reference/` for the active mode:

| Mode | Required references |
|---|---|
| Every mode | [spec-facts.md](reference/spec-facts.md); verify the surface being judged against the live docs |
| scaffold | [exploration.md](reference/exploration.md), [language-matrix.md](reference/language-matrix.md), [enforced-vs-advisory.md](reference/enforced-vs-advisory.md), [keep-soften-cut.md](reference/keep-soften-cut.md) |
| extend | [enforced-vs-advisory.md](reference/enforced-vs-advisory.md), [keep-soften-cut.md](reference/keep-soften-cut.md); [exploration.md](reference/exploration.md) for project analysis, [language-matrix.md](reference/language-matrix.md) for toolchain changes; [patterns.md](reference/patterns.md) for pattern selection |
| audit | [exploration.md](reference/exploration.md), [enforced-vs-advisory.md](reference/enforced-vs-advisory.md) |
| regenerate | [language-matrix.md](reference/language-matrix.md) for the detected profiles |
| retire | [retire.md](reference/retire.md) |

Templates live under `${CLAUDE_SKILL_DIR}/templates/`: language-agnostic
pieces in `common/`, and one directory per supported language
(`typescript/`, `python/`, `rust/`, `jvm/` today — adding a language is a new
`<lang>/` directory plus its `*-dev` permission profile). Generated files are
written to `${CLAUDE_PROJECT_DIR}` (the target repo).

Measuring how the operator instructs Claude Code is `/harnex:measure`, a
command outside this skill. What it finds recurring it reports as candidates
for the governance rule's promotion gate, each ready for an `extend` the
operator decides on.

## Invariants (every mode)

1. **Compose templates; never free-generate safety-critical code.** Hook
   control flow, permission rules, and timeouts come from `templates/`. The LLM
   only selects the language profiles and fills declared parameters.
2. **Enforced over advisory.** Must-happen → hook or `permissions.deny`.
   Guidance → short path-scoped rules. Workflow → a skill. (enforced-vs-advisory)
3. **Specific-but-minimal, never crude heuristics.** Apply keep-soften-cut:
   emit the KEEP set, ship SOFTEN as opt-in with an escape hatch, emit nothing
   from CUT. No natural-language pattern-matching in a blocking tier.
4. **Spec-correct.** Every generated artifact obeys spec-facts. Specifics:
   - Hook `timeout` is in **seconds** (never milliseconds).
   - Stop/SubagentStop wrappers **exit 0** (exit 2 forces continuation).
   - Hook MCP matchers: `mcp__server__tool` or `mcp__server__.*` — bare
     `mcp__server` matches NOTHING (that form is permission-rule syntax only).
   - Permission wildcards: `Bash(cmd *)` with space-then-`*`.
   - Evaluation order: `deny > ask > allow`, first-match-wins.
   - Never emit a key `.claude/settings.json` does not take effect from.
   - A hook event spec-facts gives a minimum Claude Code version is reported
     with that version whenever it is written: an earlier version warns at
     the start of each interactive terminal session.
   When in doubt, re-read the live doc — freezing the spec is the failure.
5. **Every language present, and a floor without one.** Detect from
   lockfile+manifest and match *every* row whose signal is there — the answer
   is a set, and the language tier is emitted once per member. Never
   cross-wire (biome for TS, ruff for Python, rustfmt for Rust), and never
   resolve two present stacks by row order: that is the wrong-profile failure
   with extra steps. When no supported stack matches, emit the manifest's
   **foundation tier** — every artifact it marks language-agnostic, read from
   the manifest rather than from a list here — and report exactly which
   language-tier artifacts are unavailable and why. What is forbidden is a
   *wrong* profile,
   not an absent one: guessing a formatter is the meta-failure, while
   withholding a floor the stack never needed a profile for helps nobody.
   Never emit `node -e` / `python3 -c` into permissions. Never grant built-in
   read-only commands (`ls`, `grep`, `cat`, read-only `git`) — they never
   prompt, so an allow is a no-op; grant only commands that actually prompt.
6. **Managed-region contract.** A generated artifact is partitioned into
   harnex-managed regions (delimited by
   `<!-- harnex-managed:start <slug> --> ... <!-- harnex-managed:end <slug> -->`)
   and project-authored regions (everything else). `regenerate` only touches
   the managed regions; `extend` only adds new regions in the incumbent
   idiom; an audit flags edits inside managed regions for operator review.
   For `.claude/settings.json` (JSON, no comments), ownership is **item-level
   within** `permissions` and `hooks`, NOT whole-key: harnex owns only the
   entries it generated — the baseline + `workspace` + `<lang>-dev` permission
   rules and the base hook entries, each identified by its template shape
   (event + matcher + runner script). Read those shapes from
   `templates/common/hooks.json` and `templates/{lang}/hooks.format.json`
   rather than from a copy here: a matcher restated in prose is the one that
   goes stale, and a stale one makes regenerate read harnex's own entry as
   project-owned and write a second beside it. Entries an operator added via `extend`, and any incumbent
   hand-rolled entries, are project-owned and survive regenerate. Every other
   top-level key is project-owned.
7. **The project's pin starts at the templates' release.** Every template is
   written against the oracle release `templates/common/harness.toml` pins —
   the lower bound of its `[meta] harnex_version` — while the binary that reads
   a project's harness is any release the project's own pin admits, and an
   older one reads a newer template otherwise without saying so. Before
   writing any template into a project whose `harness.toml` exists, read its
   `[meta] harnex_version`; when its lower bound is below that release, write
   nothing, and report moving the pin, with that release's notes, as the step
   that comes first. A scaffold writing `harness.toml` fresh writes the
   templates' pin.

## Mode: scaffold (no `harness.toml` yet)

A repo with no `harness.toml`, whether or not it has a `.claude/` of its own.
Where the file exists the foundation is in place: `extend` adds to it, `audit`
reports what it lacks, and `regenerate` re-derives its managed regions.

### Step 1 — Deep project analysis

Run exploration.md's Phase 1 (the structural fingerprint that selects the
templates) and Phase 2 (the project profile, one row per concern and what it
feeds). Every generated file is pre-filled from what they observe, not from
blank placeholders. For a monorepo, analyze per workspace member when packages
differ in toolchain or test framework (Phase 3) — a single root profile
flattens real per-package differences.

### Step 2 — Compare with what already instructs the agent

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

### Step 3 — Compose artifacts from templates + analysis

**The file set is `${CLAUDE_SKILL_DIR}/templates/scaffold.toml`, not this
list.** Read it and emit every artifact it declares, dispatching on
`content.kind` — into a destination that does not exist, `copy`, `seed` and
`managed` are written verbatim and `merge` contributes its JSON fragment at
`content.key` as the recursive union the manifest header defines, reporting
each collision it leaves in place. `chmod 0o755` where `executable` is set.
Emit the `foundation` tier always, and the `language` tier once per detected
stack, resolving `{lang}` to that language each time. The manifest is the
single home for that set — a second list here would be the one that drifts,
and the fixture test builds from the same declaration. Verify the generated
output before finishing.

**Check every destination before writing it.** Even a repo with no `.claude/`
usually has a `CLAUDE.md`, because Claude Code reads one without that
directory, and a repo with git hooks may
already have `hooks/`. An existing file is the project's: keep it, emit nothing
there, and say so. `merge` is the only kind that writes into an occupied
destination, because it never owns one. Report every collision you left in
place, naming the template the operator can merge from by hand.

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
- Optionally one `<lang>/rules/<lang>-conventions.md` as a starting
  path-scoped rule — customize to the detected test framework, toolchain.

### Step 4 — Finalize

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
`harnex audit --plugin-root ${CLAUDE_SKILL_DIR}` when it answers. A probe the runtime refused did not run: report that, never
an absent binary. An absent binary is reported as missing with its installer,
`curl -fsSL https://github.com/junyeong-ai/harnex/raw/main/scripts/install.sh | bash -s -- --version <tag>`
with `<tag>` the newest release of that repository that `[meta] harnex_version`
admits, since a later patch carries corrections, and at the least `v` with the
pin's lower bound written in full, a part it leaves out as 0 (`>=0.35` starts
at `v0.35.0`). The installer puts it on the machine directly rather than behind
a tool manager's shim that every hook call would pass through; the skill never
installs it. On a repo that already had artifacts, the scaffolded `harness.toml`
points validators at them for the first time, so report those findings as part
of what the scaffold revealed rather than leaving them to be discovered. Report
what was generated and suggest `extend pattern` additions
based on what the analysis revealed (e.g., a `CODEOWNERS` file →
`extend pattern design-plan`).

Where Claude Code has already been used in the repo, name
`/harnex:measure --project <dir>` as what to run next. The seeded `[session]`
section lets it read the transcripts this machine keeps, and what the operator
retypes or corrects there is the evidence for which `extend` to make; a list
of additions drawn from the code alone is a guess at what goes wrong. A new
repo has no transcripts yet.

## Mode: extend (additive — closed verb menu)

Free-form additive generation invites free-form free-generation. The verb
menu below enumerates the closed set; refuse any other request and ask the
operator to re-phrase using a verb from this list.

- **`extend hook <event-name>`** — add a hook for `<event-name>` (must be in
  spec-facts hook events). The runner selection is safety-critical and
  template-driven: `Stop` and `SubagentStop` dispatch through
  `_stop_runner.sh` (forces exit 0 — for these events exit 2 specifically
  prevents the stop and forces continuation, the re-stop loop; other non-zero
  codes are non-blocking errors). Every other event — including `StopFailure`,
  whose exit 2 is genuinely ignored — dispatches through `_runner.sh`
  (propagates exit code). The verifier script's BODY is
  project-specific check logic the operator authors — that is not free-
  generated safety-critical control flow, which lives entirely in the two
  runner templates. A PreToolUse check on `Edit|Write|MultiEdit` starts from
  `common/hook-template.sh`, which reads stdin once and states the exit
  contract. Add the event entry to `.claude/settings.json` `hooks` —
  project-owned, per invariant 6 — with the correct runner per the rule above;
  for a PreToolUse/PermissionRequest matcher targeting MCP, use
  `mcp__server__tool` / `mcp__server__.*`, never bare `mcp__server`.
- **`extend rule <slug> <paths-glob>`** — derive a path-scoped rule at
  `.claude/rules/<slug>.md` from `common/rule-template.md`, filling it from
  what the code under `<paths-glob>` **already enforces**. A skeleton handed to
  the operator is the blank page this skill exists to avoid, and a rule written
  from the model's priors is worse — it states confident things about a
  codebase nobody checked.

  Read four sources under the glob, in this order (exploration Phase 2's
  *enforced invariants* row):
  1. **Enforcers that already run over these paths** — CI steps, task-runner
     targets, pre-commit entries, `.claude/settings.json` hook verifiers,
     project lint scripts.
  2. **Structural invariants in the code** — a closed enum or registry with an
     exhaustive match, an allowlist, a base type every member implements, a
     single validation boundary, a custom error hierarchy.
  3. **Tests that assert structure rather than behavior** — one that enumerates
     members, holds two representations in sync, or pins a naming shape. A
     test is an invariant someone already decided was worth guarding.
  4. **What the formatter, linter and type checker already cover** — to
     *exclude*. The governance rubric rejects a rule that restates them.

  Then one hard rule: **an invariant with no enforcer in the tree does not
  become a rule.** It goes to the operator in your report, for the body of the
  commit that lands this change, where a lesson seen once waits for a second
  sighting.
  This is what keeps derivation from becoming invention, and it is not a
  matter of judgment — no enforcer, no bullet.

  Every bullet names its enforcer as a marked claim — a `file:` marker holding
  the path, and an anchor inside it where the owner is narrower than the file:
  a line, or a heading where the owner is a document. `rule-template.md`
  carries the grammar; write it from there rather than from memory, so the
  evidence check resolves it and a rename fails the gate instead of leaving a
  rule that points nowhere. Report the invariants you left without a bullet as
  well as what you wrote; they are usually the more interesting half.
- **`extend skill <name>`** — scaffold a spec-correct domain skill at
  `.claude/skills/<name>/SKILL.md` from `common/skill-template.md`. Frontmatter
  is composed correct-by-spec (within the `[validate.skills]` budgets,
  `disable-model-invocation: true` so an unfinished or side-effecting skill
  never auto-fires); the operator fills the procedure and,
  for a knowledge skill Claude should auto-apply or an agent preloads through
  `skills:`, removes `disable-model-invocation`. `name` is omitted (defaults to the directory) so
  it cannot drift from the folder. `harnex validate skills` verifies the
  result — and the new skill is a first-class promotion/retirement target the
  governance loop already recognizes (`.claude/skills/**`).
- **`extend permission deny <pattern>`** — append `<pattern>` to the
  `permissions.deny` array in `.claude/settings.json`. The pattern must
  follow the spec grammar (`Bash(cmd *)`, `Read(path)`, `Edit(path)`,
  `WebFetch(domain:...)`, `Tool(param:value)`, `mcp__server[__tool]`).
  `harnex validate settings` rejects a rule no permission check consults, so
  the pattern is verified rather than trusted.
- **`extend permission ask <pattern>`** — same, into `permissions.ask`.
- **`extend permission allow <pattern>`** — same, into `permissions.allow`.
  Refuse when `<pattern>` is a read-only built-in (`ls`, `grep`, `cat`,
  read-only `git`) — its allow rule is a no-op.
- **`extend language <lang>`** — run in the harnex repository, not an
  adopter's: a language profile ships with harnex. It adds the `{lang}`
  templates the language tier of `scaffold.toml` names and the matching
  `<lang>-dev` profile in the oracle's `profiles.rs`; `scaffold_manifest` and
  `policy_template_sync` fail until both sides exist. The hook wrappers,
  `session-start.sh`, and `check-on-stop.sh` are foundation-tier and never
  per-language. Operator fills the toolchain commands.
- **`extend pattern <name>`** — install a proven engineering pattern,
  **customized to the target project**. The pattern set and each pattern's
  files + analysis steps are declared in
  `${CLAUDE_SKILL_DIR}/templates/patterns/manifest.toml` (the SSoT; a drift
  test keeps it in sync with the directories). Flow:
  1. Read the manifest entry + skeleton from `templates/patterns/<name>/`.
  2. Explore the project (Phase-1 fingerprint + the entry's `analyze` steps).
  3. Customize the skeleton's defaults based on what you observe.
  4. Write each `files` entry's `template` to its declared `destination`
     under `${CLAUDE_PROJECT_DIR}` (the manifest owns destinations).
  The template provides proven structure + defaults; the LLM replaces
  generic defaults with project-specific observations. Every
  `<!-- harnex-fill: … -->` marker MUST be replaced — with an observed value,
  or an explicit "none observed yet — <default behavior>" note. That token is
  the only marker the templates carry and the only one `harnex audit` reads;
  a marker may wrap across lines, so search for `harnex-fill` rather than for
  a whole one-line comment. Never leave one in a generated file: a placeholder
  that ships is the blank-page problem in disguise, and
  `audit-fill-marker-unresolved` reports each survivor with the line and what
  it asked for.

  **The patterns on offer, and what each must observe, live in
  `${CLAUDE_SKILL_DIR}/reference/patterns.md`** — one entry per `[[pattern]]`
  in the manifest, which `pattern_manifest_sync` holds to the same set. Choose
  from there, and read the installed pattern's entry before Step 2; a fill
  resolved from priors instead of an observation is the blank-page problem in
  disguise.

In every verb: read the module-map's `existing_harness` first; match the
incumbent hook-runner pattern, rule mechanism, and gate sequence. Never
overwrite `settings.json` top-level keys outside the verb's scope.

## Mode: audit (read-only, gap report)

Two halves, split by what is decidable. The binary decides what is provably
wrong; the skill judges what is missing, because "missing" depends on what
the project already guarantees elsewhere and no binary can see that.

**1 — Run `harnex audit --plugin-root ${CLAUDE_SKILL_DIR}`.** Without the
plugin root, checks against the composition manifest are skipped. Present each
returned finding with its severity, location and hint; the binary owns the
settings, wiring, template-integrity and unresolved-marker checks.

| Finding | Meaning |
|---|---|
| `audit-ms-timeout` | Review a timeout that resembles milliseconds. |
| `audit-mcp-matcher-incomplete` | An MCP matcher lacks its tool suffix. |
| `audit-hook-script-missing` | A declared scaffold hook script is absent. |
| `audit-hook-not-executable` | A directly spawned hook lacks executable permission. |
| `audit-managed-region-edited` | Managed content differs from its template. |
| `audit-managed-region-missing` | A managed artifact lacks its sentinels. |
| `audit-copy-drift` | Copied machinery differs from its template. |
| `audit-fill-marker-unresolved` | A generation marker still needs an observed value. |

Report artifact presence separately: an absent artifact is not itself a
finding, so an empty finding list does not establish a complete harness.
For copy drift, explain that the bytes cannot distinguish a kept incumbent,
an edited generated copy and a copy from an older plugin. Report the difference
without overwriting it.

**2 — Run the exploration Phase-1 fingerprint** (exploration.md) and compare
its `existing_harness` block against what a scaffold for the detected stack
would emit. Report each difference as an observation with its enforced-vs-
advisory tier, never as a defect: a project may hold the same guarantee
server-side (CI secret scanning, a pre-receive hook, managed settings), and
harnex cannot see that from the repo. Name the guarantee, name where harnex
would put it, and let the operator decide. State plainly when a gap is one
harnex has no template for — an unsupported stack, an artifact class outside
the template set — rather than proposing a substitute.

Also read the harness's own prose — rules, skill bodies, gate documents — for
**declared controls no computer holds** (enforced-vs-advisory rule 4): a cap,
floor, or convergence criterion stated in prose with nothing that computes it —
no hook, no test, no validator, no recorded count a next step must read. Report
each as an observation naming the control and where its computer would live.
This is the judgment half's counterpart to the enforcer sweep: that sweep lists
enforcers that exist, this lists enforcement that is claimed.

Write nothing in either half.

## Mode: regenerate (spec drift)

Re-derive the managed regions against the CURRENT spec-facts (the case a
frozen binary cannot serve). For each file with sentinel markers:
1. Read the existing file. Extract project-authored regions (everything
   outside managed sentinels).
2. Render the managed regions fresh from the current template + language
   profile.
3. Write the file back with project-authored regions preserved verbatim.

For `.claude/settings.json`: re-derive only the harnex-owned ENTRIES
(§ Invariants 6 names them) and MERGE — never drop an entry harnex did not
author (operator `extend` additions and incumbent hand-rolled entries must
survive). On a conflict (an incumbent entry occupies a base slot with different
content), surface it for operator review rather than overwrite. Preserve every
other top-level key (`autoMemoryEnabled`, `skillOverrides`, `env`, etc.).

Report what changed and why.

## Mode: retire (evidence-presented, operator-decided removal)

This mode does not decide: the transcript records what a harness
element cost and never what it bought, so `retire.md` presents evidence and the
operator supplies the reason. Read it before running this mode.

- **`drop-hook <command>`** — a Stop hook's `runs`, `total_ms` and
  `stops_with_prevention`, with that field's attribution limit stated.
- **`drop-rule <path>`** — a rule absent from `rule_loads` across a window that
  did observe this project.

Run `harnex session facts` first; evidence the envelope does not carry does
not exist. Then, for the chosen verb:

1. Present the evidence with its limit. Never call an element useless because
   nothing recorded it being useful.
2. Take the operator's decision text. Without it, stop — the reason is
   theirs to give, never the model's to write.
3. Locate the entry by the rendering rule in `retire.md`. No match or more than
   one → report and stop.
4. Refuse anything outside the managed partition (§ Invariants 6) and report
   where it lives instead.
5. Remove the entry, leaving every sibling and every other key intact.
6. Commit that removal alone, with the operator's decision text and the
   evidence it answered in the commit body — git history keeps the removal
   and its reason.

Verify as `regenerate` does: the settings file still parses and still passes
`harnex validate settings`.

## Verify before finishing

Generated shell hooks pass `bash -n`; generated JSON parses; the harness the
skill emits would itself pass `harnex check` / `harnex validate settings`
/ `harnex audit --plugin-root ${CLAUDE_SKILL_DIR}`. For UI-less generation, state what was emitted and what
the operator must run.
