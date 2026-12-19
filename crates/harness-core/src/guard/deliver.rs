//! PreToolUse instruction delivery — the instructions that load with a file,
//! put in front of a subagent they do not load for.
//!
//! The runtime matches a rule's `paths:` below the directory holding the
//! rule's `.claude`, and a subagent in a worktree of its own keeps the
//! instruction files of the conversation that dispatched it (/en/memory,
//! /en/worktrees). Where that conversation itself stands in a worktree, the
//! subagent's is beside it, so no path-scoped rule covers a file there, and the
//! change is written without the rules its review holds it to. [`deliver`]
//! takes the text that loads with the file a call names ([`context::texts`]),
//! reads the subagent's own transcript for what its window already holds
//! ([`session::entered_in_last_window`]), and returns what has not entered, as
//! the runtime would inject it. What it returns is recorded in that
//! transcript, so a later call finds it there and goes on from it: one message
//! carries [`MAX_CONTEXT_CHARS`], and the rules of a large repository take
//! several.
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
use crate::context::text::Passages;
use crate::context::{self, Instruction, Project};
use crate::error::{Error, ErrorCode};
use crate::session::{self, EnteredContext, discovery};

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
    let instructions = match Project::find(&event.cwd)
        .and_then(|project| context::texts(&project, &[file.to_owned()]))
    {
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
    Delivery::Context(compose(file, &pending, &entered, unread.as_deref()))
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

/// The `additionalContext` for `pending`, held to [`MAX_CONTEXT_CHARS`]: the
/// parts of each that `entered` lacks, in the order they load, as far as they
/// fit. What does not is named, and the next call on a file it governs goes on
/// with it.
///
/// Statements of fact rather than instructions to the model, which the hooks
/// page asks of `additionalContext`. Only a list of names longer than the cap
/// by itself passes it.
fn compose(
    file: &str,
    pending: &[&Instruction],
    entered: &EnteredContext,
    unread: Option<&str>,
) -> String {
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
    let left_out = |names: &str| match names {
        "" => String::new(),
        names => format!(
            "\n\nStill not in this context, past what one message carries: {names}. The next \
             call that opens a file they govern carries more of them, and `harnex context read \
             --raw` with that file prints them all, a page at a time."
        ),
    };
    let names: Vec<String> = pending
        .iter()
        .map(|instruction| instruction.path.display().to_string())
        .collect();
    let mut waiting = Passages::default();
    for (name, instruction) in names.iter().zip(pending) {
        waiting.queue(name, &instruction.parts(), |part| !entered.carries(part));
    }
    // Room for the text is what the cap leaves once everything waiting is
    // named, which only shrinks as more of it is carried.
    let room = MAX_CONTEXT_CHARS
        .saturating_sub(always_loaded::utf16_len(&head))
        .saturating_sub(always_loaded::utf16_len(&left_out(&waiting.named())));
    let carried = waiting.take(room, always_loaded::utf16_len);
    format!("{head}{carried}{}", left_out(&waiting.named()))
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

    fn part_count(text: &str) -> usize {
        text.matches("\nRule ").count()
    }

    #[test]
    fn compose_carries_every_instruction_that_fits() {
        let (a, b) = (
            instruction("a.md", "Rule a."),
            instruction("b.md", "Rule b."),
        );
        let text = compose("src/x.rs", &[&a, &b], &EnteredContext::default(), None);
        assert!(text.contains("Contents of a.md:\n\nRule a."), "{text}");
        assert!(text.contains("Contents of b.md:\n\nRule b."), "{text}");
        assert!(!text.contains("Still not in this context"), "{text}");
    }

    /// The repository whose rules a single message cannot carry: each message
    /// goes on from what the ones before it put in the window, until a rule
    /// longer than the cap has entered whole.
    #[test]
    fn compose_goes_on_from_what_entered_until_a_rule_past_the_cap_is_whole() {
        let long: String = (0..700)
            .map(|i| format!("\nRule {i} 는 지킨다.\n"))
            .collect();
        let (long, short) = (instruction("a.md", &long), instruction("b.md", "Rule b."));
        assert!(always_loaded::utf16_len(&long.text) > MAX_CONTEXT_CHARS);
        let mut entered = EnteredContext::default();
        let mut rules = 0;
        for message in 1.. {
            assert!(message < 5, "each message carries most of the cap");
            let pending: Vec<&Instruction> = [&long, &short]
                .into_iter()
                .filter(|instruction| !entered.holds(instruction))
                .collect();
            if pending.is_empty() {
                break;
            }
            let text = compose("src/x.rs", &pending, &entered, None);
            assert!(always_loaded::utf16_len(&text) <= MAX_CONTEXT_CHARS);
            assert_eq!(
                text.contains("b.md. The next call"),
                !text.contains("Rule b."),
                "what does not fit is named: {text}"
            );
            rules += part_count(&text);
            entered.take(session::Entry::Carried(&text));
        }
        assert_eq!(rules, 701, "nothing is carried twice");
    }

    #[test]
    fn compose_says_when_the_transcript_went_unread() {
        let a = instruction("a.md", "Rule a.");
        let text = compose(
            "src/x.rs",
            &[&a],
            &EnteredContext::default(),
            Some("gone.jsonl could not be read"),
        );
        assert!(text.contains("gone.jsonl could not be read"), "{text}");
        assert!(text.contains("Rule a."), "{text}");
    }
}
