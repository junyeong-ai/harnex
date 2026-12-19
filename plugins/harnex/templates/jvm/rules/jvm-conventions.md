---
paths:
  - "**/*.java"
  - "**/*.kt"
  - "**/*.kts"
governs:
  concept: jvm source conventions
  live_truth:
    - src
  # <!-- harnex-fill: re-point live_truth at this project's real source roots -->
---

# JVM conventions

## Errors

<!-- harnex-fill: how a failure is reported — checked or unchecked exceptions, a sealed result type, Kotlin `Result`, a library -->

## Nullability

<!-- harnex-fill: how absence crosses a Java and Kotlin boundary — `Optional`, `@Nullable` annotations, Kotlin's null types -->

## Dependencies

<!-- harnex-fill: where a version is declared, if not beside the dependency — a version catalog, a BOM -->
