---
paths:
  - "crates/harness-core/src/**"
governs:
  concept: the single safe write module
  live_truth:
    - crates/harness-core/src/path_guard.rs
---

# File mutation

Every write to a project file goes through `path_guard::write_atomic` or
`path_guard::append_line`; `path_guard.rs` owns what they enforce and why a
symlink is refused at the leaf alone.

Pin a filename derived from input to a single path component before handing it
over: neither function can tell a derived `a/b` from a declared one.

Exception: `telemetry::JsonlStorage::append` applies the guards directly
(not via `append_line`) because its advisory-lock + rotation critical
section holds the file handle open across operations, incompatible with
`append_line`'s self-contained open-write-close cycle.
