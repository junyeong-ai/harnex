//! # guard — Claude Code runtime adapter
//!
//! - [`project_dir`] — the `${CLAUDE_PROJECT_DIR}` anchor grammar, one
//!   function per field kind: a shell-interpreted `command` and a literal
//!   `args` element are not parsed alike.
//! - [`FloorAuditor`] — handles PreToolUse for Bash and the Edit tools; the
//!   enforcement-surface freeze and the hook-bypass tripwire ([`floor`]).
//! - [`deliver`] — handles PreToolUse for Read and the Edit tools inside a subagent;
//!   returns, as `additionalContext`, each instruction governing the file that
//!   has not entered the subagent's window.
//! - [`telemetry`] — handles PostToolUse / PostToolUseFailure; records one
//!   harness-element invocation per call through the shared `asset_of` mapping,
//!   silent and never blocking.
//!
//! ## What this module refuses to do
//!
//! - Never block an event on its own inability to evaluate it. A guard that
//!   cannot judge allows and says why on the operator's channel; only a
//!   detected floor violation blocks.
//! - Never deliver on the main thread. The runtime loads a main thread's
//!   path-scoped instructions as its reads reach their paths, and a main
//!   transcript runs to hundreds of megabytes over a long session, which a
//!   read on every call would carry past the hook's time bound — a hook killed
//!   there delivers nothing and says so to no one.
//! - Never put words of its own in front of the model beyond the statements
//!   that frame a delivery: what it delivers is the repository's instruction
//!   files, as the runtime would load them.

/// The two keys a guard writes when it allows the event and still has
/// something to say. `systemMessage` reaches the operator; `suppressOutput`
/// keeps the same line out of the transcript the model reads.
///
/// `guard floor` speaks this pair instead of the envelope, and so does a
/// `guard` invocation that does not parse; `.claude/rules/envelope.md` records
/// both as exceptions. The shipped hook arms spell the pair a
/// second time, because what they report is a binary that never ran; a
/// rename here has to reach them or they report to no one.
/// `guard_channel_prose_sync` holds every one of those to these names.
pub const OPERATOR_CHANNEL_KEY: &str = "systemMessage";
pub const SUPPRESS_OUTPUT_KEY: &str = "suppressOutput";

pub mod deliver;
pub mod floor;
pub mod project_dir;
pub mod telemetry;

pub use deliver::Delivery;
pub use floor::{FloorAuditor, FloorDecision};
pub use project_dir::{path_in_argument, paths_in_command};
pub use telemetry::{EmitOutcome, HARNESS_INVOCATION_KIND, OUTCOME_FIELD, SURFACE_FIELD};
