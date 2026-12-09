//! Validator for `.claude/routines/*.md`.
//!
//! Shape only: the closed frontmatter grammar `harness_core::routines`
//! owns, `when` included — a routine without one was installed and never
//! given its first tick, and a missing field is tree shape, not calendar.
//! Where a routine STANDS — scheduled or overdue — is the query's answer,
//! deliberately not a finding: a gate whose result moves with the clock alone
//! gives a different verdict every day over an unchanged tree.
//!
//! ## What this module refuses to do
//!
//! - Never read the calendar. Shape is the only question here.
//! - Never modify input files.

use std::path::Path;

use crate::config::RoutinesPolicy;
use crate::envelope::{Finding, Location, Severity};
use crate::routines::RoutineDecl;

pub struct RoutineValidator;

impl RoutineValidator {
    pub fn new(_policy: &RoutinesPolicy) -> Self {
        Self
    }

    pub fn validate_file(&self, path: &Path) -> Vec<Finding> {
        let contents = match super::read_text(path) {
            Ok(contents) => contents,
            Err(finding) => return vec![finding],
        };
        self.validate_text(&contents, path)
    }

    pub fn validate_text(&self, content: &str, path: &Path) -> Vec<Finding> {
        match RoutineDecl::from_file(content, path) {
            Ok(_) => Vec::new(),
            Err(e) => vec![Finding {
                slug: "routine-invalid".into(),
                severity: Severity::Major,
                location: Location::line(path.to_path_buf(), 1),
                message: e.to_string(),
                hint: Some(
                    "a routine declares `when` (YYYY-MM-DD, its next tick), `cadence`, `owner` \
                     and `prompt`; one that should not run is deleted, never left unscheduled"
                        .into(),
                ),
            }],
        }
    }
}

impl<'p> crate::validate::SurfaceValidator<'p> for RoutineValidator {
    type Policy = RoutinesPolicy;
    const SLUG: &'static str = "validate.routines";
    const GLOB: &'static str = ".claude/routines/*.md";

    fn policy(config: &'p crate::config::Config) -> Option<&'p Self::Policy> {
        config.validate.as_ref()?.routines.as_ref()
    }

    fn build(policy: &'p Self::Policy) -> Self {
        Self::new(policy)
    }

    fn validate_path(&self, path: &Path) -> Vec<Finding> {
        self.validate_file(path)
    }
}
