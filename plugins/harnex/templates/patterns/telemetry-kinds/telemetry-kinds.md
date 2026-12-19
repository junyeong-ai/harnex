---
paths:
  - "harness.toml"
governs:
  concept: the closed-schema telemetry ledger and what may cross into it
  live_truth:
    - harness.toml
---

# Telemetry — what may enter the ledger

- Give every `[[telemetry.kinds]]` a closed `payload_schema`, with no field that
  could hold a tool's arguments, a file's contents or text a person typed.
  Nothing takes it out of the ledger again.
- Leave the name and the schema of `harness_invocation` as they are. The hook
  that records it drops a record the schema refuses, and says nothing.
- Set `invocation_kind = "harness_invocation"` only on a `[[kinds]]` of skills or
  sub-agents. A rule is loaded and not invoked, so with this key `harnex
  lifecycle retire` calls every rule silent as soon as one skill runs.
- A `silent` verdict is worth only the days since the hook was installed. Before
  a whole silence window has passed, do not retire anything on it.
