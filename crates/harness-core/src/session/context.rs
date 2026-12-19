//! # context — what entered a context window, and what carried it there
//!
//! A window fills from what the transcript records: tool results, the
//! arguments the agent wrote into its calls, its prose and its thinking, user
//! turns, the summary a compaction leaves, and what the runtime attaches on its
//! own. [`ContextAnalyzer`] adds each up by its carrier, in characters: a
//! request is billed whole, so no carrier has a token count of its own.
//!
//! The transcript does not hold the system prompt or the tool definitions,
//! which every request rebuilds; [`super::Compaction::resumed_tokens`] bounds
//! them.
//!
//! [`EnteredContext`] answers the same question for one window and one
//! instruction file: whether the file's current text is in it. A memory
//! attachment carries one file, so it holds the file where its text equals
//! the file's [`Instruction::text`]; a hook's string, a page `context read`
//! printed and what a `Read` returned can carry parts of several, so each holds
//! every part it contains. A compaction starts the window over. `guard deliver`
//! asks it of a subagent's window as the subagent opens a file, and
//! [`DeliveryAnalyzer`] of every window that edited.
//!
//! ## What this module refuses to do
//!
//! - Never size what the record does not size. An entry whose size the record
//!   does not carry is counted in `entries` and left out of `measured`, so a
//!   row whose two differ says its `chars` is a floor.
//! - Never identify a carrier by wording. A user turn is grouped by the
//!   runtime's own authorship, a compaction summary by the mark the runtime
//!   sets on it, an attachment by the type it names.
//! - Never take a read through the shell for a read. A command's text says
//!   what it runs, not what reached the window, and reading it would be the
//!   wording match above. A page of `context read` is judged by its output,
//!   which holds the text itself.
//! - Never resolve a file the tree no longer holds. A window's edits are
//!   resolved against the tree as it is now, so a file gone since — a removed
//!   worktree's — is counted apart rather than resolved against whatever
//!   repository now lies above its path.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::record::{Authorship, EditCall, Record};
use crate::always_loaded;
use crate::context::{self, Instruction, Project};
use crate::wire_enum::wire_enum;

wire_enum! {
    /// What carried characters into a context window.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum ContextSourceKind {
        /// A tool's result, named by the tool. An image or a tool reference in
        /// it enters with no characters to count.
        ToolResult => "tool-result",
        /// The arguments the agent wrote into a call, named by the tool and
        /// sized as JSON: the call stays in the conversation as written.
        ToolInput => "tool-input",
        /// The agent's prose.
        AgentProse => "agent-prose",
        /// The agent's thinking, counted and never sized. A model that keeps
        /// earlier turns' thinking in context — Opus 4.5 and later, Sonnet 4.6
        /// and later — carries the full thinking, restored from the block's
        /// signature, while the transcript holds only what the display setting
        /// returned: nothing under `omitted`, a summary under `summarized`.
        AgentThinking => "agent-thinking",
        /// A user turn's text, named by its [`Authorship`].
        UserTurn => "user-turn",
        /// The summary a compaction left for the window after it.
        CompactSummary => "compact-summary",
        /// Something the runtime attached on its own, named by its type:
        /// memory, reminders, listings, notices of files changed underneath.
        Attachment => "attachment",
    }
}

/// Characters one carrier brought into context across the window.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ContextSource {
    /// A [`ContextSourceKind`].
    pub kind: String,
    /// The tool, the authorship or the attachment type, by `kind`. Absent for
    /// prose, thinking and a compaction summary, and for a tool result whose
    /// call is in another transcript.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether these entered a subagent's window rather than the main
    /// thread's. A row on the subagent side adds up windows that never saw
    /// each other.
    pub sidechain: bool,
    pub entries: usize,
    /// Of `entries`, those whose whole size the record carries.
    pub measured: usize,
    pub chars: usize,
}

#[derive(Default)]
struct Tally {
    entries: usize,
    measured: usize,
    chars: usize,
}

/// Adds up what entered context, carrier by carrier.
#[derive(Default)]
pub struct ContextAnalyzer {
    tallies: HashMap<(ContextSourceKind, Option<String>, bool), Tally>,
}

impl ContextAnalyzer {
    pub fn new() -> Self {
        Self::default()
    }

    fn add(
        &mut self,
        kind: ContextSourceKind,
        name: Option<&str>,
        sidechain: bool,
        chars: usize,
        measured: bool,
    ) {
        let tally = self
            .tallies
            .entry((kind, name.map(str::to_string), sidechain))
            .or_default();
        tally.entries += 1;
        tally.measured += usize::from(measured);
        tally.chars += chars;
    }

    pub fn observe(&mut self, record: &Record) {
        match record {
            Record::User(turn) => {
                let sidechain = turn.authorship == Authorship::Sidechain;
                for result in &turn.results {
                    self.add(
                        ContextSourceKind::ToolResult,
                        result.tool.as_deref(),
                        sidechain,
                        result.chars,
                        result.text_only,
                    );
                }
                if let Some(text) = &turn.text {
                    let (kind, name) = match turn.compact_summary {
                        true => (ContextSourceKind::CompactSummary, None),
                        false => (ContextSourceKind::UserTurn, Some(turn.authorship.as_str())),
                    };
                    self.add(kind, name, sidechain, text.chars().count(), turn.text_only);
                }
            }
            Record::Assistant(turn) => {
                for action in &turn.actions {
                    self.add(
                        ContextSourceKind::ToolInput,
                        Some(&action.tool),
                        turn.sidechain,
                        action.input_chars,
                        true,
                    );
                }
                if turn.chars > 0 {
                    self.add(
                        ContextSourceKind::AgentProse,
                        None,
                        turn.sidechain,
                        turn.chars,
                        true,
                    );
                }
                for _ in 0..turn.thinking {
                    self.add(
                        ContextSourceKind::AgentThinking,
                        None,
                        turn.sidechain,
                        0,
                        false,
                    );
                }
            }
            Record::Attachment(attachment) => self.add(
                ContextSourceKind::Attachment,
                Some(&attachment.kind),
                attachment.sidechain,
                attachment.rendered.unwrap_or(0),
                attachment.rendered.is_some(),
            ),
            Record::StopSummary(_) | Record::Compaction(_) => {}
        }
    }

    /// Most characters first, then by carrier, so a corpus serialises one way.
    pub fn finish(self) -> Vec<ContextSource> {
        let mut rows: Vec<(ContextSourceKind, ContextSource)> = self
            .tallies
            .into_iter()
            .map(|((kind, name, sidechain), t)| {
                (
                    kind,
                    ContextSource {
                        kind: kind.as_str().to_string(),
                        name,
                        sidechain,
                        entries: t.entries,
                        measured: t.measured,
                        chars: t.chars,
                    },
                )
            })
            .collect();
        rows.sort_by(|(ak, a), (bk, b)| {
            b.chars
                .cmp(&a.chars)
                .then(ak.cmp(bk))
                .then(a.name.cmp(&b.name))
                .then(a.sidechain.cmp(&b.sidechain))
        });
        rows.into_iter().map(|(_, row)| row).collect()
    }
}

/// One thing a transcript record says entered its window.
#[derive(Debug, Clone, Copy)]
pub enum Entry<'a> {
    /// A memory file's text, as the runtime attached it.
    Memory(&'a str),
    /// One string that can carry parts of several instructions: what a hook
    /// added to the window, or a page `context read` printed into it.
    Carried(&'a str),
    /// A `Read` of a file that can be an instruction, by the call's id. What
    /// enters is what comes back: a call can be refused, or ask for a part.
    Asked(&'a str),
    /// What the call with this id returned.
    Returned(&'a str, &'a str),
}

/// What has entered one window since it began or was last compacted, as far
/// as its transcript records it.
///
/// Cheap to clone: every text is shared, so a reader can keep what a window
/// held at each edit without copying what it held.
#[derive(Debug, Clone, Default)]
pub struct EnteredContext {
    /// Each memory text, trimmed as [`Instruction::text`] is, so a file's
    /// attachment and its current text compare whole.
    memory: HashSet<Arc<str>>,
    carried: Vec<Arc<str>>,
    /// The calls [`Entry::Asked`] named whose result has not come.
    awaited: HashSet<String>,
}

impl EnteredContext {
    pub fn take(&mut self, entry: Entry<'_>) {
        match entry {
            Entry::Memory(text) => {
                self.memory.insert(always_loaded::runtime_trim(text).into());
            }
            Entry::Carried(text) => self.carried.push(text.into()),
            Entry::Asked(call) => {
                self.awaited.insert(call.to_owned());
            }
            Entry::Returned(call, text) => {
                if self.awaited.remove(call) {
                    self.carried.push(unnumbered(text).into());
                }
            }
        }
    }

    /// Whether [`Self::take`] would change anything for `entry`.
    pub(super) fn wants(&self, entry: &Entry<'_>) -> bool {
        match entry {
            Entry::Returned(call, _) => self.awaited.contains(*call),
            Entry::Memory(_) | Entry::Carried(_) | Entry::Asked(_) => true,
        }
    }

    /// Whether a transcript line can hold the result of an awaited call.
    pub(super) fn awaits(&self, line: &str) -> bool {
        self.awaited.iter().any(|call| line.contains(call.as_str()))
    }

    /// Whether `instruction`'s current text is in the window. An instruction
    /// with no text has nothing to enter.
    pub fn holds(&self, instruction: &Instruction) -> bool {
        instruction.text.is_empty()
            || self.memory.contains(instruction.text.as_str())
            || instruction.parts().iter().all(|part| self.carries(part))
    }

    /// Whether something that carries parts of instructions carried `part`.
    pub fn carries(&self, part: &str) -> bool {
        self.carried.iter().any(|carried| carried.contains(part))
    }
}

/// The file text a `Read` result numbers line by line, `<n>` and a tab before
/// each. A line without a number is kept as it stands.
fn unnumbered(result: &str) -> String {
    let lines: Vec<&str> = result
        .split('\n')
        .map(|line| {
            let text = line.trim_start_matches(|c: char| c.is_ascii_digit());
            match text.strip_prefix('\t') {
                Some(text) if line.starts_with(|c: char| c.is_ascii_digit()) => text,
                _ => line,
            }
        })
        .collect();
    lines.join("\n")
}

/// What one side's windows edited, the instructions that load with it, and
/// how many of those the editing window held.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct InstructionDelivery {
    /// Files edited, once per window and file: the first `Edit`, `Write` or
    /// `MultiEdit` call naming each. A file edited again after a compaction
    /// is edited by another window and counts again.
    pub edited_files: usize,
    /// Of `edited_files`, those the resolver cannot answer for now — gone
    /// since, as a removed worktree's files are, or outside any repository —
    /// and left out of the two counts below.
    pub unresolved_files: usize,
    /// Path-scoped rules and nested memory files that load with the files
    /// resolved, with what they import, one per file and instruction, read as
    /// they stand now. An
    /// instruction edited since the window ran is held to its current text,
    /// which that window never saw.
    pub governing: usize,
    /// Of `governing`, those the editing window held before its first edit of
    /// the file ([`EnteredContext::holds`]).
    pub entered: usize,
}

/// Instruction delivery for the main thread and for subagents, apart: the
/// runtime delivers to the two differently, and a total would hide which one
/// a gap is in.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DeliveryFacts {
    pub main: InstructionDelivery,
    /// Every subagent's windows together.
    pub subagents: InstructionDelivery,
}

/// Counts, for every window that edited, the instructions that load with each
/// file it edited and how many it held.
#[derive(Default)]
pub struct DeliveryAnalyzer {
    /// The transcript, the window within it and the file, for each file
    /// counted.
    counted: HashSet<(PathBuf, usize, PathBuf)>,
    /// What [`context::texts`] answers for each file, `None` where it cannot.
    resolved: HashMap<PathBuf, Option<Arc<[Instruction]>>>,
    facts: DeliveryFacts,
}

impl DeliveryAnalyzer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observe(&mut self, record: &Record) {
        let Record::Assistant(turn) = record else {
            return;
        };
        for edit in &turn.edits {
            let key = (turn.citation.file.clone(), edit.window, edit.path.clone());
            if !self.counted.insert(key) {
                continue;
            }
            let instructions = self
                .resolved
                .entry(edit.path.clone())
                .or_insert_with(|| resolve_now(edit))
                .clone();
            let side = match turn.sidechain {
                true => &mut self.facts.subagents,
                false => &mut self.facts.main,
            };
            side.edited_files += 1;
            match instructions {
                None => side.unresolved_files += 1,
                Some(instructions) => {
                    side.governing += instructions.len();
                    side.entered += instructions
                        .iter()
                        .filter(|instruction| edit.held.holds(instruction))
                        .count();
                }
            }
        }
    }

    pub fn finish(self) -> DeliveryFacts {
        self.facts
    }
}

/// The instructions that load with an edited file as the tree stands now, from
/// the directory the edit was made in, or `None` where the file is gone or the
/// resolver refuses it.
fn resolve_now(edit: &EditCall) -> Option<Arc<[Instruction]>> {
    if !edit.path.is_absolute() || !edit.path.is_file() {
        return None;
    }
    let from = edit
        .cwd
        .as_deref()
        .or(edit.path.parent())
        .expect("an absolute file path has a parent");
    let project = Project::find(from).ok()?;
    let file = edit.path.to_str()?.to_owned();
    context::texts(&project, &[file]).ok().map(Arc::from)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::session::record::{
        AssistantTurn, Attachment, Citation, TokenUse, ToolAction, ToolResult, UserTurn,
    };

    fn cite(uuid: &str) -> Citation {
        Citation {
            session: "s1".into(),
            file: PathBuf::from("/corpus/s.jsonl"),
            uuid: uuid.into(),
            timestamp: jiff::Timestamp::from_second(100).unwrap(),
        }
    }

    fn user(uuid: &str, authorship: Authorship) -> UserTurn {
        UserTurn {
            citation: cite(uuid),
            authorship,
            text: None,
            text_only: false,
            results: Vec::new(),
            compact_summary: false,
            queued: false,
            follows_agent_output: false,
            interrupted: false,
            commit: None,
            edited_file: None,
            denial: None,
            failed_tool: None,
            prompt_id: None,
        }
    }

    fn row<'a>(
        rows: &'a [ContextSource],
        kind: ContextSourceKind,
        name: Option<&str>,
    ) -> &'a ContextSource {
        rows.iter()
            .find(|r| r.kind == kind.as_str() && r.name.as_deref() == name)
            .unwrap_or_else(|| panic!("no {} {name:?} row", kind.as_str()))
    }

    fn run(records: &[Record]) -> Vec<ContextSource> {
        let mut a = ContextAnalyzer::new();
        for r in records {
            a.observe(r);
        }
        a.finish()
    }

    #[test]
    fn a_result_carrying_an_image_is_an_entry_whose_size_is_a_floor() {
        let rows = run(&[Record::User(UserTurn {
            results: vec![
                ToolResult {
                    tool: Some("Read".into()),
                    chars: 40,
                    text_only: true,
                },
                ToolResult {
                    tool: Some("Read".into()),
                    chars: 2,
                    text_only: false,
                },
            ],
            ..user("u1", Authorship::Unclaimed)
        })]);

        let read = row(&rows, ContextSourceKind::ToolResult, Some("Read"));
        assert_eq!((read.entries, read.measured, read.chars), (2, 1, 42));
    }

    #[test]
    fn a_compaction_summary_is_its_own_carrier_and_not_an_unclaimed_turn() {
        let rows = run(&[
            Record::User(UserTurn {
                text: Some("summary".into()),
                text_only: true,
                compact_summary: true,
                ..user("u1", Authorship::Unclaimed)
            }),
            Record::User(UserTurn {
                text: Some("[Request interrupted by user]".into()),
                text_only: true,
                ..user("u2", Authorship::Unclaimed)
            }),
        ]);

        assert_eq!(row(&rows, ContextSourceKind::CompactSummary, None).chars, 7);
        let unclaimed = row(&rows, ContextSourceKind::UserTurn, Some("unclaimed"));
        assert_eq!((unclaimed.entries, unclaimed.chars), (1, 29));
    }

    #[test]
    fn thinking_is_counted_and_never_sized() {
        let rows = run(&[Record::Assistant(AssistantTurn {
            citation: cite("a1"),
            actions: vec![ToolAction {
                tool: "Bash".into(),
                asset: None,
                input_chars: 16,
            }],
            tokens: TokenUse::default(),
            message: None,
            model: None,
            sidechain: false,
            chars: 5,
            thinking: 3,
            edits: Vec::new(),
        })]);

        let thinking = row(&rows, ContextSourceKind::AgentThinking, None);
        assert_eq!(
            (thinking.entries, thinking.measured, thinking.chars),
            (3, 0, 0)
        );
        assert_eq!(row(&rows, ContextSourceKind::AgentProse, None).chars, 5);
        assert_eq!(
            row(&rows, ContextSourceKind::ToolInput, Some("Bash")).chars,
            16
        );
    }

    #[test]
    fn an_attachment_without_a_recorded_size_is_counted_apart_from_one_with() {
        let attachment = |uuid: &str, rendered: Option<usize>| {
            Record::Attachment(Attachment {
                citation: cite(uuid),
                kind: "edited_text_file".into(),
                rendered,
                memory: Vec::new(),
                sidechain: false,
            })
        };
        let rows = run(&[attachment("x1", Some(300)), attachment("x2", None)]);

        let edited = row(
            &rows,
            ContextSourceKind::Attachment,
            Some("edited_text_file"),
        );
        assert_eq!((edited.entries, edited.measured, edited.chars), (2, 1, 300));
    }

    #[test]
    fn the_two_windows_are_two_rows() {
        let result = |uuid: &str, authorship| {
            Record::User(UserTurn {
                results: vec![ToolResult {
                    tool: Some("Bash".into()),
                    chars: 10,
                    text_only: true,
                }],
                ..user(uuid, authorship)
            })
        };
        let rows = run(&[
            result("u1", Authorship::Unclaimed),
            result("u2", Authorship::Sidechain),
            result("u3", Authorship::Sidechain),
        ]);

        let sides: Vec<(bool, usize)> = rows.iter().map(|r| (r.sidechain, r.chars)).collect();
        assert_eq!(sides, [(true, 20), (false, 10)]);
    }
}
