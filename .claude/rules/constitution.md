# Constitution

## I. Pure determinism

No async runtime. No network at command time, except `harnex ask serve`: it
listens on 127.0.0.1 for one answer set from the person, under a time limit
it cannot run without, and opens no outbound connection. No AI / agent /
server dependencies. `rayon` is the only permitted concurrency primitive.

## II. JSON envelope is the only output contract

Every CLI command emits exactly one JSON object on stdout —
`{ok, data, warnings[]}` on success, `{ok, error}` on failure. Exit 0 =
success, advisory findings included; 1 = a gating finding or a result that did
not pass; 2 = runtime failure. No prose on stdout.
`.claude/rules/envelope.md` owns the explicit raw-output and hook exceptions.

## III. Single safe write module

Every file mutation routes through `harness_core::path_guard` — either
`write_atomic` (full replace via temp + rename) or `append_line`
(append-only ledgers). Both enforce traversal rejection + symlink-write
rejection. CLI handlers MUST NOT call `std::fs::write` directly.
`.claude/rules/file-mutation.md` owns the locked telemetry append exception.

## IV. Config validates at load time

`Config::validate` rejects any configuration the runtime cannot honor.
Duplicate names, unknown strategies, unresolvable references, malformed
schemas — all fail at load, never silently at runtime.

## V. Closed schemas

Toolkit-owned schemas reject fields outside their declared shape at the
boundary. External frontmatter follows the upstream schema; unknown-key
rejection is opt-in where the upstream surface can grow independently.

## VI. Typed errors, stable codes

Every failure is a variant of `harness_core::error::Error` with a stable
`ErrorCode`. The string serialisation of `ErrorCode` is a public contract:
changing it is a break, and `making-changes.md` owns the release a break
ships in.

## VII. No project vocabulary

Source code carries no project-specific names, slugs, or thresholds.
Every project-specific shape derives from `harness.toml`.

## VIII. A sentence stays only for what goes wrong without it

An instruction file here or in the plugin holds a sentence only where a current
model would get something wrong without it that no compiler, test or command
output would show. What is rare and hard to undo, or silent when it fails,
outranks what is frequent. How a rule was arrived at belongs to the commit body.
`plugins/harnex/reference/keep-soften-cut.md` owns where the line falls.

## IX. Single source of truth, guarded by a test

Every fact with more than one representation has exactly one owner; the
others are generated or verified from it by a test that fails on drift.
Permission rules live in `policy/profiles.rs`; the plugin templates are a
tested projection (`policy_template_sync`). Schemas are emitted from the
types. A fact maintained by hand in two places — or a duplication no test
can catch — is forbidden. Prose that restates an enforced rule names the
owner instead of re-listing it.
