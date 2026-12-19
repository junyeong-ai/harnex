# harness-core

Library crate. All logic lives here; `harness-cli` is a thin envelope
wrapper over these types.

## Owners to reuse

Each of these answers one question for the whole crate. Ask it rather than
answering again beside the caller; every other module says what it is for in the
first line of its doc.

| Question | Owner |
|---|---|
| writing a project file | [file: crates/harness-core/src/path_guard.rs] |
| running git, the files a project owns, when one last changed | [file: crates/harness-core/src/git.rs] |
| matching a declared pattern under a project root | [file: crates/harness-core/src/glob_root.rs] |
| what a rendered document shows, and its headings | [file: crates/harness-core/src/markdown.rs] |
| the managed-region and fill markers | [file: crates/harness-core/src/sentinel.rs] |
| frontmatter, and how the runtime reads a flag in it | [file: crates/harness-core/src/validate/frontmatter.rs] |
| the `paths:` grammar | [file: crates/harness-core/src/validate/path_globs.rs] |
| what loads into every session, and how its characters are counted | [file: crates/harness-core/src/always_loaded.rs] |
| which instructions govern a file, and their text in parts | [file: crates/harness-core/src/context/mod.rs] |
| the transcript vocabulary | [file: crates/harness-core/src/session/record.rs] |
| permission rule grammar | [file: crates/harness-core/src/policy/rule.rs] |
| the `${CLAUDE_PROJECT_DIR}` anchor in a hook | [file: crates/harness-core/src/guard/project_dir.rs] |
| which artifacts a harness contains | [file: crates/harness-core/src/scaffold.rs] |

## Patterns no compiler holds

- Declare a vocabulary harnex owns with `wire_enum!`
  ([file: crates/harness-core/src/wire_enum.rs]) and never beside it in a
  `KNOWN_*` const, which drifts. The `KNOWN_*` slices under `validate` are
  another owner: they mirror Claude Code's vocabularies
  (`.claude/rules/spec.md`). An enum that derives `Serialize` with `rename_all`
  spells its wire strings twice, so give it a
  `<type>_spells_itself_the_same_way_twice` test.
- Refuse in `Config::validate` whatever value of a new config key the runtime
  cannot honor, with a test that asserts the `ErrorCode`.
- Give every `Finding` a `hint` that says what to do, and a new `Error` variant an
  arm in `Error::hint` where the caller can act on it. Both are optional, so
  nothing else notices one without it.
- Use `jiff` for time, never raw `SystemTime` arithmetic. A span of days on a
  `Timestamp` is `SignedDuration::from_hours(days * 24)`, because `Timestamp`
  arithmetic refuses calendar units at run time.

Name a class that judges an input or composes an artifact by what it does:

| Suffix | Means |
|---|---|
| `Validator` | shape of a single file |
| `Auditor` | compliance read across inputs |
| `Classifier` | assigns a category |
| `Sweeper` | fans classifiers out over kinds |
| `Generator` | composes declared inputs into one artifact |
| `Checker` | runs producers and aggregates, or answers pass or fail |
