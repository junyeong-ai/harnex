---
paths:
  - "crates/harness-core/src/export.rs"
  - "crates/harness-core/src/envelope.rs"
  - "crates/harness-core/src/config/**"
governs:
  concept: JSON Schema emission from the toolkit types
  live_truth:
    - crates/harness-core/src/export.rs
    - schemas/harness.schema.json
---

# export — JSON Schema emission

`schema_for(SchemaTarget)` emits draft-2020-12 JSON Schema for the
toolkit's user-facing types. Powered by `schemars`; its `semver1` feature
gives `semver::Version` a schema. A `jiff::Timestamp` field names
`#[schemars(with = "crate::export::TimestampSchema")]`
(`Option<crate::export::TimestampSchema>` for an optional one) — the derive
does not compile without it.

When adding a new schema target:
1. Add a `JsonSchema` derive to the public type (or define a shape struct
   in `envelope.rs` for envelope-like contracts).
2. Add one `Variant => "wire-string"` line to the `SchemaTarget` wire_enum
   (`ALL` and `from_str` are generated) + a match arm in `schema_for` —
   the exhaustive match forces it.
3. List the target nowhere else: README points at
   `harnex export schema --help`, whose possible values
   `schema_target_values` reads from `SchemaTarget::ALL`.

`error-codes` derives from `ErrorCode::ALL` (the single source) via
`error_code_strings()` — no parallel hand-maintained list; `wire_enum!`
generates `ALL` from the declaration, so it cannot miss a variant.

`all` bundles every other target, derived from `SchemaTarget::ALL`; the
`all_schemas_emits_every_named_target` test iterates `ALL` too, so a new
target is covered without touching either.
