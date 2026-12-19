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
- `telemetry-kinds` — a ledger of which skills and agents are invoked, for the
  retirement sweep to read, and the rule on what may enter it. Add this Kind to
  `harness.toml` as it stands: the hook drops a record that the schema refuses or
  whose Kind is not declared, and says nothing.

  ```toml
  [[telemetry.kinds]]
  name = "harness_invocation"
  payload_schema = { type = "object", required = ["surface", "outcome"], properties = { surface = { type = "string" }, outcome = { type = "string", enum = ["ok", "failed"] } } }
  ```

  Set `invocation_kind = "harness_invocation"` on each `[[kinds]]` of skills or
  sub-agents. Without it the sweep reads that kind as `unmeasured`. Never set it
  on a kind of rules: a rule is loaded and not invoked, so the sweep would call
  every rule silent as soon as one skill runs. Wire `hooks/telemetry-emit.sh`
  under both `PostToolUse` and `PostToolUseFailure` with matcher
  `Skill|Task|Agent` and `async: true`. Dispatch it through `hooks/_runner.sh`,
  because the script has no executable bit.
- `routines` — recurring harness work on a date, with a SessionStart hook that
  names what is overdue. Leave out a shipped routine the project will not run:
  one without a `when:` stops `harnex lifecycle routines` from reading any of
  them. Give each of the others its first date. Add an empty
  `[validate.routines]` section to `harness.toml` where there is none, so that
  `harnex check` fails a routine without a date. Wire
  `hooks/session-routines.sh` as a SessionStart entry beside the scaffold's own.
- `enforcement-floor` — a freeze that keeps the edit tools off the files that
  define the project's gates. Offer it only where an agent was seen weakening a
  gate to get a change through, in a reverted or corrected edit to a gate file or
  in a correction that `harnex session facts` reports, and where editing those
  files is not the project's ordinary work. Elsewhere every gate edit needs the
  operator's grant, the grant is left standing, and the freeze holds nothing.
  - List in `[guard.floor] protected_paths` the git hooks directory, the
    secret-scan configuration, the linter and formatter configurations, and the
    sources of the checks a hook runs. `harness.toml` and the two settings files
    are frozen already.
  - Add the `sandbox.filesystem.denyWrite` entries that `harnex check` then
    names.
  - Wire one `PreToolUse` entry with matcher `Edit|Write|MultiEdit` that runs
    `${CLAUDE_PROJECT_DIR}/hooks/check-floor.sh`. The scaffold already runs that
    script for `Bash`, so add no second `Bash` entry.
  - Tell the operator the name of the grant the rule gives, and that the
    `denyWrite` entries hold only in a session the sandbox runs in. Granting an
    edit and turning the sandbox on are theirs.
