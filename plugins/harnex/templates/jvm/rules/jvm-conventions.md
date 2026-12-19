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

Decisions this project made that its formatter, linter and type checker do not
hold.

## Errors

<!-- harnex-fill: exception discipline in use — checked exceptions, a sealed
     result type, Kotlin `Result`, a library such as Arrow or Vavr -->

## Nullability

<!-- harnex-fill: how absence is expressed — `Optional`, `@Nullable`/`@NonNull`
     annotations, Kotlin's own null types, none -->

## Testing

<!-- harnex-fill: framework and assertion library — JUnit 5, JUnit 4, Kotest,
     Spock; AssertJ, Truth, Hamcrest, kotlin.test -->

## Dependencies

<!-- harnex-fill: how versions are declared — Gradle version catalog
     (`gradle/libs.versions.toml`), a BOM / dependency-management block,
     inline coordinates -->
