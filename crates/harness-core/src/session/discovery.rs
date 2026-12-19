//! # discovery — declared roots to absolute transcript paths
//!
//! It also answers where one subagent's transcript lies, from the path a hook
//! fired inside that subagent is handed ([`subagent_transcript`]).
//!
//! Transcript roots are machine-global (`~/.claude/projects`), which is the
//! one place this crate reaches outside `${CLAUDE_PROJECT_DIR}`. That path
//! therefore lives in `harness.toml` and never in source: a built-in default
//! would put one machine's layout into a binary shipped to other machines.
//!
//! Every path this module returns is absolute. Claude Code names its project
//! directories after the encoded working directory, so they begin with `-`
//! (`~/.claude/projects/-Users-me-work-repo/`). A relative path to one parses
//! as a flag in any tool that takes them, and the failure is silence rather
//! than an error — two measurement passes during this module's design returned
//! empty output that way.
//!
//! The environment is read once, in [`discover`]; [`expand_home`] is a pure
//! function of its arguments so the expansion rule is testable without a
//! process-wide mutation this crate forbids.
//!
//! ## What this module refuses to do
//!
//! - Never return a relative path.
//! - Never treat an unreadable root as an empty one. A root that cannot be
//!   walked is an error; a corpus that is genuinely empty is an empty list,
//!   and the two must not arrive looking alike.
//! - Never expand a home reference it cannot resolve. `~` without `HOME` is
//!   reported, not silently left literal to match nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result, with_causes};

const TRANSCRIPT_EXTENSION: &str = "jsonl";

/// Resolve a leading `~` against `home`.
///
/// Only the bare `~` and a `~/` prefix are expanded — `~other-user` is a shell
/// convention this crate has no business reimplementing, and is left alone.
fn expand_home(raw: &str, home: Option<&OsStr>) -> Result<PathBuf> {
    let rest = if raw == "~" {
        ""
    } else if let Some(r) = raw.strip_prefix("~/") {
        r
    } else {
        return Ok(PathBuf::from(raw));
    };
    let home = home.ok_or_else(|| Error::SessionRootUnreadable {
        path: PathBuf::from(raw),
        message: "root begins with '~' but HOME is not set".into(),
    })?;
    Ok(Path::new(home).join(rest))
}

/// Transcripts of one session, together.
///
/// A subagent's transcript carries its parent's `sessionId` and lives beside
/// the parent's file, so reading the two independently puts a subagent's work
/// outside every instruction the parent gave. Grouping them lets the caller
/// merge by time and attribute it.
///
/// The group key is the longest ancestor `P` for which `P.jsonl` is also in
/// the set — the parent transcript names the directory its subagents sit in.
/// A file with no such parent is its own group, so an unfamiliar layout costs
/// the merge and never a wrong attribution.
pub fn group_by_session(files: &[PathBuf]) -> Vec<Vec<PathBuf>> {
    let stems: BTreeSet<&Path> = files
        .iter()
        .filter(|f| f.extension().and_then(|e| e.to_str()) == Some("jsonl"))
        .filter_map(|f| f.file_stem().map(|_| f.as_path()))
        .collect();
    let is_transcript = |p: &Path| -> bool {
        let mut candidate = p.to_path_buf();
        candidate.set_extension("jsonl");
        stems.contains(candidate.as_path())
    };

    let mut groups: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for file in files {
        let mut key = file.clone();
        key.set_extension("");
        let mut ancestor = file.parent();
        while let Some(dir) = ancestor {
            if is_transcript(dir) {
                key = dir.to_path_buf();
                break;
            }
            ancestor = dir.parent();
        }
        groups.entry(key).or_default().push(file.clone());
    }
    groups.into_values().collect()
}

/// Every transcript under `roots`, absolute and deduplicated, in stable order.
///
/// Roots may overlap; a file reached through two of them appears once. Order is
/// lexicographic so a run is reproducible and a diff between runs is about the
/// corpus rather than about directory iteration.
pub fn discover(roots: &[String]) -> Result<Vec<PathBuf>> {
    discover_with_home(roots, std::env::var_os("HOME").as_deref())
}

fn discover_with_home(roots: &[String], home: Option<&OsStr>) -> Result<Vec<PathBuf>> {
    let mut found = BTreeSet::new();

    for raw in roots {
        let root = expand_home(raw, home)?;
        let root = root
            .canonicalize()
            .map_err(|e| Error::SessionRootUnreadable {
                path: root.clone(),
                message: e.to_string(),
            })?;

        for entry in walkdir::WalkDir::new(&root).follow_links(false) {
            let entry = entry.map_err(|e| Error::SessionRootUnreadable {
                path: e.path().unwrap_or(&root).to_path_buf(),
                message: with_causes(&e),
            })?;
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if path.extension().and_then(OsStr::to_str) == Some(TRANSCRIPT_EXTENSION) {
                found.insert(path.to_path_buf());
            }
        }
    }
    Ok(found.into_iter().collect())
}

/// The directory a session's subagent transcripts sit in, every spawn depth
/// alike, below the directory the session's own transcript is in.
const SUBAGENTS_DIRECTORY: &str = "subagents";

/// What a subagent's transcript is named, before its `agent_id`.
const AGENT_TRANSCRIPT_PREFIX: &str = "agent-";

/// The transcript of the subagent `agent_id`, from the `transcript_path` a
/// hook fired inside it was handed.
///
/// The runtime writes a session to `<dir>/<session>.jsonl` and each of its
/// subagents, at every spawn depth, to
/// `<dir>/<session>/subagents/agent-<agent_id>.jsonl`. Which of those
/// `transcript_path` names inside a subagent the hooks page does not say, so
/// either is read: the subagent's own file is taken as it is, a sibling in the
/// subagents directory leads to it, and the session's file leads to its
/// directory. `None` for an `agent_id` that is not one path component, which
/// names no file of that layout.
pub fn subagent_transcript(transcript_path: &Path, agent_id: &str) -> Option<PathBuf> {
    let mut parts = Path::new(agent_id).components();
    if !matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(_)), None)
    ) {
        return None;
    }
    let name = format!("{AGENT_TRANSCRIPT_PREFIX}{agent_id}.{TRANSCRIPT_EXTENSION}");
    let dir = transcript_path.parent()?;
    if dir.file_name() == Some(OsStr::new(SUBAGENTS_DIRECTORY)) {
        return Some(dir.join(name));
    }
    let session = transcript_path.file_stem()?;
    Some(dir.join(session).join(SUBAGENTS_DIRECTORY).join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(paths: &[&Path]) -> Vec<String> {
        paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn discovers_transcripts_recursively_as_absolute_paths() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("-Users-me-repo").join("subagents");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(dir.path().join("-Users-me-repo/a.jsonl"), "").unwrap();
        std::fs::write(nested.join("agent-1.jsonl"), "").unwrap();
        std::fs::write(dir.path().join("-Users-me-repo/notes.md"), "").unwrap();

        let found = discover_with_home(&roots(&[dir.path()]), None).unwrap();

        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|p| p.is_absolute()));
    }

    #[test]
    fn overlapping_roots_yield_each_file_once() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("a.jsonl"), "").unwrap();

        let found = discover_with_home(&roots(&[dir.path(), &inner]), None).unwrap();

        assert_eq!(found.len(), 1);
    }

    #[test]
    fn missing_root_is_an_error_not_an_empty_corpus() {
        let dir = tempfile::tempdir().unwrap();
        let absent = dir.path().join("not-here");
        let err = discover_with_home(&roots(&[&absent]), None).unwrap_err();
        assert_eq!(err.code(), crate::error::ErrorCode::SessionRootUnreadable);
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_directory_under_a_root_is_reported_with_its_cause() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let locked = dir.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads a mode-000 directory regardless, and nothing is refused.
        let refused = std::fs::read_dir(&locked).is_err();
        let result = discover_with_home(&roots(&[dir.path()]), None);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        if !refused {
            return;
        }
        let err = result.unwrap_err();
        assert_eq!(err.code(), crate::error::ErrorCode::SessionRootUnreadable);
        let cause = std::io::Error::from_raw_os_error(13).to_string();
        assert!(err.to_string().contains(&cause), "{err}");
    }

    #[test]
    fn empty_root_is_an_empty_corpus_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            discover_with_home(&roots(&[dir.path()]), None)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn home_relative_root_resolves_against_the_given_home() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("logs")).unwrap();
        std::fs::write(dir.path().join("logs/a.jsonl"), "").unwrap();

        let found =
            discover_with_home(&["~/logs".to_string()], Some(dir.path().as_os_str())).unwrap();

        assert_eq!(found.len(), 1);
    }

    #[test]
    fn home_relative_root_without_home_is_reported() {
        let err = discover_with_home(&["~/logs".to_string()], None).unwrap_err();
        assert_eq!(err.code(), crate::error::ErrorCode::SessionRootUnreadable);
    }

    #[test]
    fn a_tilde_inside_a_path_is_not_a_home_reference() {
        let expanded = expand_home("/tmp/a~b", None).unwrap();
        assert_eq!(expanded, PathBuf::from("/tmp/a~b"));
    }
}

#[cfg(test)]
mod grouping_tests {
    use super::{group_by_session, subagent_transcript};
    use std::path::PathBuf;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn subagent_transcript_is_found_from_the_session_s_file_or_any_subagent_s() {
        let own = p("/c/proj/s1/subagents/agent-a7.jsonl");
        assert_eq!(
            subagent_transcript(&p("/c/proj/s1.jsonl"), "a7"),
            Some(own.clone())
        );
        assert_eq!(subagent_transcript(&own, "a7"), Some(own.clone()));
        assert_eq!(
            subagent_transcript(&p("/c/proj/s1/subagents/agent-parent.jsonl"), "a7"),
            Some(own)
        );
    }

    #[test]
    fn subagent_transcript_refuses_an_id_that_is_not_one_file_name() {
        for id in ["", ".", "..", "../s2", "a/b"] {
            assert_eq!(
                subagent_transcript(&p("/c/proj/s1.jsonl"), id),
                None,
                "{id:?}"
            );
        }
    }

    #[test]
    fn a_subagent_transcript_joins_the_session_that_names_its_directory() {
        let files = vec![
            p("/c/proj/s1.jsonl"),
            p("/c/proj/s1/subagents/a.jsonl"),
            p("/c/proj/s1/subagents/nested/b.jsonl"),
            p("/c/proj/s2.jsonl"),
        ];

        let groups = group_by_session(&files);

        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].len(), 3, "the parent and both of its subagents");
        assert_eq!(groups[1], vec![p("/c/proj/s2.jsonl")]);
    }

    #[test]
    fn a_transcript_with_no_parent_is_its_own_group() {
        let files = vec![p("/c/proj/orphan/subagents/a.jsonl")];

        let groups = group_by_session(&files);

        assert_eq!(groups, vec![vec![p("/c/proj/orphan/subagents/a.jsonl")]]);
    }
}
