# Patterns (`extend pattern <name>`)

The patterns `extend pattern` offers, one entry per `[[pattern]]` in
`templates/patterns/manifest.toml` — `pattern_manifest_sync` holds the two to
one set, and the manifest owns each pattern's files. An entry opens with what
the pattern gives a project, then says what its Step-2 analysis must observe;
read it after the manifest entry and skeleton
([file: SKILL.md § Mode: extend (brownfield, additive — closed verb menu)]
owns the flow). Every instruction here is about reading the target project — a
fill resolved from the model's priors instead of an observation is the
blank-page problem in disguise.

- `review-lenses` — the convergent review loop and two forked read-only
  bookends (critique, design-review) as skills, the fresh-context reviewer
  agent they run through, the lens files, and the `review-lenses` skill under
  which a finding's citation decides whether it may be fixed unattended — it
  loads when a review starts, so a session that is not reviewing pays nothing
  for it. Auto-link lens
  `anchors:` to the project's existing
  `.claude/rules/` files, as `rule:<slug>`. Customize each lens's
  `applies_to:` based on what file types the project has. Name this project's
  **authorities** in that skill's source column: a finding may only be
  auto-fixed when something other than the loop confirms it, so the lint
  codes, named gates and structural tests are what decide the fix/report
  split. Take them from the enforcer sweep (exploration Phase 2) — it is the
  same list, and it also supplies the **bookend trigger's project signals**
  (a migration surface, an auth path, a generated-file guard). Name the
  **fast gate command** the loop's verify step runs and grant it in the
  review skill's `allowed-tools`. A project that installed this pattern
  before 0.36 holds the same vocabulary as `.claude/rules/review-lenses.md`
  with `review-lenses` in `[validate.rules] always_loaded_slugs`: carry its
  filled authorities and trigger signals into the skill, then delete the rule
  and the slug, or the vocabulary has two owners and still loads every
  session.
- `design-plan` — one design file per change that another person must approve
  before it lands or that lands in more than one commit, written by a skill
  whose description every session lists, so the decision to write one is made
  with it in view; the file holds the design alone and its last landing
  deletes it, and every other change is planned in the session and recorded
  in its commit body. Look for a directory already holding design documents —
  `specs/`, `docs/adr/`, `plans/` — and read what each document holds. One
  whose change is still in flight becomes a `plans/<slug>.md` in the form the
  skill writes, carrying its design alone; one whose change has landed is
  deleted, git history keeping it. A record of a decision that outlives its change, which an ADR directory
  keeps, stays where it is: a plan is gone once its change lands, so it cannot
  replace one. A `plans/` directory is joined as it stands, once what there is
  not one change's design has moved out: every file there is one a landing
  deletes. Then find which changes here need another person's approval before
  they land — a `CODEOWNERS` file, required reviewers on a protected branch, a
  contract another team consumes — and name them to the operator: the skill
  sends a change to a plan by that test, and only the operator knows whether
  the list is whole.
- `telemetry-kinds` — the closed-schema ledger the harness measures its own
  use with: a hook recording each Skill, Task and Agent invocation, and the
  rule on what may cross into it. Add the `harness_invocation` Kind to
  `harness.toml` exactly as the pattern's rule spells it — the emit no-ops
  silently on an undeclared Kind, so the pattern would install looking enabled
  and record nothing. Do not invent a second Kind. In the same edit, set
  `invocation_kind = "harness_invocation"` on each `[[kinds]]` whose slugs this
  record can name — the skill and sub-agent kinds, never a rule kind, whose
  artifacts are loaded rather than invoked and so appear in no invocation
  record. That is what retirement measures silence against; a kind without it
  stays `unmeasured` however full the ledger gets, and a kind wrongly given it
  has every artifact convicted as soon as anything else runs. Wire `hooks/telemetry-emit.sh` as two
  `.claude/settings.json` entries — `PostToolUse` and `PostToolUseFailure`,
  matcher `Skill|Task|Agent` (the tools that invoke a harness element; its slug
  is what the retirement sweep reads — MCP tools are not harness elements and
  are deliberately not recorded), with `async: true` so the append never sits
  on the tool's critical path. Dispatch it through
  `_runner.sh`, the same as the other session hooks: the runner execs the
  wrapper via `bash`, so the template ships without an executable bit and a
  directly-wired `0644` script cannot fail with a permission error. The wrapper
  delegates to `harnex guard telemetry-emit`, which does its own `harness.toml`
  discovery and owns the tool→element mapping, the outcome derivation, and every
  silent skip; the wrapper adds only that an absent oracle is a silent exit 0.
  It is install-to-enable and silent without the oracle. State whether the
  retirement sweep should read this ledger; only the element's slug and the
  outcome ever cross.
- `routines` — recurring harness work on a cadence, recorded in the commit
  that does each tick: hygiene routines, the rule they follow, and a
  SessionStart hook that reports a routine overdue. Schedule the first tick
  of each shipped routine (`when:`), and add a `[validate.routines]` section
  to `harness.toml` where it is absent: `check` then fails a routine without
  a `when:`, and `harnex lifecycle routines` refuses to read the schedule
  while one is there, so leave out a routine the project will not run rather
  than ship it unscheduled. Wire `hooks/session-routines.sh` as a SessionStart
  hook entry in `.claude/settings.json`, alongside the scaffold's own; it is
  install-to-enable and silent without the oracle.
- `enforcement-floor` — the freeze that keeps the Edit tools off the files
  defining the project's gates, and its rule. The tripwire beside it is
  already wired by every scaffold (`hooks/check-floor.sh`, matcher
  `Bash` on PreToolUse and on PreSkillShellCommand), so add one entry and
  never a second `Bash` one. Read
  `[guard.floor] protected_paths` off the project's own gates: the git hooks
  directory, the secret-scan config, the configs its linters and formatters
  read, and the sources of any verifier a hook dispatches (the enforcer sweep
  already lists them). harness.toml and the two settings files are built into
  the floor — never list them. Add the `sandbox.filesystem.denyWrite` entry
  `harnex check` names for each frozen path; what the sandbox already
  refuses on its own, the settings files among it, needs none. Wire one
  PreToolUse entry in `.claude/settings.json` running
  `${CLAUDE_PROJECT_DIR}/hooks/check-floor.sh` with matcher
  `Edit|Write|MultiEdit`. Offer it only where an agent has been seen weakening
  a gate to get a change through — a reverted or corrected edit to a gate file
  in the history, or a correction `harnex session facts` reports — and editing
  the gate files is not the project's ordinary work. Without that evidence the
  tripwire is the floor: every gate edit would need the grant, a grant left
  standing to spare that prints its notice on every one, and the one signal the
  freeze was bypassed stops being one. Tell the operator the
  break-glass entry by name, and that the `denyWrite` entries hold only in a
  session the sandbox runs in; both the grant and turning the sandbox on are
  theirs, not the agent's.
