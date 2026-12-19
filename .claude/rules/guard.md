---
paths:
  - "crates/harness-core/src/guard/**"
governs:
  concept: the Claude Code hook adapter
  live_truth:
    - crates/harness-core/src/guard
---

# guard — Claude Code runtime adapter

Each module's doc owns its contract: `project_dir` the anchor grammar, `floor`
and the files under it the tripwire, the freeze, the grant and the sandbox
projection, `deliver` and `telemetry` their own. `.claude/rules/envelope.md`
owns what each command writes on each outcome. What follows holds across them.

- **Wire the tripwire and the freeze as separate PreToolUse entries.** Their
  costs differ: the freeze sends every edit to `harness.toml` and the settings
  files through the operator's grant, which a repository editing its own harness
  pays on ordinary work, while the tripwire refuses only a command that skips
  the hook stack.
- **Keep the tripwire free of configuration.** `harness.toml` is frozen against
  the Edit tools and not against Bash, so a tripwire gated on it would be one
  `rm` away. `FloorAuditor::undeclared` stands it up wherever there is no
  declaration to read.
- **Reaching the hook timeout is a guard failing, not a guard being slow.** The
  hook is killed, the tool call proceeds, and neither the operator nor the model
  is told (`plugins/harnex/reference/spec-facts.md`). What a guard reads per
  call is therefore a correctness property: bound it, as `command_line.rs`
  bounds its scan and `deliver` leaves the main thread's transcript alone.
- **Keep "entered" in `session::context::EnteredContext`** and its transcript
  reading in `session::record`. `guard deliver` decides by it and `session
  facts` measures the same question over every window, so two readings would let
  the arm and its measure disagree.
