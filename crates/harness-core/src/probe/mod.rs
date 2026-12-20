//! # probe — a copy of a commit to try an edit in
//!
//! A reviewer shows a defect, and an author shows that a test pins what it
//! claims, by changing the code and running something. Done in the checkout,
//! that edit lies among uncommitted work git cannot tell from it. Done in a
//! linked worktree, every branch moved and every hook installed there is the
//! checkout's own. [`open`] makes a repository apart, and [`close`] removes it.
//!
//! The copy reads as a linked worktree of the original would: the files of the
//! commit, the branches and tags as they stood, the settings ([`settings`]) and
//! the hooks. What it writes is its own, so a ref moved, a commit made, a
//! setting changed or a hook installed there reaches nothing else. The objects
//! are the original's, read through git's alternates, which git never writes
//! to. They are there as long as the original keeps them, so a copy is for the
//! work at hand.
//!
//! [`Original`] is what a copy is made from, and says which paths are its own;
//! [`Probe`] is a copy just made and what may be run in it before it is handed
//! over; [`Closed`] says what went with one; [`holders`] finds the processes
//! that would be left standing in it.
//!
//! ## What this module refuses to do
//!
//! - Never chain copies. One opened from inside another reads the original's
//!   objects, because the first is removed without asking who reads from it.
//! - Never remove a directory it did not make, by the mark [`settings`] leaves
//!   in the copy's own settings.
//! - Never ask for uncommitted edits to be undone before a copy goes. They are
//!   what it was for, so [`close`] names what it drops instead, and removes
//!   nothing it could not read.

mod holders;
mod settings;

use std::ffi::{OsStr, OsString};
use std::fs::Permissions;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::git::{self, Failure};
use crate::path_guard;

const PREFIX: &str = "harnex-probe-";

/// Files beside a repository's settings that decide what git makes of its
/// files and history.
const SHARED_FILES: [&str; 3] = ["info/attributes", "info/exclude", "shallow"];

/// Keeps a command that makes a copy from running a hook.
const NO_HOOKS: [&str; 2] = ["-c", "core.hooksPath=/dev/null"];

fn refused(Failure(message): Failure) -> Error {
    Error::ProbeGitFailure { message }
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.to_path_buf();
    |source| Error::IoFailure { path, source }
}

/// What git prints about the repository `dir` stands in.
fn ask(dir: &Path, args: &[&str]) -> std::result::Result<Vec<u8>, Failure> {
    git::printed(git::offline(dir).args(args), b"")
}

/// What git prints of `original`, the directory holding a repository's objects
/// and refs, given `input`. It is named outright, because git can be told to
/// take no such directory for a repository on finding itself in one.
fn ask_original(
    original: &Path,
    args: &[&str],
    input: &[u8],
) -> std::result::Result<Vec<u8>, Failure> {
    let mut command = git::offline(original);
    command.arg("--git-dir").arg(original).args(args);
    git::printed(&mut command, input)
}

/// `path` from `top` down, where it lies there by its name or by what links
/// in it lead to.
fn below(path: &Path, top: &Path) -> Option<PathBuf> {
    if let Ok(rest) = path.strip_prefix(top)
        && !rest.components().any(|part| part == Component::ParentDir)
    {
        return Some(rest.to_path_buf());
    }
    // It may be yet to be made, in a directory that is there.
    let (there, real) = path
        .is_absolute()
        .then(|| path.ancestors())?
        .find_map(|there| Some((there, std::fs::canonicalize(there).ok()?)))?;
    let real: PathBuf = real.iter().chain(path.strip_prefix(there).ok()?).collect();
    real.strip_prefix(top).map(Path::to_path_buf).ok()
}

/// The path git prints about `dir`.
fn path_of(dir: &Path, asked: &[&str]) -> Result<PathBuf> {
    let mut printed = ask(dir, &[&["rev-parse"], asked].concat()).map_err(refused)?;
    printed.pop();
    Ok(dir.join(OsString::from_vec(printed)))
}

/// The repository a copy is made from.
#[derive(Debug)]
struct Original {
    /// The directory that holds its objects and refs.
    common: PathBuf,
    /// Each directory that is its own, its checkouts and `common`, with the
    /// place of the like of it in a copy.
    directories: Vec<(PathBuf, &'static str)>,
}

impl Original {
    /// The one whose objects are in `common`, opened from `checkout`.
    fn new(common: PathBuf, checkout: &Path) -> Result<Self> {
        let listed = ask_original(&common, &["worktree", "list", "--porcelain"], b"");
        let mut directories = vec![(checkout.to_path_buf(), "")];
        for line in listed.map_err(refused)?.split(|&byte| byte == b'\n') {
            if let Some(path) = line.strip_prefix(b"worktree ") {
                directories.push((PathBuf::from(OsStr::from_bytes(path)), ""));
            }
        }
        // Last, as git lists a repository without a checkout as its own.
        directories.push((common.clone(), ".git"));
        Ok(Self {
            common,
            directories,
        })
    }

    /// Where a copy has the like of `path`; `None` where `path` lies outside
    /// the original. Followed as it is, one that lies in it would have what
    /// runs in the copy write to the original.
    fn counterpart(&self, path: &Path) -> Option<PathBuf> {
        let within = self.directories.iter().filter_map(|(directory, place)| {
            let below = below(path, directory)?;
            let depth = directory.components().count();
            Some((depth, Path::new(place).iter().chain(&below).collect()))
        });
        within.max_by_key(|(depth, _)| *depth).map(|(_, at)| at)
    }
}

/// A copy just made.
#[derive(Debug)]
pub struct Probe {
    pub path: PathBuf,
    /// The commit it holds.
    pub commit: String,
    original: Original,
}

/// Where in its checkout the directory `project` lies; `None` where it lies in
/// another, or in none, and a config found there is not about this one.
pub fn place(from: &Path, project: &Path) -> Result<Option<PathBuf>> {
    Ok(below(project, &path_of(from, &["--show-toplevel"])?))
}

/// Makes a copy of the commit `revision` names in the repository `from` stands
/// in.
pub fn open(from: &Path, revision: &str) -> Result<Probe> {
    let checkout = path_of(from, &["--show-toplevel"])?;
    let commit = commit(from, revision).map_err(refused)?;
    let common = match settings::original(from).map_err(refused)? {
        None => {
            let named = path_of(from, &["--git-common-dir"])?;
            std::fs::canonicalize(&named).map_err(io(&named))?
        }
        Some(common) => {
            if ask_original(&common, &["cat-file", "-e", &commit], b"").is_err() {
                return Err(Error::ProbeCommitUnshared {
                    commit,
                    copy: checkout,
                });
            }
            common
        }
    };
    let original = Original::new(common, &checkout)?;

    let temporary = std::env::temp_dir();
    // Removed again where an error ends this before the copy is whole.
    let made = tempfile::Builder::new()
        .prefix(PREFIX)
        // The temporary directory can be one every user of the machine reads.
        .permissions(Permissions::from_mode(0o700))
        .tempdir_in(&temporary)
        .map_err(io(&temporary))?;
    let path = std::fs::canonicalize(made.path()).map_err(io(made.path()))?;
    share(&path, &original.common, &commit)?;
    settings::carry(from, &original.common, &path)?;
    // Which of the files a checkout holds is its own, in a file of its own.
    let held = path_of(from, &["--git-path", "info/sparse-checkout"])?;
    copy_if_there(&held, &path.join(".git/info/sparse-checkout"))?;
    let checked_out = ["read-tree", "-u", "--reset", "--no-recurse-submodules"];
    ask(&path, &[&NO_HOOKS[..], &checked_out, &[&commit]].concat()).map_err(refused)?;
    hook(from, &original, &path)?;
    let _ = made.keep();
    Ok(Probe {
        path,
        commit,
        original,
    })
}

/// The name of the commit `revision` is or leads to.
fn commit(from: &Path, revision: &str) -> std::result::Result<String, Failure> {
    if revision.starts_with('-') {
        return Err(Failure(format!("{revision:?} names no commit")));
    }
    let verified = |revision: &str| -> std::result::Result<String, Failure> {
        let named = ask(from, &["rev-parse", "--verify", revision])?;
        Ok(String::from_utf8_lossy(&named).trim_end().to_owned())
    };
    // In two steps, because a revision can end in words it searches for.
    verified(&format!("{}^{{commit}}", verified(revision)?))
}

fn copy_if_there(held: &Path, copied: &Path) -> Result<()> {
    match std::fs::read(held) {
        Ok(bytes) => path_guard::write_atomic(copied, &bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io(held)(e)),
    }
}

/// Gives `copy`, its commit checked out, the hooks git runs in `from`.
fn hook(from: &Path, original: &Original, copy: &Path) -> Result<()> {
    let installed = copy.join(".git/hooks");
    let named = settings::hooks(from)
        .and_then(|hooks| Some((copy.join(original.counterpart(&hooks)?), hooks)));
    let Some((own, hooks)) = named else {
        let hooks = original.common.join("hooks");
        return install(&hooks, &files(&hooks)?, &installed);
    };
    // Told of this directory too, the copy would run what is there, and an
    // installer in the copy would write to it. Its checkout's own are the ones
    // where it holds them all, so that one edited there is the one that runs.
    // It can lack one that was installed and not committed, or that a sparse
    // checkout leaves out.
    let hooked = files(&hooks)?;
    let is_held = hooked
        .iter()
        .all(|hook| is_runnable(&own.join(hook)) >= is_runnable(&hooks.join(hook)));
    let own = if is_held {
        own
    } else {
        install(&hooks, &hooked, &installed)?;
        installed
    };
    let mut told = git::offline(copy);
    told.args(["config", "--replace-all", "core.hooksPath"]);
    git::printed(told.arg(own), b"").map_err(refused)?;
    Ok(())
}

/// Whether the file at `path` can be run; `None` where none is there.
fn is_runnable(path: &Path) -> Option<bool> {
    let found = std::fs::metadata(path).ok().filter(|found| found.is_file());
    found.map(|found| found.permissions().mode() & 0o111 != 0)
}

/// The files in a directory of hooks, by their path in it, but for the samples
/// git puts there.
fn files(hooks: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for hook in walkdir::WalkDir::new(hooks).follow_links(true) {
        match hook.map_err(std::io::Error::from) {
            Ok(hook) => {
                let path = hook.path();
                let is_sample = path.extension().is_some_and(|kind| kind == "sample");
                if hook.file_type().is_file()
                    && !is_sample
                    && let Ok(name) = path.strip_prefix(hooks)
                {
                    files.push(name.to_path_buf());
                }
            }
            // The directory is not there, or a link in it leads nowhere and
            // the original does not run it either.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io(hooks)(e)),
        }
    }
    Ok(files)
}

/// Copies those `files` of `hooks` to `installed`, as runnable as they are.
fn install(hooks: &Path, files: &[PathBuf], installed: &Path) -> Result<()> {
    for file in files {
        let (held, copied) = (hooks.join(file), installed.join(file));
        path_guard::write_atomic(&copied, &std::fs::read(&held).map_err(io(&held))?)?;
        let mode = std::fs::metadata(&held).map_err(io(&held))?.permissions();
        std::fs::set_permissions(&copied, mode).map_err(io(&copied))?;
    }
    Ok(())
}

/// Makes the empty directory `copy` a repository that holds the objects and
/// refs of `original`, at `commit`.
fn share(copy: &Path, original: &Path, commit: &str) -> Result<()> {
    // A SHA-256 name is twice as long as a SHA-1 one.
    let format = if commit.len() > 40 { "sha256" } else { "sha1" };
    git::printed(
        // A template would put hooks here that the original does not run.
        git::offline(copy)
            .env("GIT_DEFAULT_HASH", format)
            .env("GIT_DEFAULT_REF_FORMAT", "files")
            .args(NO_HOOKS)
            .args(["init", "--quiet", "--template="]),
        b"",
    )
    .map_err(refused)?;
    let repository = copy.join(".git");
    let mut objects = original.join("objects").into_os_string().into_vec();
    objects.push(b'\n');
    path_guard::write_atomic(&repository.join("objects/info/alternates"), &objects)?;
    for shared in SHARED_FILES {
        copy_if_there(&original.join(shared), &repository.join(shared))?;
    }

    let listed = [
        "for-each-ref",
        "--format=%(objectname) %(refname) %(symref)",
    ];
    let listed = ask_original(original, &listed, b"").map_err(refused)?;
    // In the one file git packs refs into: written one by one, two that differ
    // in case alone are one file where names are read without it, and a
    // repository of many is slow to open.
    let mut packed = Vec::new();
    for reference in listed.split(|&byte| byte == b'\n') {
        let mut parts = reference.splitn(3, |&byte| byte == b' ');
        let (Some(object), Some(name), Some(target)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if target.is_empty() {
            packed.extend_from_slice(&[object, b" ", name, b"\n"].concat());
            continue;
        }
        let mut command = git::offline(copy);
        command.args(NO_HOOKS).arg("symbolic-ref");
        command.args([OsStr::from_bytes(name), OsStr::from_bytes(target)]);
        git::printed(&mut command, b"").map_err(refused)?;
    }
    path_guard::write_atomic(&repository.join("packed-refs"), &packed)?;
    let at = ["update-ref", "--no-deref", "HEAD", commit];
    ask(copy, &[&NO_HOOKS[..], &at].concat()).map_err(refused)?;
    Ok(())
}

impl Probe {
    /// Runs `command` in the copy, at the [`place`] of its project, its output
    /// going to stderr. An error says how the command failed, and the copy
    /// stays.
    pub fn prepare(&self, command: &[String], place: &Path) -> std::result::Result<(), String> {
        let directory = self.at(place);
        let Some((program, args)) = command.split_first() else {
            return Ok(());
        };
        let mut run = Command::new(program);
        run.args(args)
            .current_dir(&directory)
            .stdin(Stdio::null())
            .stdout(std::io::stderr());
        for (name, value) in std::env::vars_os() {
            // No commit holds a temporary directory for the copy to have.
            if name != "TMPDIR"
                && let Some(moved) = self.moved(&value)
            {
                run.env(name, moved);
            }
        }
        run.env("PWD", &directory);
        git::unbind(&mut run);
        match run.status() {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(format!("`{}` ended with {status}", command.join(" "))),
            Err(e) => Err(format!(
                "`{program}` did not start in {}: {e}",
                directory.display()
            )),
        }
    }

    /// The path of a place in the copy. An empty one is the top, where
    /// `Path::join` would leave a slash behind.
    fn at(&self, place: &Path) -> PathBuf {
        self.path.iter().chain(place).collect()
    }

    /// `value` with each path it holds in the original, alone or in a
    /// `:`-separated list, naming the same place in the copy. An activated
    /// environment is named so, and an install would otherwise go into the
    /// original's.
    fn moved(&self, value: &OsStr) -> Option<OsString> {
        let mut any = false;
        let members: Vec<Vec<u8>> = value
            .as_bytes()
            .split(|&byte| byte == b':')
            .map(|member| {
                let named = Path::new(OsStr::from_bytes(member));
                match self.original.counterpart(named) {
                    Some(at) => {
                        any = true;
                        self.at(&at).into_os_string().into_vec()
                    }
                    _ => member.to_vec(),
                }
            })
            .collect();
        any.then(|| OsString::from_vec(members.join(&b':')))
    }
}

/// What went with a copy.
#[derive(Debug, Serialize)]
pub struct Closed {
    pub path: PathBuf,
    pub discarded: Discarded,
}

#[derive(Debug, Serialize)]
pub struct Discarded {
    /// Each file changed or added that was neither committed nor ignored, a
    /// new directory as one.
    pub files: Vec<String>,
    /// Each commit the original does not hold.
    pub commits: Vec<LostCommit>,
}

#[derive(Debug, Serialize)]
pub struct LostCommit {
    pub commit: String,
    pub subject: String,
}

/// Removes the copy at `path`, unless a process stands in it or what it holds
/// cannot be read. It is gone from `path` on return, and its files go after: an
/// install is tens of thousands, which take longer to delete than the copy took
/// to make. Those the user may not delete are left to the sweep of the
/// temporary directory.
pub fn close(path: &Path) -> Result<Closed> {
    let not_a_copy = || Error::ProbeNotACopy {
        path: path.to_path_buf(),
    };
    let real = std::fs::canonicalize(path).map_err(io(path))?;
    if !std::fs::symlink_metadata(real.join(".git")).is_ok_and(|found| found.is_dir()) {
        return Err(not_a_copy());
    }
    let unread = |message: String| Error::ProbeUnread {
        path: real.clone(),
        message,
    };
    let original = settings::original(&real)
        .map_err(|Failure(message)| unread(message))?
        .ok_or_else(not_a_copy)?;
    let holders = holders::of(&real)
        .map_err(|e| unread(format!("the processes in it cannot be listed: {e}")))?;
    if !holders.is_empty() {
        return Err(Error::ProbeInUse {
            path: real,
            holders: holders.join(", "),
        });
    }
    let discarded = discarded(&real, &original).map_err(|Failure(message)| unread(message))?;

    let name = real.file_name().unwrap_or_default().to_string_lossy();
    let aside = real.with_file_name(format!(".{name}-closed"));
    std::fs::rename(&real, &aside).map_err(io(&real))?;
    // In a group of its own, so that what stops this command leaves it be. A
    // package cache can hold directories nothing may be deleted from as they
    // stand. Their files keep their mode, which is that of the same file in a
    // store they are linked from.
    Command::new("sh")
        .arg("-c")
        .arg("rm -rf \"$0\" || { find \"$0\" -type d -exec chmod u+rwx {} \\;; rm -rf \"$0\"; }")
        .arg(&aside)
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(io(&aside))?;
    Ok(Closed {
        path: real,
        discarded,
    })
}

fn discarded(copy: &Path, original: &Path) -> std::result::Result<Discarded, Failure> {
    Ok(Discarded {
        files: uncommitted(copy)?,
        commits: unshared(copy, original)?,
    })
}

fn uncommitted(copy: &Path) -> std::result::Result<Vec<String>, Failure> {
    let status = ask(
        copy,
        &[
            "status",
            "--porcelain",
            "-z",
            "--no-renames",
            "--untracked-files=normal",
        ],
    )?;
    Ok(status
        .split(|&byte| byte == 0)
        // Two letters and a space, then the path.
        .filter_map(|entry| entry.get(3..))
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect())
}

/// The commits any ref of `copy` reaches now or did before, that neither
/// `original` holds nor a remote did when last fetched from.
fn unshared(copy: &Path, original: &Path) -> std::result::Result<Vec<LostCommit>, Failure> {
    let reached = ask(
        copy,
        &[
            "rev-list",
            "--format=%s",
            "--all",
            "--reflog",
            "--not",
            "--remotes",
            "--alternate-refs",
        ],
    )?;
    let reached = String::from_utf8_lossy(&reached);
    // Each commit is a line naming it and a line holding its subject.
    let mut lines = reached.lines();
    let mut commits = Vec::new();
    while let (Some(named), Some(subject)) = (lines.next(), lines.next()) {
        commits.push(LostCommit {
            commit: named.trim_start_matches("commit ").to_owned(),
            subject: subject.to_owned(),
        });
    }
    if commits.is_empty() {
        return Ok(commits);
    }
    // A branch moved in the original since leaves commits no ref reaches that
    // it still holds.
    let asked: String = commits.iter().map(|c| format!("{}\n", c.commit)).collect();
    let answered = ask_original(original, &["cat-file", "--batch-check"], asked.as_bytes())?;
    let answered = String::from_utf8_lossy(&answered);
    let mut held = answered.lines().map(|line| !line.ends_with(" missing"));
    commits.retain(|_| !held.next().unwrap_or(false));
    Ok(commits)
}
