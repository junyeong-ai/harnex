//! # Typed errors with stable codes
//!
//! Every failure in the toolkit is a variant of [`Error`]. The
//! `ErrorCode::as_str` mapping is a stable public contract — changing
//! a variant's string form is a break (constitution VI).
//!
//! ## What this module refuses to do
//!
//! - Never use string matching to identify errors. Consumers pattern-match
//!   on [`ErrorCode`] or downcast via [`Error::code`].
//! - Never bury an io error without a path. Every IO failure carries the
//!   exact path that triggered it.

use std::path::PathBuf;

use thiserror::Error as ThisError;

use crate::envelope::Location;
use crate::wire_enum::wire_enum;

pub type Result<T> = std::result::Result<T, Error>;

wire_enum! {
    /// Stable, kebab-screaming-snake error codes that appear in the JSON
    /// envelope `error.code` field. Mapping is a public contract.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ErrorCode {
        ConfigInvalid => "CONFIG_INVALID",
        ConfigNotFound => "CONFIG_NOT_FOUND",
        ConfigVersionMismatch => "CONFIG_VERSION_MISMATCH",
        PathTraversal => "PATH_TRAVERSAL",
        PathSymlinkRefused => "PATH_SYMLINK_REFUSED",
        IoFailure => "IO_FAILURE",
        PolicyProfileUnknown => "POLICY_PROFILE_UNKNOWN",
        PolicyRuleInert => "POLICY_RULE_INERT",
        PolicyRuleMisleading => "POLICY_RULE_MISLEADING",
        PolicyVersionFailure => "POLICY_VERSION_FAILURE",
        ValidateFrontmatterMalformed => "VALIDATE_FRONTMATTER_MALFORMED",
        ValidateFrontmatterInvalid => "VALIDATE_FRONTMATTER_INVALID",
        GuardHookInputInvalid => "GUARD_HOOK_INPUT_INVALID",
        AuditGitFailure => "AUDIT_GIT_FAILURE",
        CheckGitFailure => "CHECK_GIT_FAILURE",
        LifecycleGitFailure => "LIFECYCLE_GIT_FAILURE",
        GovernsQueryUnresolvable => "GOVERNS_QUERY_UNRESOLVABLE",
        ContextTargetInvalid => "CONTEXT_TARGET_INVALID",
        ContextPageMissing => "CONTEXT_PAGE_MISSING",
        SessionRootUnreadable => "SESSION_ROOT_UNREADABLE",
        SessionCoverageBelowFloor => "SESSION_COVERAGE_BELOW_FLOOR",
        SessionWindowUnattributed => "SESSION_WINDOW_UNATTRIBUTED",
        SessionBaselineLabelRejected => "SESSION_BASELINE_LABEL_REJECTED",
        SessionBaselineNotComparable => "SESSION_BASELINE_NOT_COMPARABLE",
        SessionBaselineUnreadable => "SESSION_BASELINE_UNREADABLE",
        AskInputInvalid => "ASK_INPUT_INVALID",
        AskListenFailed => "ASK_LISTEN_FAILED",
        AskBrowserUnopened => "ASK_BROWSER_UNOPENED",
        ProbeGitFailure => "PROBE_GIT_FAILURE",
        ProbeCommitUnshared => "PROBE_COMMIT_UNSHARED",
        ProbeNotACopy => "PROBE_NOT_A_COPY",
        ProbeInUse => "PROBE_IN_USE",
        ProbeUnread => "PROBE_UNREAD",
        TrendGitFailure => "TREND_GIT_FAILURE",
    }
}

#[derive(Debug, ThisError)]
pub enum Error {
    #[error("config invalid: {message}")]
    ConfigInvalid {
        message: String,
        location: Option<Location>,
    },

    #[error("harness.toml not found from {path:?} upward")]
    ConfigNotFound { path: PathBuf },

    #[error("config requires harnex {required}, this binary is {actual}")]
    ConfigVersionMismatch { required: String, actual: String },

    #[error("path traversal refused: {path:?}")]
    PathTraversal { path: PathBuf },

    #[error("refusing to write through symlink: {path:?}")]
    PathSymlinkRefused { path: PathBuf },

    #[error("io failure on {path:?}: {source}")]
    IoFailure {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("policy profile unknown: '{name}'")]
    PolicyProfileUnknown { name: String },

    #[error("permission rule {rule:?} in {field} is never consulted: {reason}")]
    PolicyRuleInert {
        field: &'static str,
        rule: String,
        reason: String,
        hint: String,
    },

    #[error("permission rule {rule:?} in {field} reaches other than it reads: {reason}")]
    PolicyRuleMisleading {
        field: &'static str,
        rule: String,
        reason: String,
        hint: String,
    },

    #[error("policy version check failed: {message}")]
    PolicyVersionFailure { message: String },

    #[error("frontmatter malformed in {path:?}: {message}")]
    ValidateFrontmatterMalformed { path: PathBuf, message: String },

    #[error("frontmatter invalid in {path:?}: {message}")]
    ValidateFrontmatterInvalid { path: PathBuf, message: String },

    #[error("guard hook input invalid: {message}")]
    GuardHookInputInvalid { message: String },

    #[error("git command failed: {message}")]
    AuditGitFailure { message: String },

    #[error("git cannot answer: {message}")]
    CheckGitFailure { message: String },

    #[error("git command failed: {message}")]
    LifecycleGitFailure { message: String },

    #[error("governs query cannot resolve inside the project: '{query}'")]
    GovernsQueryUnresolvable { query: String },

    /// `location` is the target as the caller wrote it.
    #[error("context target {:?} refused: {message}", .location.path)]
    ContextTargetInvalid { location: Location, message: String },

    #[error("there is no page {number}; the text has {pages}, counted from 1")]
    ContextPageMissing { number: usize, pages: usize },

    #[error("session root {path} unreadable: {message}")]
    SessionRootUnreadable { path: PathBuf, message: String },

    #[error("session coverage {observed:.3} is below the configured floor {floor:.3}: {message}")]
    SessionCoverageBelowFloor {
        observed: f64,
        floor: f64,
        message: String,
    },

    /// A window with nothing to measure, which is not a low measurement. It
    /// carries no ratio because none was taken: reporting the absence as `0.000
    /// below a floor of 0.000` states a measurement and a comparison that never
    /// happened, and sends the reader to a floor that was not the reason.
    #[error("no turn in the window was attributed to a person: {message}")]
    SessionWindowUnattributed { message: String },

    #[error("baseline label '{label}' rejected: {message}")]
    SessionBaselineLabelRejected { label: String, message: String },

    #[error("baselines cannot be compared: {message}")]
    SessionBaselineNotComparable { message: String },

    #[error("{path}: {message}")]
    SessionBaselineUnreadable { path: PathBuf, message: String },

    #[error("{path}: {message}")]
    AskInputInvalid { path: PathBuf, message: String },

    #[error("could not listen on 127.0.0.1: {source}")]
    AskListenFailed {
        #[source]
        source: std::io::Error,
    },

    #[error("could not open {url} in a browser: {reason}")]
    AskBrowserUnopened { url: String, reason: String },

    #[error("git could not make the copy: {message}")]
    ProbeGitFailure { message: String },

    #[error("commit {commit} is in the copy {copy:?} alone, not in the repository it came from")]
    ProbeCommitUnshared { commit: String, copy: PathBuf },

    #[error("{path:?} is not the top of a copy `harnex probe open` made")]
    ProbeNotACopy { path: PathBuf },

    /// `holders` is each process as its number and name.
    #[error("{path:?} is the working directory of {holders}")]
    ProbeInUse { path: PathBuf, holders: String },

    #[error("{path:?} was left as it is, because what would go with it is not known: {message}")]
    ProbeUnread { path: PathBuf, message: String },

    #[error("git cannot answer: {message}")]
    TrendGitFailure { message: String },
}

impl Error {
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::ConfigInvalid { .. } => ErrorCode::ConfigInvalid,
            Self::ConfigNotFound { .. } => ErrorCode::ConfigNotFound,
            Self::ConfigVersionMismatch { .. } => ErrorCode::ConfigVersionMismatch,
            Self::PathTraversal { .. } => ErrorCode::PathTraversal,
            Self::PathSymlinkRefused { .. } => ErrorCode::PathSymlinkRefused,
            Self::IoFailure { .. } => ErrorCode::IoFailure,
            Self::PolicyProfileUnknown { .. } => ErrorCode::PolicyProfileUnknown,
            Self::PolicyRuleInert { .. } => ErrorCode::PolicyRuleInert,
            Self::PolicyRuleMisleading { .. } => ErrorCode::PolicyRuleMisleading,
            Self::PolicyVersionFailure { .. } => ErrorCode::PolicyVersionFailure,
            Self::ValidateFrontmatterMalformed { .. } => ErrorCode::ValidateFrontmatterMalformed,
            Self::ValidateFrontmatterInvalid { .. } => ErrorCode::ValidateFrontmatterInvalid,
            Self::GuardHookInputInvalid { .. } => ErrorCode::GuardHookInputInvalid,
            Self::AuditGitFailure { .. } => ErrorCode::AuditGitFailure,
            Self::CheckGitFailure { .. } => ErrorCode::CheckGitFailure,
            Self::LifecycleGitFailure { .. } => ErrorCode::LifecycleGitFailure,
            Self::GovernsQueryUnresolvable { .. } => ErrorCode::GovernsQueryUnresolvable,
            Self::ContextTargetInvalid { .. } => ErrorCode::ContextTargetInvalid,
            Self::ContextPageMissing { .. } => ErrorCode::ContextPageMissing,
            Self::SessionRootUnreadable { .. } => ErrorCode::SessionRootUnreadable,
            Self::SessionCoverageBelowFloor { .. } => ErrorCode::SessionCoverageBelowFloor,
            Self::SessionWindowUnattributed { .. } => ErrorCode::SessionWindowUnattributed,
            Self::SessionBaselineLabelRejected { .. } => ErrorCode::SessionBaselineLabelRejected,
            Self::SessionBaselineNotComparable { .. } => ErrorCode::SessionBaselineNotComparable,
            Self::SessionBaselineUnreadable { .. } => ErrorCode::SessionBaselineUnreadable,
            Self::AskInputInvalid { .. } => ErrorCode::AskInputInvalid,
            Self::AskListenFailed { .. } => ErrorCode::AskListenFailed,
            Self::AskBrowserUnopened { .. } => ErrorCode::AskBrowserUnopened,
            Self::ProbeGitFailure { .. } => ErrorCode::ProbeGitFailure,
            Self::ProbeCommitUnshared { .. } => ErrorCode::ProbeCommitUnshared,
            Self::ProbeNotACopy { .. } => ErrorCode::ProbeNotACopy,
            Self::ProbeInUse { .. } => ErrorCode::ProbeInUse,
            Self::ProbeUnread { .. } => ErrorCode::ProbeUnread,
            Self::TrendGitFailure { .. } => ErrorCode::TrendGitFailure,
        }
    }

    pub fn hint(&self) -> Option<&str> {
        match self {
            Self::ConfigNotFound { .. } => {
                Some("create harness.toml at the project root (see examples/)")
            }
            Self::ConfigVersionMismatch { .. } => Some(
                "install a harnex release that harness.toml's [meta] harnex_version admits \
                 (curl -fsSL https://github.com/junyeong-ai/harnex/raw/main/scripts/install.sh \
                 | bash -s -- --version <tag>), or move that pin after reading what the newer \
                 release changed",
            ),
            Self::PathTraversal { .. } => Some("paths must not contain '..' segments"),
            Self::GovernsQueryUnresolvable { .. } => {
                Some("pass a project-relative path, or an absolute path under the project root")
            }
            Self::ContextTargetInvalid { .. } => Some(
                "name each file the work touches, relative to the project or absolute, inside a repository",
            ),
            Self::ContextPageMissing { .. } => Some(
                "start at page 1: the text may have changed since the page that named this one",
            ),
            Self::PathSymlinkRefused { .. } => {
                Some("delete the symlink or write to a non-symlink path")
            }
            Self::PolicyProfileUnknown { .. } => Some(
                "name a built-in profile; a rule of the project's own goes in [policy.permissions] extra_allow, extra_ask or extra_deny",
            ),
            Self::PolicyRuleInert { hint, .. } => Some(hint),
            Self::PolicyRuleMisleading { hint, .. } => Some(hint),
            Self::ValidateFrontmatterMalformed { .. } => {
                Some("frontmatter must be `---`-delimited YAML at the top of the file")
            }
            Self::GuardHookInputInvalid { .. } => {
                Some("hook stdin must be JSON matching the Claude Code event schema")
            }
            Self::AuditGitFailure { .. } => Some(
                "the fill-marker scan reads the files git says the project owns; ensure git is installed and the working directory is a repository",
            ),
            Self::CheckGitFailure { .. } => Some(
                "the message names what git could not answer, which needs git installed, the working directory in a repository and, for a ref named by `--since` or `[validate] budget_base`, a clone that holds the ref, its history and its files",
            ),
            Self::LifecycleGitFailure { .. } => Some(
                "retirement asks git which files the project owns and when each last changed, which needs git installed, a repository with its full history, and each path readable under the name its directory lists; the message names what failed",
            ),
            Self::SessionRootUnreadable { .. } => Some(
                "check [session] roots in harness.toml: every root must name a readable directory",
            ),
            Self::SessionCoverageBelowFloor { .. } => Some(
                "widen the window, or lower [session] coverage_floor once you accept the bias it admits",
            ),
            Self::SessionWindowUnattributed { .. } => Some(
                "widen the window with --since: `baseline save` starts where the last window of the same scope ended, and nothing was asked of this project since then",
            ),
            Self::SessionBaselineLabelRejected { .. } => Some(
                "choose a label no earlier baseline used; the ledger is append-only and a label names one window",
            ),
            Self::SessionBaselineNotComparable { .. } => Some(
                "a comparison needs two recorded windows of the same scope that do not overlap; `baseline save` starts where the last window of that scope ended",
            ),
            Self::SessionBaselineUnreadable { .. } => Some(
                "the line named is not a window this build can place: move the ledger aside and record the next window from here",
            ),
            Self::AskInputInvalid { .. } => Some(
                "the file named breaks the schema `harnex export schema asks` (an asks file) or `ask-outcome` (an answered record) describes; correct what the message names",
            ),
            Self::AskListenFailed { source }
                if source.kind() == std::io::ErrorKind::PermissionDenied =>
            {
                Some(
                    "a sandboxed session on macOS may not bind a local port: set `sandbox.network.allowLocalBinding` to true, or add `harnex ask serve:*` to `sandbox.excludedCommands` to run the command outside the sandbox",
                )
            }
            Self::AskBrowserUnopened { .. } => Some(
                "run it again with `--no-open` and give the person the address it prints on stderr",
            ),
            Self::ProbeGitFailure { .. } => Some(
                "open it from a checkout whose repository holds the commit and its files; the message names what git refused",
            ),
            Self::ProbeCommitUnshared { .. } => Some(
                "bring the commit to the original first: `git fetch <copy> <commit>` in a checkout of it",
            ),
            Self::ProbeNotACopy { .. } => Some("pass the path `harnex probe open` gave, whole"),
            Self::ProbeInUse { .. } => Some(
                "stop what runs there, or run this from outside the copy where the process is your own shell",
            ),
            Self::ProbeUnread { .. } => Some(
                "put right what the message names — where it is the history, that is read from the repository `git config harnex.probeSource` names in the copy — or delete the directory yourself if nothing in it should stay",
            ),
            Self::TrendGitFailure { .. } => Some(
                "the message names what git refused; the weeks are read from the history and the files of the ref `[trend] branch` names, so the clone has to hold both",
            ),
            _ => None,
        }
    }

    pub fn location(&self) -> Option<&Location> {
        match self {
            Self::ConfigInvalid { location, .. } => location.as_ref(),
            Self::ContextTargetInvalid { location, .. } => Some(location),
            _ => None,
        }
    }
}

/// `error` followed by each cause under it, as `error: cause: …`. A library
/// error whose `Display` leaves its cause to `source()` would otherwise drop
/// the reason, such as the OS error, from the message.
pub(crate) fn with_causes(error: &dyn std::error::Error) -> String {
    std::iter::successors(Some(error), |e| e.source())
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
}

#[cfg(test)]
mod hint_tests {
    #[test]
    fn only_a_refused_bind_is_told_about_the_sandbox() {
        let listen = |kind| super::Error::AskListenFailed {
            source: std::io::Error::from(kind),
        };
        let refused = listen(std::io::ErrorKind::PermissionDenied);
        assert!(
            refused.hint().is_some_and(
                |h| h.contains("allowLocalBinding") && h.contains("harnex ask serve:*")
            )
        );
        assert_eq!(listen(std::io::ErrorKind::AddrInUse).hint(), None);
    }
}
