---
paths:
  - "**/*.rs"
governs:
  concept: rust source conventions
  live_truth:
    - src
  # <!-- harnex-fill: re-point live_truth at this project's real source roots -->
---

# Rust conventions

Decisions this project made that its formatter, linter and type checker do not
hold.

## Errors

<!-- harnex-fill: error type in use — `thiserror`, `anyhow`, `snafu`, custom -->

## Module shape

<!-- harnex-fill: doc-comment discipline in existing `mod.rs` files, if any -->

## Concurrency

<!-- harnex-fill: async runtime in `Cargo.toml` — tokio, async-std, smol, none -->
