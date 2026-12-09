//! # lifecycle — retirement / consumer detection
//!
//! Treats harness elements (rules, skills, hooks) as nodes with a lifecycle
//! and answers when one has stopped earning its context cost: retirement
//! classifies stale + unused + silent elements, and consumer detection finds
//! every file referencing a slug.
//!
//! [`RetirementSweeper`] is the top-level retirement runner: it walks every
//! `[[kinds]]` declaration, finds the matching consumer detector, classifies
//! each glob-matched file through [`RetirementClassifier`], and derives the
//! `Silent` signal by scanning the invocation record each kind declares.
//! [`last_changes`] dates every artifact from the repository's history, and
//! [`ConsumerDetector`] reads each file the project owns once for every slug
//! a sweep asks about.
//!
//! ## What this module refuses to do
//!
//! - Never auto-retire. A verdict is evidence for the operator; the
//!   retirement is theirs, and its commit body records it.
//! - Never date an artifact by its modification time — a checkout writes
//!   every file's.
//! - Never infer silence from a record its kind does not declare.

pub mod consumer;
pub mod retire;
pub mod retirement;

pub use consumer::{ConsumerAsk, ConsumerDetector};
pub use retire::{RetirementSweeper, SweepOutcome};
pub use retirement::{
    LastChange, RetirementClassifier, RetirementOutcome, RetirementSignal, SilenceState,
    last_changes, slug_of,
};
