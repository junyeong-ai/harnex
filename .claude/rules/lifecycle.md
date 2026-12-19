---
paths:
  - "crates/harness-core/src/lifecycle/**"
governs:
  concept: the retirement sweep
  live_truth:
    - crates/harness-core/src/lifecycle
---

# lifecycle — retirement / consumer detection

The module docs own the three signals, how silence is measured, how an artifact
is dated and what the sweep skips. One reading crosses out of the module:

NoConsumers counts citations, not loads. A path-scoped rule enters context
when the runtime reads a file it governs, and that leaves no citation
anywhere — so zero consumers on a rule says how often its name is written,
never whether it is used. The load question has an owner: `retire.md` answers it
from `facts.harness.rule_loads`, and states the window that evidence needs.
