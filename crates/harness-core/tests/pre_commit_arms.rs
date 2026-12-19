//! What the shipped pre-commit does with the arms in `pre-commit.d/`, and the
//! code its secret scan reports findings under.
//!
//! A commit gate an agent meets reports one failure per attempt if the hook
//! stops at the first, and the agent pays a commit round-trip for each. So
//! every arm runs and the commit is blocked if any failed — except on a
//! signal, which is someone stopping the commit. And an arm is most often the
//! project's own test suite, so it runs without the variables through which
//! git ties a hook to the repository being committed. The hook is exercised
//! through the template under every bash on the machine; this repository's copy
//! is held byte-identical to it by `adopted_scaffold_matches_templates`.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

mod common;

/// A leak code has to survive the shell that carries it and stay clear of
/// every code already spoken for: 0 is a clean scan, 1 is how gitleaks itself
/// fails, 2 is shell misuse, 126 and 127 are an unexecutable or absent
/// command, and anything past 255 wraps — 256 arrives as 0, which turns a
/// finding into a clean scan. 128 and up are signals, and 130 is the one to
/// picture: the Ctrl-C an operator lands on a slow scan would report as
/// flagged secrets and steer them to the hatch that stops scanning for good.
const LEAK_CODE_RANGE: std::ops::RangeInclusive<i64> = 3..=125;

fn template() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/harnex/templates/common/git-hooks/pre-commit")
}

/// A hook directory holding the template and one arm per `(name, status)`.
/// Each arm leaves a mark named after itself before it exits.
fn hooks(arms: &[(&str, u8)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::copy(template(), dir.path().join("pre-commit")).expect("copy the hook");
    let armed = dir.path().join("pre-commit.d");
    std::fs::create_dir(&armed).expect("pre-commit.d");
    for (name, status) in arms {
        let arm = armed.join(name);
        std::fs::write(
            &arm,
            format!("#!/bin/sh\ntouch \"$(dirname \"$0\")/../ran-{name}\"\nexit {status}\n"),
        )
        .expect("write arm");
        std::fs::set_permissions(&arm, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    dir
}

fn commit(bash: &str, dir: &Path) -> Output {
    Command::new(bash)
        .arg(dir.join("pre-commit"))
        .env("HARNEX_SKIP_GITLEAKS", "1")
        .output()
        .expect("run the hook")
}

fn ran(dir: &Path, name: &str) -> bool {
    dir.join(format!("ran-{name}")).exists()
}

#[test]
fn every_arm_runs_and_any_failure_blocks_the_commit() {
    for bash in common::bashes() {
        let dir = hooks(&[("10-lint", 1), ("20-test", 0), ("30-check", 2)]);
        let out = commit(bash, dir.path());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{bash}: {stderr}");
        for name in ["10-lint", "20-test", "30-check"] {
            assert!(ran(dir.path(), name), "{bash}: {name} never ran");
        }
        assert!(
            stderr.contains("10-lint (exit 1)") && stderr.contains("30-check (exit 2)"),
            "{bash}: the block names each failed arm: {stderr}"
        );
    }
}

#[test]
fn an_interrupted_arm_stops_the_commit_there() {
    for bash in common::bashes() {
        let dir = hooks(&[("10-lint", 130), ("20-test", 0)]);
        let out = commit(bash, dir.path());
        assert_eq!(out.status.code(), Some(130), "{bash}");
        assert!(
            !ran(dir.path(), "20-test"),
            "{bash}: an arm ran after the interrupt"
        );
    }
}

#[test]
fn passing_arms_let_the_commit_through() {
    for bash in common::bashes() {
        let dir = hooks(&[("10-lint", 0), ("20-test", 0)]);
        let out = commit(bash, dir.path());
        assert_eq!(
            out.status.code(),
            Some(0),
            "{bash}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// How a commit is asked for, the index git hands the hook for it, and what it
/// commits out of a staged `staged`, a changed `tracked` and both.
const COMMITS: [(&[&str], &[&str]); 3] = [
    (&[], &["staged"]),
    (&["-a"], &["staged", "tracked"]),
    (&["tracked"], &["tracked"]),
];

/// A repository holding one commit, the hook and one arm armed where git looks
/// for hooks by default, so every work tree of it runs them.
fn armed_repository(arm: &str) -> tempfile::TempDir {
    let dir = common::project();
    let hooks = dir.path().join(".git/hooks");
    std::fs::create_dir_all(hooks.join("pre-commit.d")).expect("pre-commit.d");
    let hook = hooks.join("pre-commit");
    std::fs::copy(template(), &hook).expect("copy the hook");
    let suite = hooks.join("pre-commit.d/10-suite");
    std::fs::write(&suite, arm).expect("write arm");
    for script in [hook, suite] {
        std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    git(dir.path(), &["config", "user.name", "owner"]);
    git(dir.path(), &["config", "user.email", "owner@example.com"]);
    std::fs::write(dir.path().join("tracked"), "one").expect("tracked");
    git(dir.path(), &["add", "tracked"]);
    git(dir.path(), &["commit", "-qm", "base", "--no-verify"]);
    dir
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = common::git(dir)
        .args(args)
        .env("HARNEX_SKIP_GITLEAKS", "1")
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).expect("UTF-8")
}

/// The main checkout and a linked work tree of `repository`: git hands a hook
/// a `GIT_DIR` only in the second, and an absolute one.
fn work_trees(repository: &Path, beside: &Path) -> [PathBuf; 2] {
    let linked = beside.join("linked");
    git(
        repository,
        &["worktree", "add", "-q", linked.to_str().expect("UTF-8")],
    );
    [repository.to_path_buf(), linked]
}

/// Stage `staged`, change `tracked` without staging it, and commit as asked.
fn commit_in(tree: &Path, args: &[&str]) -> Vec<String> {
    std::fs::write(tree.join("staged"), format!("{args:?}")).expect("staged");
    std::fs::write(tree.join("tracked"), format!("{args:?}")).expect("tracked");
    git(tree, &["add", "staged"]);
    git(tree, &[&["commit", "-qm", "x"], args].concat());
    let committed = git(tree, &["show", "--format=", "--name-only", "HEAD"]);
    committed.lines().map(str::to_string).collect()
}

/// An arm that runs `command` in `directory`.
fn arm_in(directory: &Path, command: &str) -> String {
    format!("#!/bin/sh\ncd '{}' && {command}\n", directory.display())
}

#[test]
fn an_arm_that_builds_a_repository_leaves_the_one_being_committed_alone() {
    let built = tempfile::tempdir().expect("tempdir");
    let repository = armed_repository(&arm_in(
        built.path(),
        "git init -q . && git config user.name intruder",
    ));
    let beside = tempfile::tempdir().expect("tempdir");
    for tree in work_trees(repository.path(), beside.path()) {
        for (args, commits) in COMMITS {
            assert_eq!(commit_in(&tree, args), commits, "{tree:?} {args:?}");
            assert_eq!(
                git(&tree, &["config", "user.name"]),
                "owner\n",
                "{tree:?} {args:?}"
            );
        }
    }
}

#[test]
fn an_arm_that_stages_in_a_repository_it_builds_leaves_the_index_alone() {
    let built = tempfile::tempdir().expect("tempdir");
    let repository = armed_repository(&arm_in(
        built.path(),
        "git init -q . && echo >stray && git add stray",
    ));
    let beside = tempfile::tempdir().expect("tempdir");
    for tree in work_trees(repository.path(), beside.path()) {
        assert_eq!(commit_in(&tree, &[]), ["staged"], "{tree:?}");
        assert_eq!(git(&tree, &["ls-files", "stray"]), "", "{tree:?}");
    }
}

#[test]
fn an_arm_reads_what_is_being_committed() {
    let arm = "#!/bin/sh\ngit diff --cached --name-only >\"$(git rev-parse --git-dir)/judged\"\n";
    let repository = armed_repository(arm);
    let beside = tempfile::tempdir().expect("tempdir");
    for tree in work_trees(repository.path(), beside.path()) {
        let judged = git(&tree, &["rev-parse", "--absolute-git-dir"]);
        for (args, commits) in COMMITS {
            commit_in(&tree, args);
            let judged = std::fs::read_to_string(Path::new(judged.trim_end()).join("judged"))
                .expect("the arm asked git");
            assert_eq!(
                judged.lines().collect::<Vec<_>>(),
                commits,
                "{tree:?} {args:?}"
            );
        }
    }
}

/// Where only the environment names the repository, taking it away would leave
/// an arm with none, or with another that happens to hold the directory.
#[test]
fn an_arm_keeps_the_repository_git_would_not_find_without_the_variables() {
    let arm = "#!/bin/sh\ngit diff --cached --name-only >judged\n";
    let repository = armed_repository(arm);
    let another = common::project();
    let tree = another.path();
    std::fs::write(tree.join("staged"), "x").expect("staged");
    let git_dir = format!("--git-dir={}", repository.path().join(".git").display());
    let work_tree = format!("--work-tree={}", tree.display());
    git(tree, &[&git_dir, &work_tree, "add", "staged"]);
    git(tree, &[&git_dir, &work_tree, "commit", "-qm", "x"]);
    assert_eq!(
        std::fs::read_to_string(tree.join("judged")).expect("the arm asked git"),
        "staged\n"
    );
}

/// A work tree named for the commit can lie inside the repository's own, where
/// git finds the same repository without the variables and a different tree.
#[test]
fn an_arm_keeps_the_work_tree_the_commit_names() {
    let arm = "#!/bin/sh\ngit rev-parse --show-toplevel >judged\n";
    let repository = armed_repository(arm);
    let root = repository.path().canonicalize().expect("a real path");
    let nested = root.join("nested");
    std::fs::create_dir(&nested).expect("nested");
    std::fs::write(nested.join("staged"), "x").expect("staged");
    let git_dir = format!("--git-dir={}", root.join(".git").display());
    let work_tree = format!("--work-tree={}", nested.display());
    git(&nested, &[&git_dir, &work_tree, "add", "staged"]);
    git(&nested, &[&git_dir, &work_tree, "commit", "-qm", "x"]);
    assert_eq!(
        std::fs::read_to_string(nested.join("judged")).expect("the arm asked git"),
        format!("{}\n", nested.display())
    );
}

/// Every run above sets `HARNEX_SKIP_GITLEAKS`, so the code the scan reports
/// findings under is read off the template rather than exercised.
#[test]
fn the_secret_scan_gives_its_findings_a_code_the_shell_carries_intact() {
    let hook = std::fs::read_to_string(template()).expect("read the hook");
    let raw = hook
        .lines()
        .find_map(|line| line.trim().strip_prefix("GITLEAKS_LEAK_CODE="))
        .expect("the shipped pre-commit declares a distinct code for findings");
    let code: i64 = raw
        .trim()
        .parse()
        .unwrap_or_else(|e| panic!("GITLEAKS_LEAK_CODE={raw} is not a number ({e})"));
    assert!(
        LEAK_CODE_RANGE.contains(&code),
        "GITLEAKS_LEAK_CODE={code} is outside {LEAK_CODE_RANGE:?} — outside it the code \
         either collides with one the scan or the shell already uses, or wraps past 255 \
         and arrives as a different one, and a finding stops being distinguishable from \
         a clean scan"
    );
}
