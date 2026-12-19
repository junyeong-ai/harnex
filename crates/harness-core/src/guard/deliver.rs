//! PreToolUse instruction delivery — the instructions that load with a file,
//! put in front of a subagent they do not load for.
//!
//! The runtime matches a rule's `paths:` below the directory holding the
//! rule's `.claude`, and a subagent in a worktree of its own keeps the
//! instruction files of the conversation that dispatched it (/en/memory,
//! /en/worktrees). Where that conversation itself stands in a worktree, the
//! subagent's is beside it, so no path-scoped rule covers a file there, and the
//! change is written without the rules its review holds it to. [`deliver`]
//! resolves the file a call names as `context resolve` does, reads the
//! subagent's own transcript for what its window already holds
//! ([`session::entered_in_last_window`]), and returns the text of every
//! instruction that has not entered, as the runtime would inject it. What it
//! returns is recorded in that transcript, so a later call finds it there.
//!
//! It acts where the runtime loads a rule: on `Read` as on the edit tools.
//! `additionalContext` reaches the model next to the call's result, so a
//! delivery made on the edit alone would come after the edit was written. A
//! file edited with no `Read` before it still gets its delivery that late.
//!
//! What a session holds from launch is left out: the runtime gives a subagent
//! that set itself, or the subagent's definition declines it.
//!
//! Everything fails open. Delivery adds context and decides nothing, so a
//! hook that could not deliver lets the call proceed, and says why only where
//! the operator can do something about it. A transcript it cannot read is a
//! window that holds nothing: a second delivery costs characters, a missed
//! one costs the rule.

use std::path::PathBuf;

use serde::Deserialize;

use crate::always_loaded;
use crate::context::Project;
use crate::error::{Error, ErrorCode};
use crate::session::{self, EnteredContext, Instruction, discovery};

/// The most one `additionalContext` string carries into the window. Past it
/// the runtime saves the string to a file and puts its path and a preview of
/// the first 2,000 characters in its place, without asking Claude to read the
/// file (/en/hooks), so an instruction cut there arrives as a fragment. Counted
/// in UTF-16 code units, never fewer than its characters.
pub const MAX_CONTEXT_CHARS: usize = 10_000;

/// What one call gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// Nothing to add: the main thread's call, a tool this does not act on or
    /// a call naming no file, a file no repository holds, or a window that
    /// already holds every instruction that loads with it.
    Quiet,
    /// The `additionalContext` the subagent's window receives.
    Context(String),
    /// Delivery could not run, for a reason the operator can act on.
    Skip { reason: String },
}

/// What the runtime hands a PreToolUse hook, as far as delivery reads it.
#[derive(Deserialize)]
struct HookEvent {
    #[serde(default)]
    tool_name: String,
    #[serde(default)]
    tool_input: serde_json::Value,
    cwd: PathBuf,
    transcript_path: Option<PathBuf>,
    /// Present only inside a subagent.
    agent_id: Option<String>,
}

/// The delivery for one PreToolUse event, read from the hook's stdin.
pub fn deliver(event: &str) -> Delivery {
    let event: HookEvent = match serde_json::from_str(event) {
        Ok(event) => event,
        Err(e) => {
            return Delivery::Skip {
                reason: format!("hook stdin json: {e}"),
            };
        }
    };
    let Some(agent_id) = event.agent_id.as_deref() else {
        return Delivery::Quiet;
    };
    let tool = event.tool_name.as_str();
    if tool != session::READ_TOOL && !session::EDIT_TOOLS.contains(&tool) {
        return Delivery::Quiet;
    }
    let Some(file) = event
        .tool_input
        .get("file_path")
        .and_then(serde_json::Value::as_str)
        .filter(|path| !path.is_empty())
    else {
        return Delivery::Quiet;
    };
    let instructions =
        match Project::find(&event.cwd).and_then(|project| session::governing(&project, file)) {
            Ok(instructions) => instructions,
            // A target the resolver refuses — outside any repository, a directory
            // — is one no repository instruction governs.
            Err(e) if e.code() == ErrorCode::ContextTargetInvalid => return Delivery::Quiet,
            Err(e) => return skip(&e),
        };
    let transcript = event
        .transcript_path
        .as_deref()
        .and_then(|path| discovery::subagent_transcript(path, agent_id));
    let (entered, unread) = match &transcript {
        Some(path) => match session::entered_in_last_window(path) {
            Ok(entered) => (entered, None),
            Err(e) => (
                EnteredContext::default(),
                Some(format!("{} could not be read: {e}", path.display())),
            ),
        },
        None => (
            EnteredContext::default(),
            Some("the hook event names no transcript of this subagent".to_string()),
        ),
    };
    let pending: Vec<&Instruction> = instructions
        .iter()
        .filter(|instruction| !entered.holds(instruction))
        .collect();
    if pending.is_empty() {
        return Delivery::Quiet;
    }
    Delivery::Context(compose(file, &pending, unread.as_deref()))
}

/// A skip naming the file it failed on, where the error carries one.
fn skip(error: &Error) -> Delivery {
    Delivery::Skip {
        reason: match error.location() {
            Some(at) => format!("{}: {error}", at.path.display()),
            None => error.to_string(),
        },
    }
}

/// The `additionalContext` for `pending`, held to [`MAX_CONTEXT_CHARS`]: each
/// instruction whole wherever it still fits, in the order `context resolve`
/// names them, and every one that does not, named by path. A named one has
/// not entered, so a later call carries it once those before it have; one
/// longer than the cap by itself is only ever named, for the subagent to read.
///
/// Statements of fact rather than instructions to the model, which the hooks
/// page asks of `additionalContext`. Only a list of names longer than the cap
/// by itself passes it.
fn compose(file: &str, pending: &[&Instruction], unread: Option<&str>) -> String {
    let mut head = format!(
        "Instructions governing {file} that had not entered this context, from the \
         repository's own files as Claude Code loads them."
    );
    if let Some(unread) = unread {
        head.push_str(&format!(
            " This context's transcript was not read ({unread}), so every instruction \
             governing the file counts as not entered."
        ));
    }
    let left_out = |names: &[&Instruction]| -> String {
        match names {
            [] => String::new(),
            names => format!(
                "\n\nLeft out of this message by the hook output limit, and so still not in \
                 this context: {}.",
                names
                    .iter()
                    .map(|i| i.path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    };
    // Room for the texts is what the cap leaves once every one is named, which
    // only shrinks as more are included.
    let room = MAX_CONTEXT_CHARS
        .saturating_sub(always_loaded::utf16_len(&head))
        .saturating_sub(always_loaded::utf16_len(&left_out(pending)));
    let mut used = 0;
    let mut included = String::new();
    let mut named = Vec::new();
    for instruction in pending {
        let block = format!(
            "\n\nContents of {}:\n\n{}",
            instruction.path.display(),
            instruction.text
        );
        let size = always_loaded::utf16_len(&block);
        if used + size <= room {
            used += size;
            included.push_str(&block);
        } else {
            named.push(*instruction);
        }
    }
    format!("{head}{included}{}", left_out(&named))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instruction(path: &str, text: &str) -> Instruction {
        Instruction {
            path: PathBuf::from(path),
            text: text.to_string(),
        }
    }

    #[test]
    fn compose_includes_every_instruction_that_fits_whole() {
        let a = instruction("/r/.claude/rules/a.md", "# A\n\nfirst rule");
        let b = instruction("/r/CLAUDE.md", "# B\n\nsecond");
        let text = compose("/r/src/x.rs", &[&a, &b], None);
        assert!(text.contains("Contents of /r/.claude/rules/a.md:\n\n# A\n\nfirst rule"));
        assert!(text.contains("Contents of /r/CLAUDE.md:\n\n# B\n\nsecond"));
        assert!(!text.contains("Left out"), "{text}");
    }

    #[test]
    fn compose_names_what_the_cap_leaves_out_and_stays_under_it() {
        let large = instruction("/r/.claude/rules/large.md", &"x".repeat(6_000));
        let second = instruction("/r/.claude/rules/second.md", &"y".repeat(6_000));
        let small = instruction("/r/.claude/rules/small.md", "short rule");
        let text = compose("/r/src/x.rs", &[&large, &second, &small], None);
        assert!(always_loaded::utf16_len(&text) <= MAX_CONTEXT_CHARS);
        assert!(
            text.contains(&"x".repeat(6_000)),
            "the first that fits is whole"
        );
        assert!(!text.contains("yy"), "the one past the cap is not cut into");
        assert!(
            text.contains("short rule"),
            "a smaller one after it still fits"
        );
        assert!(text.contains("/r/.claude/rules/second.md."), "{text}");
    }

    #[test]
    fn compose_says_when_the_transcript_went_unread() {
        let a = instruction("/r/CLAUDE.md", "a");
        let text = compose("/r/x", &[&a], Some("/t/agent-1.jsonl could not be read"));
        assert!(
            text.contains("/t/agent-1.jsonl could not be read"),
            "{text}"
        );
    }
}
