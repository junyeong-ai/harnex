//! # routines — scheduled harness tasks whose record is git
//!
//! A routine (`.claude/routines/<slug>.md`) gives a recurring harness task a
//! cadence: `when` is the next due date, `prompt` the work, and the body what
//! the next tick compares against. A tick ends in the commit that does its
//! work, which moves `when` to the next tick and carries the result in its
//! body — git keeps every tick, so a tick leaves no file behind. [`states`]
//! computes where each routine stands against a date the caller supplies; the
//! shape gate is [`crate::validate::RoutineValidator`], which consumes
//! [`RoutineDecl::from_file`]. A routine without `when` is a shape error, so
//! one installed and never scheduled fails the gate instead of idling. A
//! retired routine is a deleted file, its reason in the deleting commit.
//!
//! ## What this module refuses to do
//!
//! - **Never gate on the calendar.** Overdue is schedule state, not a
//!   defect: it surfaces through the query and the session surface, never
//!   through `check` — a finding that appears by clock alone would make
//!   every gate's answer a function of the day it runs.
//! - **Never derive the next tick.** Completion dates are when work
//!   happened; cadence is when it should. A date derived from the last run
//!   drifts the cadence toward whenever that run happened to land, so the
//!   commit that does a tick's work sets the next `when` by hand.
//! - **Never run the prompt.** The work is the operator's session's; this
//!   module answers only what is due.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::validate::frontmatter;
use crate::wire_enum::wire_enum;

wire_enum! {
    /// Where a routine stands, computed against a supplied date.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
    #[serde(rename_all = "kebab-case")]
    pub enum RoutineState {
        /// Not yet due: `when` is after today.
        Scheduled => "scheduled",
        /// Due — today or earlier. The commit that does the work moves `when`.
        Overdue => "overdue",
    }
}

/// A routine's parsed frontmatter. Closed schema: this grammar is wholly
/// this toolkit's, so an unknown key is a typo, never an extension.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RoutineDecl {
    /// Next due date. Parsed at the boundary so an invalid date is
    /// unrepresentable rather than silently unschedulable.
    pub when: jiff::civil::Date,
    /// The human rhythm, in prose (`quarterly`, `each release`).
    pub cadence: String,
    /// Who answers for it.
    pub owner: String,
    /// The work, addressed to the session that picks it up.
    pub prompt: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRoutine {
    // Optional here so its absence is named for what it is — a routine never
    // given its first tick — rather than as a generic missing field.
    #[serde(default)]
    when: Option<String>,
    cadence: String,
    owner: String,
    prompt: String,
}

/// How a routine file failed to declare. The validator maps each to a
/// finding.
#[derive(Debug, PartialEq, Eq)]
pub enum ShapeError {
    /// No frontmatter, unterminated frontmatter, or a shape the closed
    /// schema refuses.
    Malformed(String),
    /// No `when`: installed and never given its first tick.
    MissingWhen,
    /// `when` is not a `YYYY-MM-DD` date.
    BadDate(String),
    /// A required field is empty.
    Empty(&'static str),
}

impl std::fmt::Display for ShapeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed(m) => write!(f, "routine frontmatter does not parse: {m}"),
            Self::MissingWhen => {
                write!(f, "no `when`: the routine was never given its first tick")
            }
            Self::BadDate(d) => write!(f, "`when: {d}` is not a YYYY-MM-DD date"),
            Self::Empty(field) => write!(f, "`{field}` is empty"),
        }
    }
}

impl RoutineDecl {
    /// The declaration in a routine file's text.
    pub fn from_file(content: &str, source: &Path) -> std::result::Result<Self, ShapeError> {
        let fm = frontmatter::parse_owned(content, source)
            .map_err(|e| ShapeError::Malformed(e.to_string()))?
            .ok_or_else(|| {
                ShapeError::Malformed("a routine is its frontmatter; none is present".into())
            })?;
        let raw: RawRoutine = yaml_serde::from_str(&fm.yaml_text)
            .map_err(|e| ShapeError::Malformed(e.to_string()))?;
        let when = raw.when.ok_or(ShapeError::MissingWhen)?;
        // `%m` and `%d` also take a single digit; the grammar is the date as it
        // prints, so anything else is refused rather than read into one.
        let when = jiff::civil::Date::strptime("%Y-%m-%d", &when)
            .ok()
            .filter(|date| date.to_string() == when)
            .ok_or(ShapeError::BadDate(when))?;
        for (field, value) in [
            ("cadence", &raw.cadence),
            ("owner", &raw.owner),
            ("prompt", &raw.prompt),
        ] {
            if value.trim().is_empty() {
                return Err(ShapeError::Empty(field));
            }
        }
        Ok(Self {
            when,
            cadence: raw.cadence,
            owner: raw.owner,
            prompt: raw.prompt.trim_end().to_string(),
        })
    }

    /// Where this routine stands on `today`.
    pub fn state(&self, today: jiff::civil::Date) -> RoutineState {
        // Due on the day itself: `when` is when the work becomes actionable.
        if self.when <= today {
            RoutineState::Overdue
        } else {
            RoutineState::Scheduled
        }
    }
}

/// One routine as the query reports it.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RoutineReport {
    /// The file's stem under `.claude/routines/`.
    pub slug: String,
    pub state: RoutineState,
    /// The next due date, `YYYY-MM-DD`.
    pub when: String,
    pub cadence: String,
    pub owner: String,
    /// Present so the session that picks an overdue routine up has the work
    /// in hand.
    pub prompt: String,
}

/// Every routine under `root`, with its state on `today`. A file whose shape
/// is broken is an error here — the validator names the defect, and a query
/// that skipped it silently would report a schedule with a hole.
pub fn states(root: &Path, today: jiff::civil::Date) -> Result<Vec<RoutineReport>> {
    // A directory walk rather than a glob: the pinned glob crate silently
    // skips a non-UTF-8 filename, which here would be a schedule hole
    // nothing reports. The layout is one flat directory of `.md` files.
    let dir = root.join(".claude/routines");
    let mut out = Vec::new();
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    if dir.is_dir() {
        for entry in std::fs::read_dir(&dir).map_err(|e| Error::IoFailure {
            path: dir.clone(),
            source: e,
        })? {
            let entry = entry.map_err(|e| Error::IoFailure {
                path: dir.clone(),
                source: e,
            })?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                return Err(Error::ConfigInvalid {
                    message: format!("routine file name is not UTF-8: {}", path.display()),
                    location: None,
                });
            };
            if name.ends_with(".md") {
                paths.push(path);
            }
        }
    }
    paths.sort();
    for path in paths {
        let content = std::fs::read_to_string(&path).map_err(|e| Error::IoFailure {
            path: path.clone(),
            source: e,
        })?;
        let decl = RoutineDecl::from_file(&content, &path).map_err(|e| Error::ConfigInvalid {
            message: format!("{}: {e}", path.display()),
            location: None,
        })?;
        let slug = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("collected above as UTF-8 .md names")
            .to_string();
        out.push(RoutineReport {
            slug,
            state: decl.state(today),
            when: decl.when.to_string(),
            cadence: decl.cadence,
            owner: decl.owner,
            prompt: decl.prompt,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `rename_all = "kebab-case"` spells the wire string a second time; this
    /// holds the two spellings equal, per the wire_enum convention.
    #[test]
    fn serde_and_wire_spellings_agree() {
        for state in RoutineState::ALL {
            let json = serde_json::to_string(state).unwrap();
            assert_eq!(json, format!("\"{}\"", state.as_str()));
        }
    }

    fn date(s: &str) -> jiff::civil::Date {
        jiff::civil::Date::strptime("%Y-%m-%d", s).unwrap()
    }

    fn routine(extra: &str) -> String {
        format!(
            "---\ncadence: quarterly\nowner: harness\nprompt: run the pass\n{extra}---\nstate\n"
        )
    }

    #[test]
    fn when_is_a_date_as_it_prints_and_nothing_looser() {
        let path = Path::new("r.md");
        let decl = RoutineDecl::from_file(&routine("when: 2027-03-06\n"), path).unwrap();
        assert_eq!(decl.when, date("2027-03-06"));
        for when in [
            "2027-3-6",
            "2027-03-6",
            "2027-02-30",
            "27-03-06",
            "tomorrow",
        ] {
            let error = RoutineDecl::from_file(&routine(&format!("when: {when}\n")), path);
            assert_eq!(
                error.unwrap_err(),
                ShapeError::BadDate(when.into()),
                "{when}"
            );
        }
    }

    #[test]
    fn every_state_is_reachable_and_deterministic() {
        let today = date("2026-09-01");
        for (when, expect) in [
            ("2026-10-01", RoutineState::Scheduled),
            ("2026-08-01", RoutineState::Overdue),
            // Actionable on the due day itself.
            ("2026-09-01", RoutineState::Overdue),
        ] {
            let decl =
                RoutineDecl::from_file(&routine(&format!("when: {when}\n")), Path::new("r.md"))
                    .unwrap();
            assert_eq!(decl.state(today), expect, "{when}");
        }
    }

    #[test]
    fn each_shape_deviation_is_its_own_error() {
        for (extra, expect) in [
            ("when: next-quarter\n", "YYYY-MM-DD"),
            ("", "never given its first tick"),
            ("when:\n", "never given its first tick"),
            ("when: 2026-10-01\nunknown_key: x\n", "does not parse"),
        ] {
            let err = RoutineDecl::from_file(&routine(extra), Path::new("r.md")).unwrap_err();
            assert!(err.to_string().contains(expect), "{extra}: {err}");
        }
        let empty =
            "---\nwhen: 2026-10-01\ncadence: quarterly\nowner: harness\nprompt: \"  \"\n---\n";
        let err = RoutineDecl::from_file(empty, Path::new("r.md")).unwrap_err();
        assert_eq!(err, ShapeError::Empty("prompt"));
        assert!(
            RoutineDecl::from_file("no frontmatter\n", Path::new("r.md")).is_err(),
            "a routine is its frontmatter"
        );
    }

    #[test]
    fn a_fence_inside_the_prompt_is_the_prompts_text() {
        let text = "---\ncadence: quarterly\nowner: harness\nprompt: |\n  Compare snapshots.\n  --- separator ---\n  Keep dispositions.\nwhen: 2026-10-01\n---\n";
        let decl = RoutineDecl::from_file(text, Path::new("r.md")).unwrap();
        assert!(decl.prompt.ends_with("Keep dispositions."), "{decl:?}");
        assert_eq!(decl.when, date("2026-10-01"));
    }

    #[test]
    fn a_fence_may_trail_whitespace() {
        let text = "--- \nwhen: 2026-10-01\ncadence: quarterly\nowner: harness\nprompt: run the pass\n---  \n";
        let decl = RoutineDecl::from_file(text, Path::new("r.md")).unwrap();
        assert_eq!(decl.prompt, "run the pass");

        // Only YAML's blanks may: a line other whitespace follows is text.
        let text = "---\nwhen: 2026-10-01\ncadence: quarterly\nowner: harness\nprompt: \"first\n---\u{3000}\n third\"\n---\n";
        let decl = RoutineDecl::from_file(text, Path::new("r.md")).unwrap();
        assert_eq!(decl.prompt, "first ---\u{3000} third");
    }

    #[test]
    fn a_routine_behind_a_byte_order_mark_is_read() {
        let decl = RoutineDecl::from_file(
            &format!("\u{feff}{}", routine("when: 2026-10-01\n")),
            Path::new("r.md"),
        )
        .unwrap();
        assert_eq!(decl.cadence, "quarterly");
    }

    #[test]
    fn states_reads_the_tree_and_refuses_a_broken_schedule() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(".claude/routines");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("curate.md"), routine("when: 2026-08-01\n")).unwrap();
        std::fs::write(dir.join("census.md"), routine("when: 2026-10-01\n")).unwrap();
        let reports = states(root.path(), date("2026-09-01")).unwrap();
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].slug, "census");
        assert_eq!(reports[0].state, RoutineState::Scheduled);
        assert_eq!(reports[0].when, "2026-10-01");
        assert_eq!(reports[1].state, RoutineState::Overdue);

        // Never scheduled is a hole in the schedule, not a state of it.
        std::fs::write(dir.join("unscheduled.md"), routine("")).unwrap();
        assert!(states(root.path(), date("2026-09-01")).is_err());
    }
}
