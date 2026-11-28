//! # lifecycle — promotion / retirement / consumer detection
//!
//! Treats harness elements (rules, skills, hooks) as nodes with lifecycle.
//! Promotion surfaces candidates that crossed (instances × time) thresholds
//! and lays every open wording out by tag for the reader who judges what the
//! thresholds cannot; retirement classifies stale + unused + silent elements; consumer detection
//! finds every file referencing a slug;
//! the decision ledger records human-authored promote / reject / defer / demote
//! decisions.
//!
//! [`RetirementSweeper`] is the top-level retirement runner: it walks every
//! `[[kinds]]` declaration, finds the matching consumer detector, classifies
//! each glob-matched file, and derives the `Silent` signal automatically
//! by scanning the telemetry ledger for slug string occurrences.
//!
//! ## What this module refuses to do
//!
//! - Never auto-promote / auto-retire. A promotion decision takes explicit
//!   human-authored text through the [`LifecycleDecisionRecorder`] verbs; a
//!   retirement is the operator's too, and its commit body records it.
//! - Never invent observation or decision text — callers supply both.
//! - Never silently delete ledger records on rotation.

use std::path::Path;

use crate::error::{Error, Result};

pub mod consumer;
pub mod decision;
pub mod decision_recorder;
pub mod observation;
pub mod retire;
pub mod retirement;

pub use consumer::{ConsumerAsk, ConsumerDetector};
pub use decision::{DecisionLedger, DecisionRecord, PromotionDecision};
pub use decision_recorder::{
    CandidateSurvey, LedgerReader, LifecycleDecisionRecorder, LiveObservations, ObservationGroup,
    ResolvedGroup, TagObservations,
};
pub use observation::{Observation, ObservationLedger};
pub use retire::{RetirementSweeper, SweepOutcome};
pub use retirement::{
    LastChange, RetirementClassifier, RetirementOutcome, RetirementSignal, SilenceState,
    last_changes, slug_of,
};

/// Whether a ledger directory is there to be read, for the one caller shape
/// both ledgers have: absent is an empty result, present is a scan, and
/// anything else fails.
///
/// Absent has to mean nothing has been written yet, and only that. Two other
/// states reach the same branch and neither is an empty ledger. A path this
/// process cannot stat is one it did not read — `exists` reports that as
/// false. And a directory symlink whose target has moved away still resolves
/// to nothing, which `try_exists` also reports as false, while the operator
/// configured a ledger and its records are somewhere: `path_guard` sanctions
/// an ancestor symlink deliberately, so this is a configuration to repair
/// rather than a state that cannot arise. `symlink_metadata` separates them
/// because it stats the link instead of following it.
pub(crate) fn ledger_dir_present(dir: &Path) -> Result<bool> {
    let io = |source| Error::IoFailure {
        path: dir.to_path_buf(),
        source,
    };
    match dir.try_exists() {
        Ok(true) => Ok(true),
        Ok(false) => match std::fs::symlink_metadata(dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Ok(_) => Err(io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "ledger path is a symlink with no target",
            ))),
            Err(e) => Err(io(e)),
        },
        Err(e) => Err(io(e)),
    }
}

/// The grouping key of a wording: lowercased, whitespace collapsed. Both
/// ledgers key by it, the observation's text on read and the decision's
/// `normalized_text` as written, so a decision names the group whose key it
/// carries.
pub(crate) fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Whether a directory entry is one of a ledger's record files.
///
/// The filename suffix, not `Path::extension`, which answers `None` for a
/// leading-dot name: a record filed as `.jsonl` is a record, and a scan that
/// skips it is a read that comes back short. The encoder refuses the tag that
/// produces that name, so nothing writes one now; this is what still reads the
/// ones an older build wrote.
pub(crate) fn is_ledger_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".jsonl"))
}

/// Encode a tag into a filesystem-safe ledger filename stem. A tag is a
/// semantic grouping key (it may be namespaced, e.g. `rust/async`); the
/// real tag is always stored in the JSONL record body, so the filename
/// only needs to be safe and deterministic. Any character outside
/// `[A-Za-z0-9._-]` is percent-encoded — injective (so distinct tags never
/// collide into one ledger) and free of path separators (`/` → `%2F`,
/// `\` → `%5C`). Without this, a `/` in a tag would write into a
/// subdirectory the flat ledger reader never scans, silently losing the
/// observation from promotion candidates. `.` is left intact: the caller
/// always appends a `.jsonl` suffix, so the stem can never form a bare
/// `.`/`..` path component.
///
/// An empty tag is refused here rather than encoded, because it is the one
/// input whose stem yields a filename the readers cannot see: `.jsonl` is a
/// dotfile with no extension, so it passes every write and matches no scan.
/// This is the boundary — both ledgers append through it, so what is written
/// is what can be read back.
pub(crate) fn tag_filename_stem(tag: &str) -> Result<String> {
    if tag.trim().is_empty() {
        return Err(Error::LifecycleTagEmpty);
    }
    let mut out = String::with_capacity(tag.len());
    for b in tag.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tag_filename_tests {
    use super::tag_filename_stem;
    use crate::error::{Error, Result};

    fn stem(tag: &str) -> String {
        tag_filename_stem(tag).unwrap()
    }

    #[test]
    fn path_separators_are_encoded() {
        assert_eq!(stem("rust/async"), "rust%2Fasync");
        assert!(!stem("a/b/c").contains('/'));
        assert!(!stem("a\\b").contains('\\'));
    }

    #[test]
    fn dots_pass_through_safely() {
        // `.` is safe: the caller appends `.jsonl`, so a `..` tag yields the
        // stem `..` → filename `...jsonl`, a single ordinary filename, never
        // a traversal component.
        assert_eq!(stem(".."), "..");
        assert_eq!(stem("v1.2"), "v1.2");
    }

    #[test]
    fn safe_tags_pass_through_and_are_injective() {
        assert_eq!(stem("error-handling"), "error-handling");
        // `%` itself is encoded, so a literal tag cannot collide with an
        // encoded one.
        assert_ne!(stem("a/b"), stem("a%2Fb"));
    }

    #[test]
    fn every_accepted_tag_yields_a_filename_the_scan_matches() {
        // The stem is only safe if the readers can still see the file. Both
        // ledgers scan for a `jsonl` extension, so a stem that leaves the
        // filename extensionless writes a record nothing reads back.
        for tag in ["naming", "rust/async", "..", "v1.2", "a%2Fb", "  padded  "] {
            let name = format!("{}.jsonl", stem(tag));
            assert_eq!(
                std::path::Path::new(&name)
                    .extension()
                    .and_then(|e| e.to_str()),
                Some("jsonl"),
                "tag {tag:?} files as {name}, which the ledger scan skips"
            );
        }
    }

    #[test]
    fn an_empty_tag_is_refused_rather_than_filed_where_nothing_reads_it() {
        for tag in ["", "   ", "\t\n"] {
            assert!(
                matches!(
                    tag_filename_stem(tag) as Result<String>,
                    Err(Error::LifecycleTagEmpty)
                ),
                "tag {tag:?} must be refused: its stem files as `.jsonl`, which every scan skips"
            );
        }
    }
}
