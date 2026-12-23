//! `harnex probe` against real repositories: what a copy shares with the
//! repository it came from, and what it cannot reach.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;

/// The setting that leads from a copy to the directory its original keeps
/// shared state in. A project's own tools read it with git, so no answer of
/// harnex's shows that it was renamed or came to name another directory.
const SOURCE: &str = "harnex.probeSource";

/// A repository with one commit, and a directory of its own for the copies.
struct Project {
    root: TempDir,
    temporary: TempDir,
}

struct Ran {
    exit: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Ran {
    fn json(&self) -> Value {
        serde_json::from_str(&self.stdout).unwrap_or_else(|e| panic!("{e}: {}", self.stdout))
    }
}

fn run(dir: &Path, program: &str, args: &[&str], env: &[(&str, &Path)]) -> Ran {
    let mut command = Command::new(program);
    command.current_dir(dir).args(args).stdin(Stdio::null());
    for variable in ["GIT_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE"] {
        command.env_remove(variable);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    let output = command.output().unwrap();
    Ran {
        exit: output.status.code(),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let identity = ["-c", "user.name=t", "-c", "user.email=t@example.test"];
    let ran = run(dir, "git", &[&identity, args].concat(), &[]);
    assert_eq!(ran.exit, Some(0), "git {args:?}: {}", ran.stderr);
    ran.stdout.trim_end().to_owned()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

impl Project {
    fn new() -> Self {
        let project = Self {
            root: TempDir::new().unwrap(),
            temporary: TempDir::new().unwrap(),
        };
        git(project.root(), &["init", "-q", "-b", "main"]);
        write(&project.root().join("a.txt"), "one\n");
        git(project.root(), &["add", "a.txt"]);
        git(project.root(), &["commit", "-qm", "first"]);
        project
    }

    fn root(&self) -> &Path {
        self.root.path()
    }

    fn declare(&self, prepare: &Value) {
        let version = env!("CARGO_PKG_VERSION");
        let text =
            format!("[meta]\nharnex_version = \"{version}\"\n[probe]\nprepare = {prepare}\n");
        write(&self.root().join("harness.toml"), &text);
    }

    fn harnex(&self, dir: &Path, args: &[&str], env: &[(&str, &Path)]) -> Ran {
        let env = [env, &[("TMPDIR", self.temporary.path())]].concat();
        run(dir, env!("CARGO_BIN_EXE_harnex"), args, &env)
    }

    fn open(&self, args: &[&str]) -> PathBuf {
        let args = [&["probe", "open", "--raw"], args].concat();
        let ran = self.harnex(self.root(), &args, &[]);
        assert_eq!(ran.exit, Some(0), "{}{}", ran.stdout, ran.stderr);
        PathBuf::from(ran.stdout.trim_end())
    }

    fn close(&self, copy: &Path) -> Ran {
        self.harnex(
            self.root(),
            &["probe", "close", copy.to_str().unwrap()],
            &[],
        )
    }
}

#[test]
fn a_copy_reads_as_the_original_and_writes_nothing_of_it() {
    let project = Project::new();
    let root = project.root();
    git(root, &["branch", "kept"]);
    git(root, &["tag", "v1"]);
    let away = TempDir::new().unwrap();
    let address = away.path().to_str().unwrap();
    git(away.path(), &["init", "-q", "--bare"]);
    git(root, &["remote", "add", "origin", address]);
    git(root, &["config", "remote.origin.pushurl", address]);
    // As a checked-out pull request from a fork leaves its branch.
    git(root, &["branch", "fork"]);
    for (key, value) in [
        ("branch.fork.remote", address),
        ("branch.fork.pushRemote", address),
        ("branch.fork.merge", "refs/heads/fork"),
        ("remote.pushDefault", address),
        ("core.fsmonitor", "true"),
    ] {
        git(root, &["config", key, value]);
    }
    // Two that differ in case alone, which a fetch brings into one file.
    let commit = git(root, &["rev-parse", "HEAD"]);
    let fetched =
        ["Fix", "fix", "main"].map(|name| format!("{commit} refs/remotes/origin/{name}\n"));
    write(&root.join(".git/packed-refs"), &fetched.concat());
    let head = "refs/remotes/origin/HEAD";
    git(root, &["symbolic-ref", head, "refs/remotes/origin/main"]);
    git(root, &["branch", "-q", "--set-upstream-to=origin/main"]);
    git(root, &["config", "filter.upper.smudge", "tr a-z A-Z"]);
    write(&root.join(".git/info/attributes"), "*.txt filter=upper\n");
    write(&root.join("a.txt"), "not committed\n");
    let refs = git(root, &["for-each-ref"]);

    let copy = project.open(&[]);
    let mode = std::fs::metadata(&copy).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
    assert_eq!(git(&copy, &["for-each-ref"]), refs);
    assert_eq!(
        git(&copy, &["symbolic-ref", head]),
        "refs/remotes/origin/main"
    );
    assert_eq!(git(&copy, &["remote", "get-url", "origin"]), address);
    let upstream = git(&copy, &["rev-parse", "--abbrev-ref", "main@{upstream}"]);
    assert_eq!(upstream, "origin/main");
    assert_eq!(
        std::fs::read_to_string(copy.join("a.txt")).unwrap(),
        "ONE\n"
    );
    assert_eq!(git(&copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "HEAD");

    git(&copy, &["commit", "-q", "--allow-empty", "-m", "tried"]);
    git(&copy, &["branch", "-f", "main", "HEAD"]);
    git(&copy, &["branch", "-D", "kept"]);
    assert_eq!(git(root, &["for-each-ref"]), refs);
    let pushed = run(
        &copy,
        "git",
        &["push", "origin", "HEAD:refs/heads/new"],
        &[],
    );
    assert_ne!(pushed.exit, Some(0));
    git(&copy, &["switch", "-q", "fork"]);
    assert_ne!(run(&copy, "git", &["push"], &[]).exit, Some(0));
    assert_eq!(git(away.path(), &["for-each-ref"]), "");
    assert_eq!(git(&copy, &["config", "core.fsmonitor"]), "false");
}

/// A linked worktree has settings and a choice of files of its own, and the
/// user's settings can have a condition on where a repository lies.
#[test]
fn a_copy_reads_what_git_reads_where_it_is_opened() {
    let project = Project::new();
    let root = project.root();
    write(&root.join("one/f"), "1\n");
    write(&root.join("two/f"), "2\n");
    git(root, &["add", "one", "two"]);
    git(root, &["commit", "-qm", "folders"]);
    git(root, &["config", "extensions.worktreeConfig", "true"]);
    git(root, &["worktree", "add", "-q", "linked"]);
    let linked = root.join("linked");
    git(&linked, &["config", "--worktree", "user.name", "worktree"]);
    git(&linked, &["sparse-checkout", "set", "one"]);
    let place = root.canonicalize().unwrap();
    let global = project.temporary.path().join("global");
    let here = project.temporary.path().join("here");
    write(
        &here,
        "[user]\nemail = here@example.test\n[core]\nabbrev = 9\n",
    );
    // Of two values the last holds, so the order is the original's too.
    let include = format!(
        "[includeIf \"gitdir:{}/\"]\npath = {}\n[core]\nabbrev = 12\n",
        place.display(),
        here.display()
    );
    write(&global, &include);

    let env = [("GIT_CONFIG_GLOBAL", global.as_path())];
    // Given to a command, a setting is not the repository's to hand on.
    let given = [
        ("GIT_CONFIG_COUNT", Path::new("1")),
        ("GIT_CONFIG_KEY_0", Path::new("user.name")),
        ("GIT_CONFIG_VALUE_0", Path::new("given")),
    ];
    let opened = project.harnex(
        &linked,
        &["probe", "open", "--raw"],
        &[&env[..], &given].concat(),
    );
    let copy = PathBuf::from(opened.stdout.trim_end());
    let read = |key| run(&copy, "git", &["config", key], &env).stdout;
    assert_eq!(read("user.email"), "here@example.test\n");
    assert_eq!(read("user.name"), "worktree\n");
    assert_eq!(Path::new(read(SOURCE).trim_end()), place.join(".git"));
    assert_eq!(read("core.abbrev"), "12\n");
    assert!(copy.join("one").exists() && !copy.join("two").exists());
}

/// A linked worktree runs the hooks installed beside the shared settings, or
/// those of a directory the settings name. The commit can hold that directory
/// without the hook, or with one that cannot be run before it is installed.
#[test]
fn a_commit_in_a_copy_meets_the_hooks_of_the_original() {
    for (hooks, committed, is_outright, own) in [
        (".git/hooks", None, false, ".git/hooks"),
        ("hooks", Some(0o755), false, "hooks"),
        ("hooks", Some(0o755), true, "hooks"),
        ("hooks", Some(0o644), true, ".git/hooks"),
        ("hooks", None, true, ".git/hooks"),
    ] {
        let case = format!("{hooks} committed {committed:?} outright {is_outright}");
        let project = Project::new();
        let root = project.root();
        let hook = root.join(hooks).join("commit-msg");
        write(&hook, "#!/bin/sh\nexit 1\n");
        let set_mode = |mode| std::fs::set_permissions(&hook, PermissionsExt::from_mode(mode));
        if hooks == "hooks" {
            write(&root.join("hooks/README"), "what each does\n");
            git(root, &["add", "hooks/README"]);
            if let Some(mode) = committed {
                set_mode(mode).unwrap();
                git(root, &["add", "hooks/commit-msg"]);
            }
            git(root, &["commit", "-qm", "hooks"]);
            let outright = root.join(hooks);
            let named = if is_outright {
                outright.to_str().unwrap()
            } else {
                hooks
            };
            git(root, &["config", "core.hooksPath", named]);
        }
        set_mode(0o755).unwrap();
        let copy = project.open(&[]);
        let args = ["-c", "user.name=t", "-c", "user.email=t@example.test"];
        let args = [&args[..], &["commit", "--allow-empty", "-m", "x"]].concat();
        assert_eq!(run(&copy, "git", &args, &[]).exit, Some(1), "{case}");
        // Where one is edited to try it, and where an installer writes.
        let found = copy.join(git(&copy, &["rev-parse", "--git-path", "hooks"]));
        assert_eq!(found, copy.join(own), "{case}");
    }
}

#[test]
fn a_copy_opened_in_a_copy_stands_once_the_first_is_gone() {
    let project = Project::new();
    let first = project.open(&[]);
    let second = project.harnex(&first, &["probe", "open", "--raw"], &[]);
    let second = PathBuf::from(second.stdout.trim_end());
    git(
        &first,
        &["commit", "-q", "--allow-empty", "-m", "only here"],
    );
    let refused = project.harnex(&first, &["probe", "open"], &[]);
    assert_eq!(refused.exit, Some(2));
    assert_eq!(refused.json()["error"]["code"], "PROBE_COMMIT_UNSHARED");

    assert_eq!(project.close(&first).exit, Some(0));
    assert_eq!(git(&second, &["log", "--format=%s"]), "first");
    let original = project.root().canonicalize().unwrap().join(".git");
    assert_eq!(Path::new(&git(&second, &["config", SOURCE])), original);
}

#[test]
fn prepare_runs_in_the_copy_and_its_failure_keeps_it() {
    let project = Project::new();
    let root = project.root();
    let script = "pwd > ran; printf %s \"$TOOLS$GIT_INDEX_FILE\" > tools; echo said; exit 3";
    project.declare(&json!(["sh", "-c", script]));
    let tools = root.join("env/bin");
    std::fs::create_dir_all(&tools).unwrap();
    let index = root.join(".git/other");
    let env = [("TOOLS", tools.as_path()), ("GIT_INDEX_FILE", &index)];

    let ran = project.harnex(root, &["probe", "open"], &env);
    assert_eq!(ran.exit, Some(1), "{}", ran.stdout);
    assert_eq!(ran.stderr, "said\n");
    let answer = ran.json();
    assert_eq!(answer["data"]["prepared"], false);
    assert_eq!(answer["warnings"][0]["code"], "probe-prepare-failed");
    let copy = PathBuf::from(answer["data"]["path"].as_str().unwrap());
    let written = |name: &str| std::fs::read_to_string(copy.join(name)).unwrap();
    assert_eq!(written("ran"), format!("{}\n", copy.display()));
    assert_eq!(Path::new(&written("tools")), copy.join("env/bin"));

    // An environment activated in the main checkout is not a copy's either,
    // wherever the copy is opened from.
    git(root, &["worktree", "add", "-q", "linked"]);
    let linked = root.join("linked");
    std::fs::copy(root.join("harness.toml"), linked.join("harness.toml")).unwrap();
    let from_linked = project.harnex(&linked, &["probe", "open"], &env).json();
    let copy = PathBuf::from(from_linked["data"]["path"].as_str().unwrap());
    let tools = std::fs::read_to_string(copy.join("tools")).unwrap();
    assert_eq!(Path::new(&tools), copy.join("env/bin"));

    let raw = project.harnex(root, &["probe", "open", "--raw"], &env);
    assert_eq!(raw.exit, Some(1));
    let copy = PathBuf::from(raw.stdout.trim_end());
    assert!(copy.join("ran").is_file(), "{}", raw.stdout);
    assert_eq!(raw.stderr.lines().last(), raw.stdout.lines().last());

    let skipped = project.harnex(root, &["probe", "open", "--no-prepare"], &env);
    assert_eq!(skipped.exit, Some(0));
    assert_eq!(skipped.json()["data"]["prepared"], false);

    project.declare(&json!(["echo", "installed"]));
    let raw = project.harnex(root, &["probe", "open", "--raw"], &[]);
    assert_eq!(raw.exit, Some(0));
    assert_eq!(raw.stderr.lines().last(), raw.stdout.lines().last());

    project.declare(&json!(["sh", "-c", "kill -9 $PPID"]));
    let stopped = project.harnex(root, &["probe", "open", "--raw"], &[]);
    assert_eq!(stopped.exit, None);
    assert!(Path::new(stopped.stdout.trim_end()).join("a.txt").is_file());
}

#[test]
fn closing_names_what_went_and_removes_a_copy_alone() {
    let project = Project::new();
    let copy = project.open(&[]);
    write(&copy.join("a.txt"), "changed\n");
    write(&copy.join("new/b.txt"), "new\n");
    git(
        &copy,
        &["commit", "-q", "--allow-empty", "-m", "left behind"],
    );
    let lost = git(&copy, &["rev-parse", "HEAD"]);
    git(&copy, &["reset", "-q", "--soft", "HEAD~1"]);

    // Where the history cannot be read, nothing says what would go.
    let moved = project.root().join("elsewhere");
    std::fs::rename(project.root().join(".git"), &moved).unwrap();
    let kept = project.close(&copy);
    assert_eq!(kept.exit, Some(2));
    let error = &kept.json()["error"];
    assert_eq!(error["code"], "PROBE_UNREAD");
    let told = format!("`git config {SOURCE}`");
    let readme = include_str!("../../../README.md");
    assert!(error["hint"].as_str().unwrap().contains(&told), "{error}");
    assert!(readme.contains(&told), "README.md does not say {told}");
    std::fs::rename(&moved, project.root().join(".git")).unwrap();

    let closed = project.close(&copy);
    assert_eq!(closed.exit, Some(0), "{}", closed.stdout);
    let answer = closed.json();
    assert_eq!(
        answer["data"]["discarded"],
        json!({
            "files": ["a.txt", "new/"],
            "commits": [{ "commit": lost, "subject": "left behind" }],
        })
    );
    assert!(!copy.exists());

    for path in [project.root().to_path_buf(), project.open(&[]).join(".git")] {
        let refused = project.close(&path);
        assert_eq!(refused.exit, Some(2));
        assert_eq!(refused.json()["error"]["code"], "PROBE_NOT_A_COPY");
        assert!(path.exists());
    }
}

/// The original's branches move on while a copy stands, and a copy can fetch.
/// Neither leaves a commit that only the copy holds.
#[test]
fn a_commit_held_elsewhere_is_not_named_as_lost() {
    let project = Project::new();
    let root = project.root();
    git(root, &["commit", "-q", "--allow-empty", "-m", "second"]);
    let copy = project.open(&[]);
    git(root, &["reset", "-q", "--hard", "HEAD~1"]);
    // Apart from the commit the original holds, or it would be fetched too.
    git(&copy, &["switch", "-q", "--orphan", "fetched"]);
    git(&copy, &["commit", "-q", "--allow-empty", "-m", "fetched"]);
    git(
        &copy,
        &["update-ref", "refs/remotes/origin/fetched", "HEAD"],
    );
    git(&copy, &["switch", "-q", "--orphan", "fresh"]);
    let answer = project.close(&copy).json();
    assert_eq!(answer["data"]["discarded"]["commits"], json!([]));
}

#[test]
fn a_copy_a_process_stands_in_stays() {
    let project = Project::new();
    let copy = project.open(&[]);
    let mut holder = Command::new("sleep")
        .arg("60")
        .current_dir(&copy)
        .spawn()
        .unwrap();
    let refused = project.close(&copy);
    holder.kill().unwrap();
    holder.wait().unwrap();
    assert_eq!(refused.exit, Some(2), "{}", refused.stdout);
    let error = &refused.json()["error"];
    assert_eq!(error["code"], "PROBE_IN_USE");
    let named = format!("{} sleep", holder.id());
    assert!(
        error["message"].as_str().unwrap().contains(&named),
        "{error}"
    );
    assert_eq!(project.close(&copy).exit, Some(0));
}

#[test]
fn a_config_that_names_no_program_is_refused() {
    let project = Project::new();
    for prepare in [json!([]), json!([""])] {
        project.declare(&prepare);
        let refused = project.harnex(project.root(), &["probe", "open"], &[]);
        assert_eq!(refused.exit, Some(2));
        assert_eq!(refused.json()["error"]["code"], "CONFIG_INVALID");
    }
}

/// A repository inside another project has the config of neither.
#[test]
fn a_config_around_the_repository_prepares_nothing() {
    let project = Project::new();
    project.declare(&json!(["false"]));
    let inner = project.root().join("inner");
    git(project.root(), &["clone", "-q", ".", "inner"]);
    let opened = project.harnex(&inner, &["probe", "open"], &[]);
    assert_eq!(opened.exit, Some(0), "{}", opened.stdout);
    assert_eq!(opened.json()["data"]["prepared"], false);
}
