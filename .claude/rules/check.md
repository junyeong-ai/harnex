---
paths:
  - "crates/harness-core/src/check.rs"
governs:
  concept: the unified validation gate
  live_truth:
    - crates/harness-core/src/check.rs
---

# check — unified validation gate

The calls in `ProjectChecker::run` are the arm set, and each arm's doc says what
it asks.

When adding a new glob-driven validator:
1. Implement `harness_core::validate::SurfaceValidator` on it — the config
   accessor, the glob, and the slug. The shared `run_surface_validator` then
   supplies the skipped-vs-ran contract, the `--since` filter, and the file
   count; never copy that body.
2. Add one `run_surface_validator::<V>` call in `ProjectChecker::run`.
3. Include the slug in `check_runs_every_enabled_validator` and in
   `check_skips_validators_with_no_config_section`.

Any other arm is a method of its own, and holds to these:

- **Record the slug in `run` or in `skipped`, never in neither.** An absent
  config section goes to `skipped` with the reason, and so does an arm that
  judged nothing because it could not read its input.
- **An arm whose verdict on one file turns on another ignores `--since`.** A
  change to the other file alone is what breaks the unchanged one, so a
  diff-windowed filter reads the breakage as nothing to check. Such an arm
  counts nothing into `files_scanned`, except `evidence`, which opens every file
  it reads the way a surface validator does.
- **One defect has one reporter.** Shape stays with the validators, and an arm
  over the same files asks only the question that needs the tree.
- **A git that cannot answer fails the run only where a ref was named to answer
  from**: `--since`, and `[validate] budget_base` past a budget. Anywhere else
  the arm is declared unmeasured and the rest is read.
