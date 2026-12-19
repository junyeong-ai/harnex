# Regenerate — the managed regions, against the current templates

Read [language-matrix.md](language-matrix.md) § Detection. The ownership
invariant of [file: SKILL.md § Invariants (every mode)] says what is harnex's.

Where the binary refuses `harness.toml` for a section or key it no longer reads,
settle that first. Up to 0.43 a harness could hold `[telemetry]`,
`[[telemetry.kinds]]`, `invocation_kind` and `silence_window_days`, with
`hooks/telemetry-emit.sh` and `.claude/rules/telemetry-kinds.md`; and
`[validate.routines]`, with `hooks/session-routines.sh`,
`.claude/rules/routines.md` and `.claude/routines/`. List what this project
holds of them, their settings entries included, and remove it when the operator
says so. What the ledger recorded is theirs: leave it, and say where it is.

1. In each file that carries `harnex-managed` sentinels, replace the text
   between them with the template's. Where that text holds something the
   project wrote, move it below the region first and report it.
2. In `.claude/settings.json`, bring the entries harnex owns to what the
   templates now say. Where a project entry stands at the same event and matcher
   with other content, leave it and report both. Up to 0.43 the deny template
   also refused inline code (`python -c`, `node -e`), `find -exec` and
   `-delete`, `git stash drop`, `rm -rf` of any absolute path, and `git add -A`
   or `-u` with a path. Name each of those rules still there, and remove it when
   the operator says so.
3. Report each entry the templates have and the project lacks, and add it when
   the operator says so: one that is missing may have been retired. Write the
   script it names where the project lacks that too, from its `copy` artifact in
   `templates/scaffold.toml`. An entry without its script fails on every call.
4. Report each `audit-copy-drift` finding and change none of those files: the
   project may have written them.
