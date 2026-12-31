//! PreToolUse instruction delivery — the instructions that load with a file,
//! put in front of a subagent they do not load for.
//!
//! The runtime loads a path-scoped rule for a file its file tools open, and for
//! one a shell command reads alone and with no pipe (/en/tools-reference); an
//! agent opens many files otherwise. It also matches a rule's `paths:` below
//! the directory holding the rule's `.claude`, and a subagent in a worktree of
//! its own keeps the instruction files of the conversation that dispatched it
//! (/en/memory, /en/worktrees), so where that conversation itself stands in a
//! worktree, the subagent's is beside it. Either way the change can be written
//! without the rules its review holds it to. Nothing on the event says whether
//! the runtime will load a rule, so the rules go to every subagent: one the
//! runtime loads as well arrives twice, which costs characters where a missing
//! one costs the rule. [`deliver`]
//! takes the text that loads with the files a call opens ([`context::texts`]),
//! reads the subagent's own transcript for what its window already holds
//! ([`session::last_window`]), and returns what has not entered, as
//! the runtime would inject it. What it returns is recorded in that
//! transcript, so a later call finds it there and goes on from it: one message
//! carries [`MAX_CONTEXT_CHARS`], and the rules of a large repository take
//! several. What the calls beside it in one message deliver is not recorded
//! yet, and is known from [`in_flight`].
//!
//! It acts where the runtime loads a rule: on a file opened with `Read` or
//! from the shell ([`opened`]) as on the edit tools. `additionalContext`
//! reaches the model next to the call's result, so a delivery made on the edit
//! alone would come after the edit was written. A file edited and never opened
//! before still gets its delivery that late.
//!
//! What a session holds from launch is left out: the runtime gives a subagent
//! that set itself, or the subagent's definition declines it.
//!
//! Everything fails open. Delivery adds context and decides nothing, so a
//! hook that could not deliver lets the call proceed, and says why only where
//! the operator can do something about it. A transcript it cannot read is a
//! window that holds nothing: a second delivery costs characters, a missed
//! one costs the rule.

use std::collections::HashSet;
use std::path::PathBuf;

use serde::Deserialize;

use super::in_flight::{self, InFlight, PartId};
use super::opened;
use crate::always_loaded;
use crate::context::text::Passages;
use crate::context::{self, Instruction, Project};
use crate::error::Error;
use crate::session::{self, EnteredContext, LastWindow, discovery};

/// The most one `additionalContext` string carries into the window. Past it
/// the runtime saves the string to a file and puts its path and a preview of
/// the first 2,000 characters in its place, without asking Claude to read the
/// file (/en/hooks), so an instruction cut there arrives as a fragment. Counted
/// in UTF-16 code units, never fewer than its characters.
pub const MAX_CONTEXT_CHARS: usize = 10_000;

/// The most of it spent on naming what is left out. A list past it ends in a
/// count, so that however many instructions wait, the message carries some.
const MAX_NAMES_CHARS: usize = 1_500;

/// What one call gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// Nothing to add: the main thread's call, a call opening no file a
    /// repository holds, or a window that already holds every instruction that
    /// loads with it.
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
    tool_use_id: Option<String>,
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
    let files = opened::files(&event.tool_name, &event.tool_input, &event.cwd);
    if files.is_empty() {
        return Delivery::Quiet;
    }
    let governing = Project::find(&event.cwd).and_then(|project| {
        let files = context::held(&project, files)?;
        // No target would ask for what governs the project as a whole.
        let instructions = match files.is_empty() {
            true => Vec::new(),
            false => context::texts(&project, &files)?,
        };
        Ok((files, instructions))
    });
    let (files, instructions) = match governing {
        Ok(governing) => governing,
        Err(e) => return skip(&e),
    };
    if instructions.is_empty() {
        return Delivery::Quiet;
    }
    let transcript = event
        .transcript_path
        .as_deref()
        .and_then(|path| discovery::subagent_transcript(path, agent_id));
    let (window, unread) = match &transcript {
        Some(path) => match session::last_window(path, &in_flight::calls(path)) {
            Ok(window) => (window, None),
            Err(e) => (
                LastWindow::default(),
                Some(format!("{} could not be read: {e}", path.display())),
            ),
        },
        None => (
            LastWindow::default(),
            Some("the hook event names no transcript of this subagent".to_string()),
        ),
    };
    let LastWindow { entered, over } = window;
    // Nothing shows a call to be over in a transcript that cannot be read, so
    // there what is noted would never enter.
    let readable = transcript.filter(|_| unread.is_none());
    let turn = event
        .tool_use_id
        .zip(readable.and_then(|path| InFlight::take(&path).ok()));
    let on_their_way = turn
        .as_ref()
        .map_or_else(HashSet::new, |(_, in_flight)| in_flight.parts(&over));
    let names: Vec<String> = instructions
        .iter()
        .map(|instruction| instruction.path.display().to_string())
        .collect();
    let waiting = missing(&names, &instructions, &entered, &on_their_way);
    let delivery =
        (!waiting.is_empty()).then(|| compose(&listed(&files), waiting, unread.as_deref()));
    let (text, carried) = delivery.unzip();
    if let Some((call, in_flight)) = turn {
        in_flight.note(&call, carried.unwrap_or_default(), &over);
    }
    text.map_or(Delivery::Quiet, Delivery::Context)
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

/// The parts of `instructions`, each under its name in `names`, that have
/// neither entered nor are `on_their_way`.
fn missing<'a>(
    names: &'a [String],
    instructions: &'a [Instruction],
    entered: &EnteredContext,
    on_their_way: &HashSet<&PartId>,
) -> Passages<'a> {
    let mut waiting = Passages::default();
    for (name, instruction) in names.iter().zip(instructions) {
        if !entered.holds(instruction) {
            waiting.queue(name, &instruction.parts(), |number, part| {
                !entered.carries(part) && !on_their_way.contains(&(name.clone(), number))
            });
        }
    }
    waiting
}

/// The `additionalContext` for what is `waiting`, held to
/// [`MAX_CONTEXT_CHARS`]: its parts in order, as far as they fit, and which
/// those are. What does not fit is named, and the next call on a file it
/// governs goes on with it.
///
/// Statements of fact rather than instructions to the model, which the hooks
/// page asks of `additionalContext`.
fn compose(files: &str, mut waiting: Passages<'_>, unread: Option<&str>) -> (String, Vec<PartId>) {
    let mut head = format!(
        "Instructions governing {files} that had not entered this context, from the \
         repository's own files as Claude Code loads them."
    );
    if let Some(unread) = unread {
        head.push_str(&format!(
            " This context's transcript was not read ({unread}), so every instruction \
             governing them counts as not entered."
        ));
    }
    let message = |carried: &str, waiting: &[String]| match waiting {
        [] => format!("{head}{carried}"),
        waiting => format!(
            "{head}{carried}\n\nStill not in this context, past what one message carries: {}. \
             The next call that opens a file they govern carries more of them, and `harnex \
             context read --raw` with that file prints them all, a page at a time.",
            listed(waiting)
        ),
    };
    let mut carried = waiting.ids();
    let text = waiting.take(|text, waiting| {
        always_loaded::utf16_len(&message(text, waiting)) <= MAX_CONTEXT_CHARS
    });
    carried.truncate(carried.len() - waiting.ids().len());
    (message(&text, &waiting.named()), carried)
}

/// `names` in order, as many as [`MAX_NAMES_CHARS`] holds and then how many
/// more there are.
fn listed(names: &[String]) -> String {
    let mut listed = String::new();
    for (at, name) in names.iter().enumerate() {
        let separator = if at == 0 { "" } else { ", " };
        let longer = format!("{listed}{separator}{name}");
        if always_loaded::utf16_len(&longer) > MAX_NAMES_CHARS {
            let more = names.len() - at;
            return match at {
                0 => format!("{more} files"),
                _ => format!("{listed} and {more} more"),
            };
        }
        listed = longer;
    }
    listed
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

    /// The message for what `entered` lacks of `rules`, unless it lacks none.
    fn message(
        rules: &[Instruction],
        entered: &EnteredContext,
        unread: Option<&str>,
    ) -> Option<String> {
        let names: Vec<String> = rules
            .iter()
            .map(|rule| rule.path.display().to_string())
            .collect();
        let waiting = missing(&names, rules, entered, &HashSet::new());
        (!waiting.is_empty()).then(|| compose("src/x.rs", waiting, unread).0)
    }

    fn part_count(text: &str) -> usize {
        text.matches("\nRule ").count()
    }

    #[test]
    fn compose_carries_every_instruction_that_fits() {
        let rules = [
            instruction("a.md", "Rule a."),
            instruction("b.md", "Rule b."),
        ];
        let text = message(&rules, &EnteredContext::default(), None).unwrap();
        assert!(text.contains("Contents of a.md:\n\nRule a."), "{text}");
        assert!(text.contains("Contents of b.md:\n\nRule b."), "{text}");
        assert!(!text.contains("Still not in this context"), "{text}");
    }

    /// A repository whose rules a single message cannot carry: each message
    /// goes on from what the ones before it put in the window, within the cap,
    /// until every rule has entered whole.
    #[test]
    fn compose_goes_on_from_what_entered_until_every_rule_is_whole() {
        let rule = |name: &str, lines: usize| {
            let text: String = (0..lines)
                .map(|i| format!("\nRule {i} of {name} 는 지킨다.\n"))
                .collect();
            instruction(&format!("{name}.md"), &text)
        };
        let long_name = |i: usize| format!("{i:03}-{}", "x".repeat(150));
        let shapes: [Vec<Instruction>; 4] = [
            vec![rule("a", 700), rule("b", 1)],
            // One rule just past the cap, by every size near it: the names left
            // over grow when a rule is carried in part.
            (375..425).map(|lines| rule("edge", lines)).collect(),
            (0..90).map(|i| rule(&long_name(i), 1)).collect(),
            (0..12).map(|i| rule(&long_name(i), 15)).collect(),
        ];
        let [several, edges, many, large] = shapes;
        let alone = edges.into_iter().map(|rule| vec![rule]);
        for rules in [several, many, large].into_iter().chain(alone) {
            let total: usize = rules.iter().map(|rule| part_count(&rule.text)).sum();
            let mut entered = EnteredContext::default();
            let mut carried = 0;
            while let Some(text) = message(&rules, &entered, None) {
                let size = always_loaded::utf16_len(&text);
                assert!(size <= MAX_CONTEXT_CHARS, "{size}");
                let more = part_count(&text);
                assert!(more > 0, "every message carries some: {text}");
                carried += more;
                entered.take(session::Entry::Carried(&text));
                let left = rules.iter().any(|rule| !entered.holds(rule));
                assert_eq!(
                    text.contains("Still not in this context"),
                    left,
                    "what does not fit is named: {text}"
                );
            }
            assert_eq!(carried, total, "nothing is carried twice");
        }
    }

    #[test]
    fn compose_says_when_the_transcript_went_unread() {
        let rules = [instruction("a.md", "Rule a.")];
        let unread = Some("gone.jsonl could not be read");
        let text = message(&rules, &EnteredContext::default(), unread).unwrap();
        assert!(text.contains("gone.jsonl could not be read"), "{text}");
        assert!(text.contains("Rule a."), "{text}");
    }
}
