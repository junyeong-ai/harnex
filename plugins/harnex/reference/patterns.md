# Patterns (`extend pattern <name>`)

The patterns `extend pattern` offers, one entry per `[[pattern]]` in
`templates/patterns/manifest.toml` — `pattern_manifest_sync` holds the two to
one set, and the manifest owns each pattern's files. An entry opens with what
the pattern gives a project, then says what its Step-2 analysis must observe;
read it after the manifest entry and skeleton
([file: reference/extend.md § extend pattern] owns the flow). Every instruction here is about reading the target project — a
fill resolved from the model's priors instead of an observation is the
blank-page problem in disguise.

- `review-lenses` — a review loop that edits only what an authority other than
  the reviewer confirms, two read-only reviews (`critique` for a change,
  `design-review` for a design document), the fresh-context `reviewer` agent
  all three use, and the `review-lenses` skill that holds what they judge by.
  Run the enforcer sweep of exploration.md. Its enforcers that report a
  defect without a reviewer, such as a schema check, a codegen guard or a
  structural test, join the citation table, and nothing else does: a finding
  that cites one is fixed with nobody looking. The surfaces the sweep names, a
  migration directory, an auth path, a generated file, are the signals
  `design-review` adds to its `when_to_use`. Read the fix commits in `git log`
  for a defect that keeps coming back, and write it as a lens question. Name
  the fast gate and the full gate in the review skill, and grant each command
  in its `allowed-tools`, or the loop stops at a permission prompt.
- `design-plan` — one design file, `plans/<slug>.md`, for a change that another
  person must approve before it lands or that lands across several commits,
  written by a skill and deleted when its last work lands. Find a directory
  that already holds design documents (`specs/`, `docs/adr/`, `plans/`) and
  read what each document is:
  - The design of a change still in flight becomes a `plans/<slug>.md` in the
    form the skill writes.
  - The design of a change that has landed is deleted, once git holds it.
  - A decision that outlives its change, as an ADR records, stays where it is.
    Move one out of `plans/`: every file there is deleted when its work lands.

  Then find which changes need another person's approval before they land, in
  `CODEOWNERS`, the required reviewers of a protected branch, or a contract
  another team consumes. Name them to the operator and ask what is missing,
  since the skill sends a change to a plan by that test.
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
