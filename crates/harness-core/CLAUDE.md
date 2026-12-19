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

## Recurring patterns

### Closed-set discriminator enum (single source of truth)

Every discriminator vocabulary harnex owns is declared with `wire_enum!` ([file: crates/harness-core/src/wire_enum.rs]),
which generates the variants, `ALL`, `as_str` and `from_str` from one list.
Config validation parses the string into the enum, and every consumer
matches on it. No `KNOWN_*` const restating a
`wire_enum!`'s values — that pattern is forbidden because it drifts. The
`KNOWN_*` slices under `validate` are a different owner: they mirror Claude
Code's own vocabularies, and `SpecSurface` stamps each against its page
(`.claude/rules/spec.md`).

One that derives `Serialize` with `rename_all` gets a
`<type>_spells_itself_the_same_way_twice` test.

**Suffix is chosen for what the type names**, not for the pattern:
`Kind` for storage / shape (`StorageKind`, `PermissionFindingKind`);
`Profile` for composable policy (`PermissionProfile`); `Target` for output
destination (`SchemaTarget`); `Outcome` for terminal state (`EmitOutcome`);
`Severity` for finding rank. The pattern is the SSoT + exhaustive match, not
the suffix.

### Finding-producer naming convention

A class that judges an input or composes an artifact, whatever type it
returns, follows this domain-suffix convention:

| Suffix | Means | Examples |
|---|---|---|
| `Validator` | frontmatter / structural shape check on a single file | `RuleValidator`, `SkillValidator`, `SettingsValidator`, `CommitMsgValidator` |
| `Auditor` | cross-input semantic / policy compliance check | `PermissionAuditor`, `ProjectAuditor`, `FloorAuditor` |
| `Classifier` | enrichment that assigns a category | `RetirementClassifier` |
| `Sweeper` | top-level driver that fans out classifiers over kinds | `RetirementSweeper` |
| `Generator` | composes config-declared inputs into one artifact | `PermissionGenerator` |
| `Checker` | orchestrator that runs producers and aggregates, or a pass/fail gate | `ProjectChecker`, `VersionChecker` |

When introducing a new finding-producer, pick the suffix from this
table — never invent a new one without extending this table first.

### Adding an `ErrorCode` variant

1. Add one `Variant => "WIRE_STRING"` line to the `wire_enum!` block above
   `error::Error`; the schema derives from its `ALL`.
2. Add a typed variant to `error::Error` with `#[error(...)]` mapping, the
   matching `code()` arm, and a `hint()` arm where the caller can act on it.

### Adding a config section

1. Add the field to `Config` and its substruct, the substruct carrying
   `#[serde(deny_unknown_fields)]` (`every_section_refuses_a_key_it_does_not_declare`).
2. Add a validation arm to `Config::validate`.
3. Add a unit test in `config/mod.rs` that constructs an invalid config
   and asserts the matching `ErrorCode`.
4. Regenerate `schemas/harness.schema.json` (`schema_sync`).

### Adding a finding emit site

Every `Finding` must carry an actionable `hint`. There are no
`hint: None` production sites — the audit guard is that the absence is
visible at code review time.

### Time

`jiff` only, never raw `SystemTime` arithmetic. Today is
`Timestamp::now().to_zoned_datetime(TimeZone::UTC).date()`, and a span of days
on a `Timestamp` is `SignedDuration::from_hours(days * 24)`, because `Timestamp`
arithmetic refuses calendar units.
