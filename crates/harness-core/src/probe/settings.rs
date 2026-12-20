//! The settings a copy takes from the repository it came from, and the one by
//! which it is known for a copy.
//!
//! What git reads there and would not read in the copy is carried whole rather
//! than picked, because which of it matters is the project's: a filter decides
//! what a checked-out file holds, a hooks path what a commit meets, and a build
//! tool names its cache after the remote's address. That takes in what a linked
//! worktree sets for itself, and what the user's own settings include for the
//! place the original lies in. What is left out is what describes the original's
//! own directory, and what would send a push to a real remote.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::git::Failure;
use crate::path_guard;

use super::{ask, io, refused};

/// Names the repository a copy came from, by the directory that holds its
/// objects and refs. Documented in the README for a project whose tools keep
/// shared state there.
const ORIGINAL: &str = "harnex.probeSource";

/// Where a copy pushes: git takes it for a path, and finds no repository there.
const NOWHERE: &[u8] = b"a-harnex-probe-copy-pushes-nowhere";

/// One setting: its key as git lists it, the section and the name in lower
/// case, and its value where it was given one.
type Setting<'a> = (&'a [u8], Option<&'a [u8]>);

/// The repository the copy `dir` stands in came from; `None` where `dir` is no
/// copy.
pub(super) fn original(dir: &Path) -> std::result::Result<Option<PathBuf>, Failure> {
    let listed = ask(dir, &["config", "--local", "--list", "-z"])?;
    Ok(settings(&listed)
        .filter(|(key, _)| key.eq_ignore_ascii_case(ORIGINAL.as_bytes()))
        .filter_map(|(_, value)| value)
        .last()
        .map(|value| PathBuf::from(OsString::from_vec(value.to_vec()))))
}

/// The directory of hooks git is told of in `from`.
pub(super) fn hooks(from: &Path) -> Option<PathBuf> {
    // git exits 1 where none is named.
    let asked = ["config", "--type=path", "--get", "core.hooksPath"];
    let mut named = ask(from, &asked).ok()?;
    named.pop();
    Some(PathBuf::from(OsString::from_vec(named)))
}

/// Adds to the settings of the new repository at `copy` those git reads in
/// `from` and not there.
pub(super) fn carry(from: &Path, original: &Path, copy: &Path) -> Result<()> {
    let path = copy.join(".git/config");
    let mut text = std::fs::read(&path).map_err(io(&path))?;
    let list = ["config", "--list", "-z", "--show-scope"];
    let there = ask(from, &list).map_err(refused)?;
    let here = ask(copy, &list).map_err(refused)?;
    let mut here: Vec<Setting<'_>> = kept(&here).collect();

    let remotes: BTreeSet<&[u8]> = scoped(&there)
        .map(|(_, (key, _))| parts(key))
        .filter(|(section, _, _)| section == b"remote")
        .filter_map(|(_, remote, _)| remote)
        .collect();
    let mut carried = BTreeSet::new();
    for (key, value) in kept(&there) {
        if let Some(at) = here.iter().position(|&setting| setting == (key, value)) {
            here.remove(at);
            // The last of a key is the one that holds, so one that follows a
            // value carried here is carried after it.
            if !carried.contains(key) {
                continue;
            }
        }
        if is_carried((key, value), &remotes) {
            carried.insert(key);
            write(&mut text, (key, value));
        }
    }
    for remote in remotes {
        // git pushes to every address it is given, and forgets those of the
        // user's own settings at an empty one.
        let key = [b"remote.", remote, b".pushurl"].concat();
        write(&mut text, (&key, Some(b"")));
        write(&mut text, (&key, Some(NOWHERE)));
    }
    // git would start a process to watch the copy that outlives every command.
    write(&mut text, (b"core.fsmonitor", Some(b"false")));
    write(
        &mut text,
        (ORIGINAL.as_bytes(), Some(original.as_os_str().as_bytes())),
    );
    path_guard::write_atomic(&path, &text)
}

fn is_carried((key, value): Setting<'_>, remotes: &BTreeSet<&[u8]>) -> bool {
    let (section, subsection, name) = parts(key);
    match (section, subsection, name) {
        (b"include" | b"includeif" | b"extensions", _, _) => false,
        (b"remote", None, b"pushdefault") | (b"remote", Some(_), b"pushurl") => false,
        // A branch can name what it follows and pushes to by address, which no
        // remote's settings then speak for.
        (b"branch", Some(_), b"pushremote") => false,
        (b"branch", Some(_), b"remote") => {
            value.is_some_and(|remote| remote == b"." || remotes.contains(remote))
        }
        // What `git init` found of the directory the copy lies in.
        (
            b"core",
            None,
            b"repositoryformatversion"
            | b"bare"
            | b"worktree"
            | b"filemode"
            | b"symlinks"
            | b"ignorecase"
            | b"precomposeunicode"
            | b"logallrefupdates",
        ) => false,
        _ => true,
    }
}

/// What `git config --list -z` printed.
fn settings(listed: &[u8]) -> impl Iterator<Item = Setting<'_>> {
    listed
        .split(|&byte| byte == 0)
        .filter(|entry| !entry.is_empty())
        .map(setting)
}

/// What `git config --list -z --show-scope` printed, each with its scope.
fn scoped(listed: &[u8]) -> impl Iterator<Item = (&[u8], Setting<'_>)> {
    let mut entries = listed.split(|&byte| byte == 0);
    std::iter::from_fn(move || Some((entries.next()?, setting(entries.next()?))))
}

/// Those of them that a file holds. One given in the environment is no
/// repository's, and is given to a command in the copy as well.
fn kept(listed: &[u8]) -> impl Iterator<Item = Setting<'_>> {
    scoped(listed)
        .filter(|(scope, _)| *scope != b"command")
        .map(|(_, setting)| setting)
}

fn setting(entry: &[u8]) -> Setting<'_> {
    match entry.iter().position(|&byte| byte == b'\n') {
        Some(end) => (&entry[..end], Some(&entry[end + 1..])),
        None => (entry, None),
    }
}

/// The section, subsection and name of a key: a subsection holds any byte, a
/// dot included, and the other two hold none.
fn parts(key: &[u8]) -> (&[u8], Option<&[u8]>, &[u8]) {
    let first = key.iter().position(|&byte| byte == b'.').unwrap_or(0);
    let last = key.iter().rposition(|&byte| byte == b'.').unwrap_or(0);
    let subsection = (first < last).then(|| &key[first + 1..last]);
    (&key[..first], subsection, &key[last + 1..])
}

/// Adds a setting to `text` as git's settings file spells it.
fn write(text: &mut Vec<u8>, (key, value): Setting<'_>) {
    let (section, subsection, name) = parts(key);
    text.push(b'[');
    text.extend_from_slice(section);
    if let Some(subsection) = subsection {
        text.push(b' ');
        quote(text, subsection);
    }
    text.extend_from_slice(b"]\n\t");
    text.extend_from_slice(name);
    if let Some(value) = value {
        text.extend_from_slice(b" = ");
        quote(text, value);
    }
    text.push(b'\n');
}

fn quote(text: &mut Vec<u8>, value: &[u8]) {
    text.push(b'"');
    for &byte in value {
        match byte {
            b'\n' => text.extend_from_slice(b"\\n"),
            b'"' | b'\\' => text.extend_from_slice(&[b'\\', byte]),
            _ => text.push(byte),
        }
    }
    text.push(b'"');
}

#[cfg(test)]
mod tests {
    use super::{settings, write};

    /// A value git reads back as another is a filter that rewrites every file,
    /// or an address that names another remote, with nothing to show for it.
    #[test]
    fn git_reads_back_each_setting_as_it_was() {
        let written: [(&[u8], Option<&[u8]>); 6] = [
            (b"core.abbrev", Some(b"12")),
            (
                b"alias.both",
                Some(b"!f() { echo \"a b\" # c; }; f\n\ttab "),
            ),
            (
                b"filter.Name.With \"dots\" \\ and.clean",
                Some(b"sed 's/\\t/ /'"),
            ),
            (
                b"remote.origin.fetch",
                Some(b"+refs/heads/*:refs/remotes/origin/*"),
            ),
            (b"remote.origin.fetch", Some(b"")),
            (b"rerere.enabled", None),
        ];
        let mut text = Vec::new();
        for setting in written {
            write(&mut text, setting);
        }
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), &text).unwrap();
        let listed = crate::git::command(std::path::Path::new("."))
            .args(["config", "--list", "-z", "--file"])
            .arg(file.path())
            .output()
            .unwrap();
        assert_eq!(settings(&listed.stdout).collect::<Vec<_>>(), written);
    }
}
