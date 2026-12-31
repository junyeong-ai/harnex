//! Whether the project's script that a hook in a settings file runs is there
//! and can run.
//!
//! A hook whose script is gone or cannot be started ends in an error, and
//! unless it says otherwise the action it was to judge goes ahead. The file
//! still parses and names real events, so nothing else reports it.
//!
//! ## What this module refuses to do
//!
//! - Never judge a path a handler only mentions. What it runs is the first
//!   word of its command, or the file an interpreter standing there is given
//!   first. A later path can be one the hook writes, and a script run behind a
//!   test (`[ -x … ] && …`) may be absent by design.
//! - Never judge a program that `${CLAUDE_PROJECT_DIR}` does not place in the
//!   project: a name on `PATH`, an absolute path, one relative to a directory
//!   the runtime does not promise.
//! - Never call an absent path a defect where a `.gitignore` of the project
//!   covers it. An install or a build makes such a file, and a fresh clone
//!   lacks it.
//! - Never read the hooks in a skill's or an agent's frontmatter.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::envelope::{Finding, Location, Severity};
use crate::git;
use crate::guard::floor::command_line::split_commands;

/// Both spellings of the project's root that a hook's command can hold.
const ANCHORS: [&str; 2] = ["${CLAUDE_PROJECT_DIR}/", "$CLAUDE_PROJECT_DIR/"];

/// Programs that run the file their first argument names.
const INTERPRETERS: [&str; 6] = ["bash", "sh", "zsh", "node", "python", "python3"];

/// The script of the project a hook handler runs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct HookScript {
    /// From the project's root.
    pub path: PathBuf,
    /// Started as a program, which takes the executable bit, rather than read
    /// by an interpreter.
    pub is_started: bool,
}

impl HookScript {
    /// The one `handler` runs; `None` where it runs no script of the project,
    /// or its command does not say which.
    pub fn of(handler: &Value) -> Option<Self> {
        if handler.get("type")?.as_str()? != "command" {
            return None;
        }
        let command = handler.get("command")?.as_str()?;
        // With `args` the runtime starts `command` itself, so each string is
        // one word as it is written. Without, a shell reads `command`, and
        // expands what would make a word more or other than one path.
        let (words, expanded): (Vec<String>, &[char]) = match handler.get("args") {
            Some(args) => {
                let args = args.as_array()?.iter().filter_map(Value::as_str);
                let words = std::iter::once(command).chain(args);
                (words.map(String::from).collect(), &['$'])
            }
            None => (
                split_commands(command).commands.into_iter().next()?,
                &['$', '`', '*', '?', '[', '{'],
            ),
        };
        let anchored = |word: &String| {
            let path = ANCHORS.iter().find_map(|root| word.strip_prefix(root))?;
            let path = (!path.contains(expanded)).then(|| PathBuf::from(path))?;
            let mut parts = path.components();
            let is_inside = parts.all(|part| matches!(part, Component::Normal(_)));
            (is_inside && !path.as_os_str().is_empty()).then_some(path)
        };
        let program = words.first()?;
        if let Some(path) = anchored(program) {
            return Some(Self {
                path,
                is_started: true,
            });
        }
        let name = program.rsplit('/').next()?;
        INTERPRETERS.contains(&name).then_some(())?;
        Some(Self {
            path: anchored(words.get(1)?)?,
            is_started: false,
        })
    }
}

/// Each script the hooks of `settings` run, with the hooks that run it.
fn wired(settings: &Value) -> BTreeMap<HookScript, Vec<String>> {
    let mut wired: BTreeMap<HookScript, Vec<String>> = BTreeMap::new();
    let events = settings.get("hooks").and_then(Value::as_object);
    for (event, entries) in events.into_iter().flatten() {
        for entry in entries.as_array().into_iter().flatten() {
            let hook = match entry.get("matcher").and_then(Value::as_str) {
                Some(matcher) if !matcher.is_empty() => format!("{event} ({matcher})"),
                _ => event.clone(),
            };
            let handlers = entry.get("hooks").and_then(Value::as_array);
            for script in handlers.into_iter().flatten().filter_map(HookScript::of) {
                wired.entry(script).or_default().push(hook.clone());
            }
        }
    }
    wired
}

/// A finding for each script the hooks of `settings`, read from `file`, run and
/// the project at `root` cannot. Fails where a script is absent and git does
/// not say whether the project ignores it.
pub(crate) fn audit(
    settings: &Value,
    file: &Path,
    root: &Path,
) -> Result<Vec<Finding>, git::Failure> {
    let wired = wired(settings);
    let absent: Vec<&Path> = wired
        .keys()
        .map(|script| script.path.as_path())
        .filter(|path| !root.join(path).exists())
        .collect();
    let made = if absent.is_empty() {
        Vec::new()
    } else {
        git::ignored(root, &absent)?
    };
    let finding = |slug: &str, message: String, hint: String| Finding {
        slug: slug.into(),
        severity: Severity::Major,
        location: Location::file(file.to_path_buf()),
        message,
        hint: Some(hint),
    };
    let judged = wired.iter().filter_map(|(script, hooks)| {
        let (path, hooks) = (script.path.display(), hooks.join(", "));
        if absent.contains(&script.path.as_path()) {
            return (!made.contains(&script.path)).then(|| {
                finding(
                    "hook-script-missing",
                    format!(
                        "`{path}` is not in the project, so every hook that runs it fails: {hooks}"
                    ),
                    format!(
                        "restore {path}, or remove the hooks; where an install or a build makes \
                         the file, name it in .gitignore"
                    ),
                )
            });
        }
        let mode = std::fs::metadata(root.join(&script.path)).ok()?;
        let can_start = mode.permissions().mode() & 0o111 != 0;
        (script.is_started && !can_start).then(|| {
            finding(
                "hook-script-not-executable",
                format!("`{path}` is not executable, so every hook that starts it fails: {hooks}"),
                format!("chmod +x {path}"),
            )
        })
    });
    Ok(judged.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_runs_the_program_it_starts_or_the_file_an_interpreter_is_given() {
        let started = |command: &str, args: Value| {
            HookScript::of(
                &serde_json::json!({ "type": "command", "command": command, "args": args }),
            )
        };
        let by_shell = |command: &str| {
            HookScript::of(&serde_json::json!({ "type": "command", "command": command }))
        };
        let script = |path: &str, is_started| {
            Some(HookScript {
                path: path.into(),
                is_started,
            })
        };
        let none = || serde_json::json!([]);

        for (command, path) in [
            ("${CLAUDE_PROJECT_DIR}/hooks/run.sh", "hooks/run.sh"),
            ("$CLAUDE_PROJECT_DIR/my hooks/*.sh", "my hooks/*.sh"),
        ] {
            assert_eq!(started(command, none()), script(path, true), "{command}");
        }
        let given = serde_json::json!(["${CLAUDE_PROJECT_DIR}/tools/start.ts"]);
        assert_eq!(started("node", given), script("tools/start.ts", false));

        for (command, path, is_started) in [
            ("${CLAUDE_PROJECT_DIR}/run.sh --verbose", "run.sh", true),
            (
                "\"$CLAUDE_PROJECT_DIR\"/run.sh 2>/dev/null || true",
                "run.sh",
                true,
            ),
            (
                "\"${CLAUDE_PROJECT_DIR}/my hooks/run.sh\"",
                "my hooks/run.sh",
                true,
            ),
            (
                "${CLAUDE_PROJECT_DIR}/.venv/bin/python x.py",
                ".venv/bin/python",
                true,
            ),
            ("node \"${CLAUDE_PROJECT_DIR}/start.ts\"", "start.ts", false),
            (
                "/bin/bash ${CLAUDE_PROJECT_DIR}/my\\ dir/x.sh a",
                "my dir/x.sh",
                false,
            ),
        ] {
            assert_eq!(by_shell(command), script(path, is_started), "{command}");
        }

        for command in [
            "npx prettier --write ${CLAUDE_PROJECT_DIR}/src",
            "touch ${CLAUDE_PROJECT_DIR}/.claude/seen",
            "[ -x ${CLAUDE_PROJECT_DIR}/own.sh ] && ${CLAUDE_PROJECT_DIR}/own.sh",
            "cd ${CLAUDE_PROJECT_DIR} && node tools/start.ts",
            "bash -c \"${CLAUDE_PROJECT_DIR}/run.sh\"",
            "${CLAUDE_PROJECT_DIR}/hooks/$NAME.sh",
            "${CLAUDE_PROJECT_DIR}/hooks/*.sh",
            "${CLAUDE_PROJECT_DIR}/../shared/run.sh",
            "${CLAUDE_PROJECT_DIR}/",
        ] {
            assert_eq!(by_shell(command), None, "{command}");
        }
        let prompt = serde_json::json!({ "type": "prompt", "command": "${CLAUDE_PROJECT_DIR}/x" });
        assert_eq!(HookScript::of(&prompt), None);
    }
}
