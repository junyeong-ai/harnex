//! The files a tool call opens, as far as its input names them.
//!
//! The file tools name theirs in a field. A shell line names them among the
//! arguments of the programs that print a file, and the runtime loads a rule
//! for those too (/en/tools-reference). An agent opens most files that way, so
//! a delivery made on the file tools alone comes after the edit or never.
//!
//! An argument is a file where one of that name exists, rather than where each
//! program's own grammar puts one. A pattern or an option's value spelled like a
//! file is taken for that file, and so is one named in a script the line only
//! writes, which costs characters. The runtime counts a program given one file
//! and no pipe; here a file counts wherever it stands, since what matters is
//! that the agent is about to see it.
//!
//! What only a running shell knows goes unread: a variable, a glob, a `~`. Such
//! a file is delivered for when a later call names it. Whether a `cd` moved the
//! line or only a subshell or a script written on it goes unread too, so a name
//! is looked for in the directories the line went to, the latest first, and
//! then where it began.

use std::path::{Component, Path, PathBuf};

use super::floor::command_line::split_commands;
use crate::session;

/// The programs the runtime counts as reading the file they are given.
const READERS: [&str; 11] = [
    "cat", "nl", "bat", "batcat", "head", "tail", "sed", "grep", "egrep", "fgrep", "rg",
];

/// The files the call of `tool` on `input`, made in `cwd`, opens, in the order
/// it names them. None for a tool that opens none.
pub(super) fn files(tool: &str, input: &serde_json::Value, cwd: &Path) -> Vec<String> {
    let field = |key| input.get(key).and_then(serde_json::Value::as_str);
    if tool == session::READ_TOOL || session::EDIT_TOOLS.contains(&tool) {
        let named = field(session::FILE_PATH_KEY).filter(|path| !path.is_empty());
        return named.map(str::to_owned).into_iter().collect();
    }
    if tool == session::SHELL_TOOL {
        return field(session::COMMAND_KEY).map_or_else(Vec::new, |line| shell_reads(line, cwd));
    }
    Vec::new()
}

fn shell_reads(line: &str, cwd: &Path) -> Vec<String> {
    // Where the line has gone, the latest last.
    let mut directories = vec![cwd.to_path_buf()];
    let mut files = Vec::new();
    for words in split_commands(line).commands {
        let Some((program, arguments)) = words.split_first() else {
            continue;
        };
        if program == "cd" {
            let gone = arguments.last().zip(directories.last());
            let gone = gone.map(|(to, from)| from.join(to));
            directories.extend(gone.filter(|to| to.is_dir()));
            continue;
        }
        let name = Path::new(program)
            .file_name()
            .and_then(|name| name.to_str());
        if !name.is_some_and(|name| READERS.contains(&name)) {
            continue;
        }
        for argument in arguments {
            let mut places = directories.iter().rev().map(|place| place.join(argument));
            if let Some(file) = places.find(|path| path.is_file()).and_then(named)
                && !files.contains(&file)
            {
                files.push(file);
            }
        }
    }
    files
}

/// `path` as the line names it, since a rule may scope a link's own name. A
/// path through `..`, which a target cannot hold, is named as it resolves.
fn named(path: PathBuf) -> Option<String> {
    let climbs = path.components().any(|step| step == Component::ParentDir);
    let path = match climbs {
        true => path.canonicalize().ok()?,
        false => path.components().collect(),
    };
    path.into_os_string().into_string().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_line_opens_the_files_its_reading_programs_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir(root.join("src")).unwrap();
        for file in ["a.rs", "b.rs", "src/b.rs", "src/c d.rs"] {
            std::fs::write(root.join(file), "").unwrap();
        }
        std::os::unix::fs::symlink("src", root.join("app")).unwrap();
        let opened = |line: &str| -> Vec<String> {
            files("Bash", &serde_json::json!({ "command": line }), &root)
                .iter()
                .map(|file| file.strip_prefix(root.to_str().unwrap()).unwrap()[1..].to_owned())
                .collect()
        };
        for (line, expected) in [
            ("sed -n '1,20p' a.rs", vec!["a.rs"]),
            ("cd src && head -n 20 b.rs", vec!["src/b.rs"]),
            (
                "cat src/../a.rs | head; tail 'src/c d.rs'",
                vec!["a.rs", "src/c d.rs"],
            ),
            (
                "/usr/bin/grep -n fn a.rs src/b.rs a.rs",
                vec!["a.rs", "src/b.rs"],
            ),
            ("cat ./app/b.rs", vec!["app/b.rs"]),
            ("(cd src && head b.rs); cat a.rs", vec!["src/b.rs", "a.rs"]),
            ("cd gone; cd src; tail b.rs", vec!["src/b.rs"]),
            ("cat a.rs 'unclosed", vec!["a.rs"]),
            ("cat > a.rs <<'EOF'\nfn f() {}\nEOF", vec![]),
            ("rg fn src b.rs", vec!["b.rs"]),
            ("git add a.rs && wc -l src/b.rs", vec![]),
            ("cat missing.rs", vec![]),
        ] {
            assert_eq!(opened(line), expected, "{line}");
        }
    }
}
