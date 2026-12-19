//! # record — the transcript shapes this module consumes, and what it could not read
//!
//! A Claude Code transcript is JSONL whose vocabulary is undocumented and
//! moves: a runtime release can add record `type` values this binary does not
//! read. Modelling that vocabulary as a closed enum would make a future record
//! type a parse failure, and a parse failure that is skipped reads as a shorter
//! session — a *better* number, arrived at silently. So only the types this
//! module consumes are closed; every other value is counted into [`Coverage`]
//! under its own name, and `system`, whose subtypes are read only in part, is
//! counted under a qualified one (`system:local_command`) so consuming one
//! member does not hide the growth of the rest. An attachment is read whatever
//! its type and keeps the runtime's name for it, so a type that arrives
//! tomorrow is a row of its own rather than a gap.
//!
//! [`Authorship`] is the one classification made here, and it is made from the
//! runtime's own attribution rather than from the text. `origin.kind` is the
//! runtime's answer to "whose turn is this"; where it is absent the runtime
//! made no claim, and neither does this module. Reconstructing authorship from
//! phrasing would put a word list in source that tomorrow's phrasing is not in.
//!
//! A denied tool call is attributed the same way. The runtime writes its reason
//! into the result's message text, which would have to be pattern-matched; it
//! also writes `tool_use_id`, which resolves to the call that was denied
//! through the ordinary Anthropic tool protocol, so the text is never read.
//!
//! ## What this module refuses to do
//!
//! - Never infer authorship, or what was denied, from message text. An
//!   unrecognised prompt source classifies as
//!   [`Authorship::SourceUnrecognised`], never as authored, so an upstream
//!   addition lowers coverage instead of entering the statistics.
//! - Never model the full record vocabulary. Unconsumed types and subtypes are
//!   counted, not rejected and not dropped.
//! - Never carry prompt text or tool input into a serialised shape the caller
//!   did not ask for. Text is held for analysis and released; the one call
//!   input that survives its record rides [`Denial`], because a refusal is
//!   only legible as the thing that was refused.
//! - Never treat "read nothing" as "found nothing". A discovered file that
//!   cannot be opened is counted, and the caller is told.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use super::context::{EnteredContext, Entry};
use crate::context::text::PAGE_HEADING;
use crate::wire_enum::wire_enum;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// Prompt sources whose text the operator typed.
///
/// Inverted deliberately: naming the authored sources means a source this
/// binary has not seen — a new one, or an absent field — falls to
/// [`Authorship::SourceUnrecognised`] and shows up as reduced coverage. Naming
/// the *un*authored ones instead would let an upstream addition enter the
/// prompt statistics as though the operator had written it.
const AUTHORED_PROMPT_SOURCES: &[&str] = &["typed", "queued"];

/// The prompt source the runtime records when a turn was submitted while the
/// agent was still working.
///
/// This is what makes a submission boundary observable rather than guessed. A
/// person sending three messages before the agent replies has sent one
/// instruction, and asking a clock how close together they arrived is a proxy
/// for a fact the runtime already wrote down, so no gap threshold stands in
/// for it.
///
/// It says the operator did not wait, not what they meant by it — see
/// [`UserTurn::follows_agent_output`].
const QUEUED_PROMPT_SOURCE: &str = "queued";

/// The attachment carrying a memory file the runtime loaded because work
/// reached its path.
const NESTED_MEMORY_ATTACHMENT: &str = "nested_memory";

/// The attachment carrying the memory a session is given without reaching a
/// path — the operator's `CLAUDE.md`, the project's, and every rule without
/// `paths:`. It usually arrives before the first answer of a session or of a
/// compacted window, and can also arrive inside one.
const INSTRUCTIONS_ATTACHMENT: &str = "instructions";

/// The attachment carrying what hooks added to a window, one string per hook
/// output in `content` — a PreToolUse hook's `additionalContext` among them,
/// recorded in the transcript of the window it reached, a subagent's own.
const HOOK_CONTEXT_ATTACHMENT: &str = "hook_additional_context";

/// The tool that reads a file into the window, naming it under
/// [`FILE_PATH_KEY`].
pub const READ_TOOL: &str = "Read";

/// How the name of a file that can be an instruction ends. One an import names
/// otherwise is read as not entered, which costs a second delivery.
const INSTRUCTION_SUFFIX: &str = ".md";

/// The input key the file tools name their file under, always absolute.
pub(crate) const FILE_PATH_KEY: &str = "file_path";

/// The tools that write a file, each naming it under [`FILE_PATH_KEY`].
pub const EDIT_TOOLS: &[&str] = &["Edit", "Write", "MultiEdit"];

/// The tool that runs a shell line, carrying it under [`COMMAND_KEY`].
pub const SHELL_TOOL: &str = "Bash";

/// The input key the shell tool carries its line under.
pub(crate) const COMMAND_KEY: &str = "command";

/// The system record carrying one Stop event's hook accounting.
const STOP_SUMMARY_SUBTYPE: &str = "stop_hook_summary";

/// The system record marking where the session's context was compacted.
const COMPACT_BOUNDARY_SUBTYPE: &str = "compact_boundary";

/// The slash command that compacts a session, and the tags its record wraps the
/// operator's arguments in.
const COMPACT_COMMAND: &str = "<command-name>/compact</command-name>";
const COMMAND_ARGS_OPEN: &str = "<command-args>";
const COMMAND_ARGS_CLOSE: &str = "</command-args>";

/// What the operator asked a compaction to keep, from one turn.
///
/// The runtime writes the command into a record of its own and the operator
/// never types that wrapper, so a turn it attributes to the operator quoting the
/// tag — a prompt about this very feature — is their prose and not a command.
/// Both conditions are the shape the runtime writes: a command record opens
/// with the tag and carries no prompt source.
///
/// `None` where the turn is not a compact command. `Some("")` where it is one
/// given no arguments — the operator compacting without saying what to keep,
/// which is a different answer from the runtime compacting on its own.
pub(crate) fn compact_instruction(turn: &UserTurn) -> Option<String> {
    if turn.authorship == Authorship::Authored {
        return None;
    }
    let text = turn.text.as_deref()?;
    if !text.trim_start().starts_with(COMPACT_COMMAND) {
        return None;
    }
    let Some((_, rest)) = text.split_once(COMMAND_ARGS_OPEN) else {
        return Some(String::new());
    };
    let args = rest.split_once(COMMAND_ARGS_CLOSE).map_or(rest, |(a, _)| a);
    Some(args.trim().to_string())
}

/// Tools that invoke a harness element: the input key naming it, the kind it
/// is, and the key carrying what the call handed it.
///
/// The only per-tool argument vocabulary this module admits. The name key is
/// admitted because its value is an element's own name rather than anything
/// the operator wrote — which is what lets it be reported plainly. The charge
/// key's value IS operator-written, so only its size is ever read; the text
/// stays out of this crate, which is why no verbatim-text option reaches it.
/// `Task` and `Agent` both appear because the runtime renamed the tool and a
/// corpus can span both. Slash commands are absent: their `command` carries
/// arguments as well as a name, so it is operator text and not an element.
const ASSET_TOOL_KEYS: &[(&str, &str, &str, &str)] = &[
    ("Skill", "skill", "skill", "args"),
    ("Task", "subagent_type", "agent", "prompt"),
    ("Agent", "subagent_type", "agent", "prompt"),
];

/// A harness element a tool call invoked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AssetCall {
    /// `skill` or `agent`, unified across the tool rename.
    pub kind: String,
    pub name: String,
    /// Characters of what the call handed the element — an agent's `prompt`,
    /// a skill's `args`. A floor where the key is optional: a `Skill` call can
    /// pass the skill's name alone, which is zero characters handed and not an
    /// unread one.
    ///
    /// Only a string is read, so a charge the record carries as some other
    /// shape reads as zero beside those, and a reader that needs the two apart
    /// needs a record that distinguishes them first.
    pub chars: usize,
}

/// The harness element a tool call invoked, or `None` when the tool is not one
/// that invokes an element or the element's own key is absent or not a string.
fn asset_of(tool: &str, input: &serde_json::Value) -> Option<AssetCall> {
    let (key, kind, charge) = ASSET_TOOL_KEYS
        .iter()
        .find_map(|(t, key, kind, charge)| (*t == tool).then_some((*key, *kind, *charge)))?;
    Some(AssetCall {
        kind: kind.to_string(),
        name: input.get(key)?.as_str()?.to_string(),
        chars: input
            .get(charge)
            .and_then(serde_json::Value::as_str)
            .map_or(0, |text| text.chars().count()),
    })
}

/// Record types this module reads. Everything else is counted by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConsumedType {
    User,
    Assistant,
    Attachment,
    System,
}

impl ConsumedType {
    fn from_str(s: &str) -> Option<Self> {
        Some(match s {
            "user" => Self::User,
            "assistant" => Self::Assistant,
            "attachment" => Self::Attachment,
            "system" => Self::System,
            _ => return None,
        })
    }
}

/// Where a fact came from, precise enough to reopen.
///
/// Every fact this module emits carries one. It is what lets a reader verify a
/// number by hand and what lets the skill read the surrounding turns to reason
/// about a finding the oracle only counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Citation {
    pub session: String,
    pub file: PathBuf,
    pub uuid: String,
    #[schemars(with = "crate::export::TimestampSchema")]
    pub timestamp: Timestamp,
}

wire_enum! {
    /// The runtime's attribution of a user turn, as recorded.
    ///
    /// Only [`Authorship::Authored`] enters prompt statistics. The rest are
    /// reported separately so a consumer sees what was set aside and why.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum Authorship {
        /// `origin.kind == "human"` with a prompt source the operator types.
        Authored => "authored",
        /// `origin.kind == "human"` with a prompt source outside
        /// [`AUTHORED_PROMPT_SOURCES`], including an absent one. The runtime says a
        /// person is behind the turn but not that they wrote its text.
        SourceUnrecognised => "source-unrecognised",
        /// `origin.kind` present and not `human` — the runtime attributed the turn
        /// to something other than the operator.
        Attributed => "attributed",
        /// A subagent transcript turn.
        Sidechain => "sidechain",
        /// No `origin.kind`. The runtime made no authorship claim, so neither does
        /// this module. It is the ordinary shape of interrupts, resumptions and
        /// injected context, not a defect.
        Unclaimed => "unclaimed",
    }
}

impl Authorship {
    /// Whether the runtime claimed a person was behind this turn.
    ///
    /// Two questions are answered from one classification and only this one
    /// decides the instruction boundary: whether the operator *wrote* the text
    /// is [`Self::Authored`], and it governs what the repetition statistics
    /// read. A prompt the operator chose rather than typed is still an
    /// instruction the agent worked under, and dropping it would attribute its
    /// turns, tokens and commits to whatever came before.
    ///
    /// The coverage ratio is taken over this population: turns the runtime
    /// never claimed are outside the question, not failures to answer it.
    pub fn claims_a_person(self) -> bool {
        matches!(self, Self::Authored | Self::SourceUnrecognised)
    }
}

/// A tool call the runtime refused to run.
///
/// `kind` stays a string, because the vocabulary is upstream: a value this
/// build has not seen appears as its own row rather than being dropped by an
/// enum. [`super::harness::DenialGroup::kind`] says what the observed ones cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Denial {
    pub kind: String,
    /// The tool named by the call this denial answered, resolved through
    /// `tool_use_id`. `None` when the call is not in the same transcript.
    pub tool: Option<String>,
    /// The refused call's own input, which is what makes two refusals the same
    /// refusal without this module deciding which of a tool's arguments
    /// matters. Operator-written, so it is grouped on always and reported only
    /// when the caller asks for text.
    pub input: Option<serde_json::Value>,
}

/// What a tool did: how often it was called, and how often a call came back an
/// error.
///
/// A refused call is not a failure — it never ran, and it is grouped in
/// `harness.denials` instead. The runtime marks a refusal with its own field
/// and marks the result an error as well, so counting the error flag alone
/// would report the harness's refusals as the tool's failures.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
pub struct ToolUse {
    pub calls: usize,
    /// A floor: a result whose call is recorded in another transcript cannot be
    /// attributed to a tool and is not counted here.
    pub failed: usize,
}

/// One tool invocation, reduced to what this module reads.
///
/// The arguments do not survive the record beyond their size: a Bash input
/// carries the operator's command text, and what a call did is read from the
/// tool it named. [`ASSET_TOOL_KEYS`] and the file tools' [`FILE_PATH_KEY`] are
/// the only places a tool's argument vocabulary enters this crate, because a
/// harness element's name and a file's path are not operator prose; a path is
/// held only to resolve it, and leaves as a count.
#[derive(Debug, Clone)]
pub struct ToolAction {
    pub tool: String,
    /// The harness element this call invoked, if it invoked one.
    pub asset: Option<AssetCall>,
    /// Characters of the arguments as JSON — the call stays in the
    /// conversation as the agent wrote it.
    pub input_chars: usize,
}

/// A tool result as it entered context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResult {
    /// The tool whose call it answers, resolved through `tool_use_id`. `None`
    /// when the call is not in the same transcript.
    pub tool: Option<String>,
    /// Characters of its text.
    pub chars: usize,
    /// Whether text is all it carried, so `chars` is its whole size. An image
    /// or a tool reference enters context with no characters to count.
    pub text_only: bool,
}

/// A user turn, reduced to what this module reads.
#[derive(Debug, Clone)]
pub struct UserTurn {
    pub citation: Citation,
    pub authorship: Authorship,
    /// What the person wrote, joined from the message's text blocks. `None`
    /// when there are none: a tool result is a tool result, not a turn.
    pub text: Option<String>,
    /// Whether the text is all the turn carried beside its tool results, so
    /// its characters are the turn's whole size. A pasted image is not text.
    pub text_only: bool,
    /// The tool results this record carried, in block order.
    pub results: Vec<ToolResult>,
    /// Whether the runtime marked this turn as the summary a compaction left
    /// for the next window. A summary carries no `origin`, so without the mark
    /// each reads as an unclaimed turn.
    pub compact_summary: bool,
    /// Whether the runtime marked this turn as submitted while the agent was
    /// working. Only meaningful on an [`Authorship::Authored`] turn.
    pub queued: bool,
    /// Whether the agent produced anything since the previous user turn.
    ///
    /// The two readings of [`UserTurn::queued`] separate here and nowhere
    /// else. A queued turn with nothing produced yet is the operator still
    /// composing; a queued turn after the agent has spoken is the operator
    /// reacting to what it did, so treating every queued turn as one
    /// instruction folds the second kind into an instruction it was arguing
    /// with.
    pub follows_agent_output: bool,
    /// Whether the runtime recorded this turn as the point an agent turn was
    /// cut short.
    ///
    /// A floor, not a count: the runtime writes the field on only some of the
    /// interruptions its own wording records. Reading it as the number of
    /// interruptions understates them.
    pub interrupted: bool,
    /// The commit a tool result on this record reported.
    ///
    /// A floor. The runtime attaches `gitOperation` to some commits and not
    /// others. Anything denominated in observed commits therefore reads high,
    /// and `repository.authored_in_span` is what makes the gap visible.
    pub commit: Option<String>,
    /// The file a tool result on this record reported editing.
    pub edited_file: Option<PathBuf>,
    /// The refusal a tool result on this record reported.
    pub denial: Option<Denial>,
    /// The tool of a call that ran and came back an error, resolved through
    /// `tool_use_id`. `None` where the call was refused instead — a refusal is
    /// [`UserTurn::denial`] and never both.
    pub failed_tool: Option<String>,
    /// The runtime's id for the prompt this record was made under, which hook
    /// payloads carry as `prompt_id`. Only user records carry it, and a
    /// subagent's records carry the parent's.
    pub prompt_id: Option<String>,
}

/// An assistant turn, reduced to the actions it took.
#[derive(Debug, Clone)]
pub struct AssistantTurn {
    pub citation: Citation,
    pub actions: Vec<ToolAction>,
    pub tokens: TokenUse,
    /// The message this turn is a block of. A message is one charge however
    /// many records report it, and the runtime writes those records into more
    /// than one file.
    pub message: Option<String>,
    /// The model that produced this turn, as the runtime named it.
    pub model: Option<String>,
    /// Whether a subagent took it. A subagent's transcript carries its
    /// parent's session id, so nothing else separates the two threads, and
    /// they do not share a context: a compaction of the parent leaves a
    /// running subagent's own window untouched.
    pub sidechain: bool,
    /// Characters of prose this turn wrote, which is what a reader of it
    /// spends time on. A message's text lands on its last record, gathered
    /// there from the records before it: the runtime writes one record per
    /// content block, so a turn that narrated and then called a tool wrote its
    /// prose in the record before the one that closes the message.
    pub chars: usize,
    /// Thinking blocks this record carried — counted, never sized, for the
    /// reason [`super::context::ContextSourceKind::AgentThinking`] gives.
    pub thinking: usize,
    /// The files this record's [`EDIT_TOOLS`] calls named.
    pub edits: Vec<EditCall>,
}

/// A file an edit tool call named, and what the window making the call held
/// before it.
#[derive(Debug, Clone)]
pub struct EditCall {
    pub path: PathBuf,
    /// The directory the call was made in.
    pub cwd: Option<PathBuf>,
    /// Which window of its transcript made the call: the compactions before it.
    pub window: usize,
    /// What that window held before this record — read off the whole
    /// transcript in its own order, records outside the caller's window
    /// included, as everything [`Thread`] holds is.
    pub held: Arc<EnteredContext>,
}

/// Where a session's context was compacted, and what it cost.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Compaction {
    pub citation: Citation,
    /// The runtime's own word for why, such as `manual` or `auto`, kept as a
    /// string because the vocabulary is upstream.
    pub trigger: String,
    pub pre_tokens: u64,
    pub post_tokens: u64,
    /// The session's running total, not this event's drop. It equals
    /// `pre_tokens - post_tokens` only on a session's first compaction and
    /// rises monotonically after, so summing it across a session counts the
    /// same tokens again at every boundary.
    pub cumulative_dropped_tokens: u64,
    pub duration_ms: u64,
    /// What the next main-thread request actually carried.
    ///
    /// `post_tokens` is the summary the boundary left; this is the prompt built
    /// on top of it. Their difference is an upper bound on what the runtime
    /// rebuilds — the system prompt, the tool definitions and the always-loaded
    /// memory, none of which a compaction can drop — because it also carries
    /// whatever else reached the first charged message.
    ///
    /// `None` where no charged main-thread request reached this boundary before
    /// the window ended or the session compacted again. A subagent's turn is
    /// passed over: it runs on its own context, which this boundary did not
    /// touch, and so is a subagent's own boundary, for the same reason
    /// `recovery` reads only the main thread.
    pub resumed_tokens: Option<u64>,
    /// How much the operator asked the compaction to keep, in characters.
    /// `None` where no `/compact` preceded the boundary — the runtime compacted
    /// on its own. `Some(0)` where the operator compacted and asked for nothing.
    pub instruction_chars: Option<usize>,
    /// What they asked, verbatim. Operator text, so it is withheld unless the
    /// caller asked for text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    /// Whether a subagent's window was compacted rather than the main thread's.
    /// A subagent's transcript carries its parent's session id, so this is what
    /// separates the two boundaries.
    pub sidechain: bool,
}

/// What one turn, instruction or window spent.
///
/// Four counts that never add to a price: they bill differently and this module
/// does not know by how much. A single number would need a price list that is
/// neither ours nor stable, so the reader gets the counts and money is never
/// named. `prompt` adds three of them, which is a size and not a price.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TokenUse {
    pub input: u64,
    pub cache_creation: u64,
    pub cache_read: u64,
    pub output: u64,
}

impl TokenUse {
    pub fn add(&mut self, other: TokenUse) {
        self.input += other.input;
        self.cache_creation += other.cache_creation;
        self.cache_read += other.cache_read;
        self.output += other.output;
    }

    /// What one request carried, however it was billed. The three input counts
    /// partition a single prompt, and where a token was served from is a price
    /// rather than a size.
    ///
    /// Summed over requests this is throughput and not context. `cache_read`
    /// carries the whole prefix again on every turn, so a window that takes
    /// more turns to answer the same instruction reads higher at an identical
    /// context size.
    pub fn prompt(&self) -> u64 {
        self.input + self.cache_creation + self.cache_read
    }
}

/// Something the runtime attached to a window on its own, and the memory files
/// it carried.
#[derive(Debug, Clone)]
pub struct Attachment {
    pub citation: Citation,
    /// The runtime's name for it, kept as a string because the vocabulary is
    /// upstream and grows.
    pub kind: String,
    /// Characters the runtime recorded rendering into context. Present on every
    /// memory attachment from runtime 2.1.263 and on none before 2.1.261, so
    /// `None` says the size is not recorded, not that nothing entered.
    pub rendered: Option<usize>,
    /// Memory files it carried. Empty for every attachment that is not memory.
    pub memory: Vec<LoadedFile>,
    /// Whether a subagent's window received it rather than the main thread's.
    /// A subagent loads memory into its own window, and the same file can
    /// enter both, so a total across them hides which window a load reached.
    pub sidechain: bool,
}

/// A memory file as it entered context.
#[derive(Debug, Clone)]
pub struct LoadedFile {
    pub path: PathBuf,
    pub chars: usize,
    /// Identity of the text, which tells two loads of one text from loads of
    /// two. Held in memory only: the hash is not stable across builds.
    pub fingerprint: u64,
    /// Whether the thread that loaded it had already loaded this text since
    /// its last compaction.
    pub reload: bool,
}

/// One hook run inside a Stop event.
#[derive(Debug, Clone)]
pub struct HookRun {
    pub command: String,
    pub duration_ms: u64,
}

/// One Stop event's hook accounting.
#[derive(Debug, Clone)]
pub struct StopSummary {
    pub citation: Citation,
    pub hooks: Vec<HookRun>,
    pub errors: usize,
    /// Whether these hooks kept the agent from stopping.
    pub prevented_continuation: bool,
}

#[derive(Debug, Clone)]
pub enum Record {
    User(UserTurn),
    Assistant(AssistantTurn),
    Attachment(Attachment),
    StopSummary(StopSummary),
    Compaction(Compaction),
}

impl Record {
    pub fn citation(&self) -> &Citation {
        match self {
            Self::User(u) => &u.citation,
            Self::Assistant(a) => &a.citation,
            Self::Attachment(a) => &a.citation,
            Self::StopSummary(s) => &s.citation,
            Self::Compaction(c) => &c.citation,
        }
    }
}

/// What the reader understood, and what it did not.
///
/// Published with every result. A report that cannot say what fraction of its
/// input it read is not evidence, and the failure this guards against is the
/// flattering one: a pass that opened nothing reports zero of everything and
/// looks calm doing it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Coverage {
    /// Transcripts under the configured roots. The corpus, not the window: a
    /// scoped run opens every one of them and answers about the few that
    /// match, which is what it costs and not what it measured.
    pub files_discovered: usize,
    pub files_read: usize,
    pub files_unreadable: usize,
    /// Of those, the ones a record in the window came from. The file count
    /// that belongs beside `records_total`.
    pub files_in_window: usize,
    pub records_total: usize,
    pub records_malformed: usize,
    /// Records the runtime carried in from the session this one was forked
    /// from. The work they describe happened there and is counted there, so a
    /// window that reads both files counts it once.
    ///
    /// Zero on a baseline whose `oracle_version` predates this counter, which
    /// is what that field is for.
    pub records_forked: usize,
    /// Records already counted from another of the same session's transcripts.
    /// Dispatching several subagents at once copies the state they start from
    /// into each of their files, and one event is counted once.
    pub records_duplicated: usize,
    /// Turns that reported what they spent without naming the message they
    /// belong to, so the charge could not be held against its message and was
    /// taken as new. A non-zero here says the shape moved and the token counts
    /// are a ceiling.
    pub turns_charged_without_a_message: usize,
    /// Record kinds present in the input that this module does not consume.
    /// A type with a sub-vocabulary is keyed `type:subtype`, so consuming one
    /// member still leaves the growth of its siblings visible.
    pub record_types_unconsumed: BTreeMap<String, usize>,
    /// User turns by [`Authorship`], keyed by its stable string.
    pub user_turns_by_authorship: BTreeMap<String, usize>,
    /// Runtime versions observed across the input.
    pub runtime_versions: BTreeSet<String>,
    /// Models observed across the input. A window whose model mix moved is a
    /// window whose token counts moved for a reason that is not the operator.
    pub models: BTreeSet<String>,
    /// Sessions the window drew from. The denominator for anything about how
    /// work was split up rather than how it was instructed.
    pub sessions: usize,
    /// Timestamp of the earliest record counted, and of the latest.
    ///
    /// The span the numbers describe, which is not the span the caller asked
    /// for: a window opened before the corpus starts, or closed after the last
    /// session, still reports what it actually saw.
    #[schemars(with = "Option<crate::export::TimestampSchema>")]
    pub observed_from: Option<Timestamp>,
    #[schemars(with = "Option<crate::export::TimestampSchema>")]
    pub observed_to: Option<Timestamp>,
}

impl Coverage {
    /// Share of turns the runtime attributed to a person that this module could
    /// also attribute to a prompt source.
    ///
    /// `None` when the runtime claimed no person anywhere in the input — a
    /// ratio over an empty population is not 100%, and reporting it as such is
    /// the flattering failure this type exists to prevent.
    pub fn authorship_ratio(&self) -> Option<f64> {
        let claimed: usize = Authorship::ALL
            .iter()
            .filter(|a| a.claims_a_person())
            .filter_map(|a| self.user_turns_by_authorship.get(a.as_str()))
            .sum();
        if claimed == 0 {
            return None;
        }
        let authored = self
            .user_turns_by_authorship
            .get(Authorship::Authored.as_str())
            .copied()
            .unwrap_or(0);
        Some(authored as f64 / claimed as f64)
    }

    fn observe_time(&mut self, t: Timestamp) {
        if self.observed_from.is_none_or(|from| t < from) {
            self.observed_from = Some(t);
        }
        if self.observed_to.is_none_or(|to| t > to) {
            self.observed_to = Some(t);
        }
    }

    fn count_authorship(&mut self, a: Authorship) {
        *self
            .user_turns_by_authorship
            .entry(a.as_str().to_string())
            .or_default() += 1;
    }

    fn count_unconsumed(&mut self, key: String) {
        *self.record_types_unconsumed.entry(key).or_default() += 1;
    }
}

#[derive(Deserialize)]
struct RawCompactMetadata {
    trigger: Option<String>,
    #[serde(rename = "preTokens")]
    pre_tokens: Option<u64>,
    #[serde(rename = "postTokens")]
    post_tokens: Option<u64>,
    #[serde(rename = "cumulativeDroppedTokens")]
    cumulative_dropped_tokens: Option<u64>,
    #[serde(rename = "durationMs")]
    duration_ms: Option<u64>,
}

#[derive(Deserialize)]
struct RawOrigin {
    kind: Option<String>,
}

#[derive(Deserialize)]
struct RawMessage {
    id: Option<String>,
    content: Option<serde_json::Value>,
    model: Option<String>,
    usage: Option<RawUsage>,
}

#[derive(Deserialize)]
struct RawUsage {
    input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

impl RawUsage {
    fn tokens(&self) -> TokenUse {
        TokenUse {
            input: self.input_tokens.unwrap_or_default(),
            cache_creation: self.cache_creation_input_tokens.unwrap_or_default(),
            cache_read: self.cache_read_input_tokens.unwrap_or_default(),
            output: self.output_tokens.unwrap_or_default(),
        }
    }
}

#[derive(Deserialize)]
struct RawHookInfo {
    command: Option<String>,
    #[serde(rename = "durationMs")]
    duration_ms: Option<u64>,
}

#[derive(Deserialize)]
struct RawRecord {
    #[serde(rename = "type")]
    kind: Option<String>,
    uuid: Option<String>,
    timestamp: Option<Timestamp>,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    version: Option<String>,
    origin: Option<RawOrigin>,
    #[serde(rename = "promptSource")]
    prompt_source: Option<String>,
    #[serde(rename = "promptId")]
    prompt_id: Option<String>,
    #[serde(rename = "isSidechain")]
    is_sidechain: Option<bool>,
    /// Set by the runtime on a record it replayed out of the session this one
    /// was forked from. Its contents name that session; its presence is what
    /// says the record is not this session's event.
    #[serde(rename = "forkedFrom")]
    forked_from: Option<serde_json::Value>,
    message: Option<RawMessage>,
    /// Polymorphic upstream: an object for most tools, a bare string for some.
    /// Modelled as an untyped value so a string never fails the whole record.
    #[serde(rename = "toolUseResult")]
    tool_use_result: Option<serde_json::Value>,
    #[serde(rename = "toolDenialKind")]
    tool_denial_kind: Option<String>,
    attachment: Option<serde_json::Value>,
    rendered: Option<serde_json::Value>,
    #[serde(rename = "isCompactSummary")]
    is_compact_summary: Option<bool>,
    subtype: Option<String>,
    #[serde(rename = "hookInfos")]
    hook_infos: Option<Vec<RawHookInfo>>,
    #[serde(rename = "hookErrors")]
    hook_errors: Option<Vec<serde_json::Value>>,
    #[serde(rename = "preventedContinuation")]
    prevented_continuation: Option<bool>,
    #[serde(rename = "interruptedMessageId")]
    interrupted_message_id: Option<String>,
    #[serde(rename = "compactMetadata")]
    compact_metadata: Option<RawCompactMetadata>,
    cwd: Option<PathBuf>,
}

/// Whether a result block reported the call it answers as an error.
fn errored(content: &serde_json::Value) -> bool {
    blocks_of(Some(content)).iter().any(|b| {
        b.get("type").and_then(serde_json::Value::as_str) == Some("tool_result")
            && b.get("is_error").and_then(serde_json::Value::as_bool) == Some(true)
    })
}

/// The commit a tool result reported, if it reported one.
fn commit_of(result: &serde_json::Value) -> Option<String> {
    Some(
        result
            .get("gitOperation")?
            .get("commit")?
            .get("sha")?
            .as_str()?
            .to_string(),
    )
}

/// The file a tool result reported editing.
///
/// `structuredPatch` is required alongside the path: a result naming a file it
/// only read carries no patch, and counting a read as an edit would put every
/// inspection into the rework figures.
fn edited_file_of(result: &serde_json::Value) -> Option<PathBuf> {
    result.get("structuredPatch")?;
    Some(PathBuf::from(result.get("filePath")?.as_str()?))
}

/// Text of a message whose content is text and nothing else.
///
/// A message carrying a tool result, an image or any other block is not a turn
/// the operator wrote, so it yields `None` rather than a partial join — a
/// partial join would put tool output into prompt statistics.
/// What a person wrote in this message, if they wrote anything.
///
/// The text blocks, joined; `None` when there are none. A tool result carries
/// `tool_result` blocks and no text, so it still yields nothing — which is the
/// separation this is for. Requiring every block to be text would have dropped
/// the whole turn over an attachment beside it.
fn text_of(content: &serde_json::Value) -> Option<String> {
    match content {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Array(blocks) => {
            let out: Vec<&str> = blocks.iter().filter_map(text_block).collect();
            (!out.is_empty()).then(|| out.join("\n"))
        }
        _ => None,
    }
}

/// The text of a block that is a text block.
fn text_block(block: &serde_json::Value) -> Option<&str> {
    match block.get("type").and_then(serde_json::Value::as_str) {
        Some("text") => block.get("text").and_then(serde_json::Value::as_str),
        _ => None,
    }
}

/// Whether a message carries text alongside its tool results and nothing else.
fn text_only(content: &serde_json::Value) -> bool {
    match content {
        serde_json::Value::String(_) => true,
        serde_json::Value::Array(blocks) => blocks.iter().all(|b| {
            matches!(
                b.get("type").and_then(serde_json::Value::as_str),
                Some("text" | "tool_result")
            )
        }),
        _ => false,
    }
}

/// A result block's size, and the tool whose call it answers.
fn tool_result(
    block: &serde_json::Value,
    calls: &HashMap<String, (String, serde_json::Value)>,
) -> ToolResult {
    let tool = block
        .get("tool_use_id")
        .and_then(serde_json::Value::as_str)
        .and_then(|id| calls.get(id))
        .map(|(tool, _)| tool.clone());
    let (chars, text_only) = match block.get("content") {
        Some(serde_json::Value::String(text)) => (text.chars().count(), true),
        Some(serde_json::Value::Array(parts)) => {
            parts.iter().fold((0, true), |(chars, text_only), part| {
                match text_block(part) {
                    Some(text) => (chars + text.chars().count(), text_only),
                    None => (chars, false),
                }
            })
        }
        _ => (0, false),
    };
    ToolResult {
        tool,
        chars,
        text_only,
    }
}

/// Characters of what a record says it rendered into context, or `None` where
/// `rendered` is in a shape this reader does not know. The shape it knows is a
/// list of `{content}` strings.
fn rendered_chars(rendered: &serde_json::Value) -> Option<usize> {
    rendered
        .as_array()?
        .iter()
        .map(|part| Some(part.get("content")?.as_str()?.chars().count()))
        .sum()
}

/// A memory file from its path and its content.
fn loaded_file(path: &str, text: &str) -> LoadedFile {
    let mut hasher = std::hash::DefaultHasher::new();
    text.hash(&mut hasher);
    LoadedFile {
        path: PathBuf::from(path),
        chars: text.chars().count(),
        fingerprint: hasher.finish(),
        reload: false,
    }
}

/// Each memory file an attachment carried, as its path and its text:
/// `Some(empty)` for an attachment that is not memory, `None` for a memory
/// attachment missing a file's path or content.
fn memory_texts<'a>(
    name: &str,
    attachment: &'a serde_json::Value,
) -> Option<Vec<(&'a str, &'a str)>> {
    let file = |path: Option<&'a serde_json::Value>, text: Option<&'a serde_json::Value>| {
        Some((path?.as_str()?, text?.as_str()?))
    };
    match name {
        NESTED_MEMORY_ATTACHMENT => Some(vec![file(
            attachment.get("path"),
            attachment.get("content").and_then(|c| c.get("content")),
        )?]),
        INSTRUCTIONS_ATTACHMENT => attachment
            .get("files")?
            .as_array()?
            .iter()
            .map(|entry| file(entry.get("path"), entry.get("content")))
            .collect(),
        _ => Some(Vec::new()),
    }
}

/// The memory files an attachment carried, as [`memory_texts`] reads them.
fn memory_files(name: &str, attachment: &serde_json::Value) -> Option<Vec<LoadedFile>> {
    Some(
        memory_texts(name, attachment)?
            .into_iter()
            .map(|(path, text)| loaded_file(path, text))
            .collect(),
    )
}

/// The tool calls a record's message carries, as `(id, name, input)`.
fn tool_calls(raw: &RawRecord) -> impl Iterator<Item = (&str, &str, &serde_json::Value)> {
    blocks_of(raw.message.as_ref().and_then(|m| m.content.as_ref()))
        .iter()
        .filter(|b| b.get("type").and_then(serde_json::Value::as_str) == Some("tool_use"))
        .filter_map(|b| {
            Some((
                b.get("id")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
                b.get("name")?.as_str()?,
                b.get("input").unwrap_or(&serde_json::Value::Null),
            ))
        })
}

/// The file a file tool's call names.
fn file_path_of(input: &serde_json::Value) -> Option<&str> {
    input.get(FILE_PATH_KEY)?.as_str()
}

/// What a record says entered its window, in record order.
fn entries(raw: &RawRecord) -> Vec<Entry<'_>> {
    match raw.kind.as_deref().and_then(ConsumedType::from_str) {
        Some(ConsumedType::Attachment) => {
            let Some(attachment) = raw.attachment.as_ref() else {
                return Vec::new();
            };
            let Some(name) = attachment.get("type").and_then(serde_json::Value::as_str) else {
                return Vec::new();
            };
            if name == HOOK_CONTEXT_ATTACHMENT {
                return blocks_of(attachment.get("content"))
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(Entry::Carried)
                    .collect();
            }
            memory_texts(name, attachment)
                .unwrap_or_default()
                .into_iter()
                .map(|(_, text)| Entry::Memory(text))
                .collect()
        }
        Some(ConsumedType::Assistant) => tool_calls(raw)
            .filter(|(id, tool, input)| {
                !id.is_empty()
                    && *tool == READ_TOOL
                    && file_path_of(input).is_some_and(|path| path.ends_with(INSTRUCTION_SUFFIX))
            })
            .map(|(id, _, _)| Entry::Asked(id))
            .collect(),
        Some(ConsumedType::User) => {
            blocks_of(raw.message.as_ref().and_then(|m| m.content.as_ref()))
                .iter()
                .filter(|block| {
                    block.get("type").and_then(serde_json::Value::as_str) == Some("tool_result")
                })
                .flat_map(|block| {
                    let texts = match block.get("content") {
                        Some(serde_json::Value::String(text)) => vec![text.as_str()],
                        parts => blocks_of(parts).iter().filter_map(text_block).collect(),
                    };
                    let returned = block
                        .get("tool_use_id")
                        .and_then(serde_json::Value::as_str)
                        .zip(texts.first().copied())
                        .map(|(call, text)| Entry::Returned(call, text));
                    texts
                        .into_iter()
                        .filter(|text| text.contains(PAGE_HEADING))
                        .map(Entry::Carried)
                        .chain(returned)
                        .collect::<Vec<_>>()
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Whether a record marks where its window was compacted. The subtype says
/// so; the metadata only carries its figures.
fn is_compaction(raw: &RawRecord) -> bool {
    raw.kind.as_deref().and_then(ConsumedType::from_str) == Some(ConsumedType::System)
        && raw.subtype.as_deref() == Some(COMPACT_BOUNDARY_SUBTYPE)
}

/// Every line [`entries`] or [`is_compaction`] can read anything from spells
/// one of these as a JSON string, holds [`PAGE_HEADING`] or names a call whose
/// result is awaited ([`EnteredContext::awaits`]), so any other is skipped
/// unparsed.
/// An optimization only: a runtime that escaped a character inside one would
/// make its records read as absent, the direction a reader of what entered
/// can afford.
static ENTRY_LINE: LazyLock<regex::Regex> = LazyLock::new(|| {
    let needles = [
        NESTED_MEMORY_ATTACHMENT,
        INSTRUCTIONS_ATTACHMENT,
        HOOK_CONTEXT_ATTACHMENT,
        READ_TOOL,
        COMPACT_BOUNDARY_SUBTYPE,
    ]
    .map(|needle| regex::escape(&format!("\"{needle}\"")));
    regex::Regex::new(&format!(
        "{}|{}",
        needles.join("|"),
        regex::escape(PAGE_HEADING)
    ))
    .expect("an alternation of literals")
});

/// What a transcript says of the window it ends in.
#[derive(Debug, Default)]
pub struct LastWindow {
    /// Everything recorded since the last compaction.
    pub entered: EnteredContext,
    /// The ids of the calls asked about that are over.
    pub over: HashSet<String>,
}

/// A tool call that was running when its transcript was `at` bytes long.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningCall {
    pub id: String,
    pub at: u64,
}

/// Whether a running call is over, read off the records after it.
///
/// Its result says so. A call that was stopped never gets one, and the thread
/// going on says so instead: a turn given to it, a compaction, or a second
/// message, since at most one of the messages recorded after the call is the
/// one that made it.
struct Outcome<'a> {
    call: &'a RunningCall,
    message: Option<String>,
    over: bool,
}

impl Outcome<'_> {
    fn observe(&mut self, raw: &RawRecord) {
        let message = raw.message.as_ref();
        let content = message.and_then(|m| m.content.as_ref());
        self.over |= match raw.kind.as_deref().and_then(ConsumedType::from_str) {
            Some(ConsumedType::User) => {
                tool_use_id_of(content).is_none_or(|returned| returned == self.call.id)
            }
            Some(ConsumedType::Assistant) => match message.and_then(|m| m.id.as_ref()) {
                Some(id) => self.message.get_or_insert_with(|| id.clone()) != id,
                None => false,
            },
            _ => is_compaction(raw),
        };
    }
}

/// The window the transcript at `path` ends in, and which of `running` are
/// over. `guard deliver` reads a subagent's transcript with it on every file
/// the subagent opens, which is why a line that cannot answer either is not
/// parsed.
pub fn last_window(path: &Path, running: &[RunningCall]) -> std::io::Result<LastWindow> {
    use std::io::BufRead;

    let mut reader = std::io::BufReader::new(std::fs::File::open(path)?);
    let mut entered = EnteredContext::default();
    let mut outcomes: Vec<Outcome> = running
        .iter()
        .map(|call| Outcome {
            call,
            message: None,
            over: false,
        })
        .collect();
    let mut line = String::new();
    let mut at = 0;
    loop {
        line.clear();
        let start = at;
        at += reader.read_line(&mut line)? as u64;
        if at == start {
            let over = outcomes.iter().filter(|outcome| outcome.over);
            return Ok(LastWindow {
                entered,
                over: over.map(|outcome| outcome.call.id.clone()).collect(),
            });
        }
        let mut after = outcomes
            .iter_mut()
            .filter(|outcome| !outcome.over && outcome.call.at <= start)
            .peekable();
        if after.peek().is_none() && !ENTRY_LINE.is_match(&line) && !entered.awaits(&line) {
            continue;
        }
        let Ok(raw) = serde_json::from_str::<RawRecord>(&line) else {
            continue;
        };
        after.for_each(|outcome| outcome.observe(&raw));
        if is_compaction(&raw) {
            entered = EnteredContext::default();
        }
        for entry in entries(&raw) {
            entered.take(entry);
        }
    }
}

fn blocks_of(content: Option<&serde_json::Value>) -> &[serde_json::Value] {
    content
        .and_then(serde_json::Value::as_array)
        .map_or(&[], |v| v)
}

/// `tool_use_id` of the first tool result in a message.
fn tool_use_id_of(content: Option<&serde_json::Value>) -> Option<&str> {
    blocks_of(content)
        .iter()
        .find(|b| b.get("type").and_then(serde_json::Value::as_str) == Some("tool_result"))?
        .get("tool_use_id")?
        .as_str()
}

fn classify(raw: &RawRecord) -> Authorship {
    if raw.is_sidechain.unwrap_or(false) {
        return Authorship::Sidechain;
    }
    let Some(kind) = raw.origin.as_ref().and_then(|o| o.kind.as_deref()) else {
        return Authorship::Unclaimed;
    };
    if kind != "human" {
        return Authorship::Attributed;
    }
    match raw.prompt_source.as_deref() {
        Some(s) if AUTHORED_PROMPT_SOURCES.contains(&s) => Authorship::Authored,
        _ => Authorship::SourceUnrecognised,
    }
}

/// Which records of a transcript are in the window.
///
/// Every filter here is applied per record rather than per file, because a
/// file is not the unit any of them names: `since` cuts inside a transcript
/// that spans the boundary, a worktree puts records of two projects in one
/// file, and a subagent's transcript is a separate file carrying its parent's
/// session. That last one is why `session` reads the record's own id — the
/// subagent's work comes with the parent it belongs to, and no filename rule
/// would find it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Window<'a> {
    pub since: Option<Timestamp>,
    pub project: Option<&'a Path>,
    pub session: Option<&'a str>,
}

/// What a transcript's thread holds, taken from every record in the file before
/// any is filtered.
///
/// A transcript is one thread: every record in a subagent file is marked
/// sidechain, and none in a main file. Its context carries records a window
/// leaves out — those before `since`, outside `project`, the conversation a
/// fork replays — and records this reader cannot emit, so each record is taken
/// in once, in file order, and what is read off the thread does not depend on
/// which window asked.
#[derive(Default)]
struct Thread {
    /// Each tool call by id. A call always precedes its result inside one
    /// transcript, so a single forward pass resolves every result to its tool.
    calls: HashMap<String, (String, serde_json::Value)>,
    /// Memory texts loaded since the last compaction.
    held: HashSet<u64>,
    /// What has entered the current window. Shared with every edit call that
    /// read it, and copied only when a later record adds to it.
    entered: Arc<EnteredContext>,
    /// Compactions so far: which window of the transcript is current.
    window: usize,
    /// Whether the agent produced anything since the last turn a person was
    /// behind.
    spoke: bool,
}

/// What the thread held when a record arrived.
struct Arrival {
    /// Whether the agent had produced anything since the last turn a person
    /// was behind.
    spoke: bool,
    /// The memory files an attachment carried, each marked with whether the
    /// thread already held its text. `None` for a record that is not an
    /// attachment carrying a type, and for a memory attachment missing a file's
    /// path or content.
    memory: Option<Vec<LoadedFile>>,
    /// The files the record's edit calls named, each with what the window held
    /// before the record — a `Read` in the same record had not returned when
    /// the edit was written.
    edits: Vec<EditCall>,
}

impl Thread {
    /// Take in one record and say what the thread held when it arrived.
    fn take(&mut self, raw: &RawRecord) -> Arrival {
        let spoke = self.spoke;
        let mut memory = None;
        let edits = tool_calls(raw)
            .filter(|(_, tool, _)| EDIT_TOOLS.contains(tool))
            .filter_map(|(_, _, input)| file_path_of(input))
            .map(|path| EditCall {
                path: PathBuf::from(path),
                cwd: raw.cwd.clone(),
                window: self.window,
                held: Arc::clone(&self.entered),
            })
            .collect();
        for entry in entries(raw) {
            if self.entered.wants(&entry) {
                Arc::make_mut(&mut self.entered).take(entry);
            }
        }
        match raw.kind.as_deref().and_then(ConsumedType::from_str) {
            // Only a turn the runtime attributed to a person closes the
            // interval. A tool result is also a `user` record, and letting one
            // reset this would report the operator as having spoken when the
            // protocol did.
            Some(ConsumedType::User) => {
                if classify(raw).claims_a_person() {
                    self.spoke = false;
                }
            }
            Some(ConsumedType::Assistant) => {
                let content = raw.message.as_ref().and_then(|m| m.content.as_ref());
                for block in blocks_of(content) {
                    self.note_call(block);
                }
                self.spoke = true;
            }
            Some(ConsumedType::Attachment) => {
                memory = raw
                    .attachment
                    .as_ref()
                    .and_then(|a| memory_files(a.get("type")?.as_str()?, a));
                if let Some(files) = &mut memory {
                    self.hold(files);
                }
            }
            Some(ConsumedType::System) if is_compaction(raw) => {
                self.held.clear();
                self.entered = Arc::default();
                self.window += 1;
            }
            Some(ConsumedType::System) | None => {}
        }
        Arrival {
            spoke,
            memory,
            edits,
        }
    }

    /// Keep a tool call so the result that answers it can name its tool.
    fn note_call(&mut self, block: &serde_json::Value) {
        if block.get("type").and_then(serde_json::Value::as_str) != Some("tool_use") {
            return;
        }
        let id = block.get("id").and_then(serde_json::Value::as_str);
        let tool = block.get("name").and_then(serde_json::Value::as_str);
        if let (Some(id), Some(tool)) = (id, tool) {
            let input = block
                .get("input")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            self.calls.insert(id.to_string(), (tool.to_string(), input));
        }
    }

    /// Mark each file whose text the thread already holds, and hold them all.
    fn hold(&mut self, memory: &mut [LoadedFile]) {
        for file in memory {
            file.reload = !self.held.insert(file.fingerprint);
        }
    }
}

/// Read one transcript, appending what it understood into `coverage`.
///
/// A malformed line, a record without the identity a citation needs, and a
/// record kind this module does not consume are each counted rather than
/// raised: the file is still readable and the rest of it still counts. Only an
/// unreadable file is the caller's problem, and that is signalled by the `Err`.
pub fn read_transcript(
    path: &Path,
    window: Window<'_>,
    coverage: &mut Coverage,
) -> std::io::Result<Vec<Record>> {
    use std::io::BufRead;

    let file = std::fs::File::open(path)?;
    let reader = std::io::BufReader::new(file);
    let mut out = Vec::new();
    let mut thread = Thread::default();
    // Which record currently carries each assistant message's spend. The
    // runtime writes one record per content block and repeats the message's
    // usage on every one, so the charge belongs to the message and is held by
    // exactly one of its records.
    let mut charged: HashMap<String, usize> = HashMap::new();

    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(raw) = serde_json::from_str::<RawRecord>(&line) else {
            coverage.records_total += 1;
            coverage.records_malformed += 1;
            continue;
        };
        let arrival = thread.take(&raw);
        // Coverage counts the window, not the file: the ratio it publishes is
        // the one `require_coverage` gates on. A record too damaged to carry a
        // timestamp cannot be placed in time and is counted here rather than
        // dropped, which overstates the damage in the window and never hides it.
        if window
            .since
            .is_some_and(|s| raw.timestamp.is_some_and(|t| t < s))
        {
            continue;
        }
        // A worktree runs under a directory below the project it belongs to,
        // so containment rather than equality is what places a record. Every
        // record type this module consumes carries `cwd`; one that does not is
        // outside a project window rather than in every one.
        if let Some(project) = window.project {
            match &raw.cwd {
                Some(cwd) if cwd.starts_with(project) => {}
                _ => continue,
            }
        }
        if let Some(session) = window.session {
            match &raw.session_id {
                Some(id) if id == session => {}
                _ => continue,
            }
        }
        coverage.records_total += 1;
        // A fork's transcript replays the conversation it was forked from so
        // the session stands alone. Those records are the earlier session's
        // events, carrying its uuids and its timestamps, and counting them
        // again here would report one instruction as two.
        if raw.forked_from.is_some() {
            coverage.records_forked += 1;
            continue;
        }
        if let Some(t) = raw.timestamp {
            coverage.observe_time(t);
        }
        if let Some(v) = &raw.version {
            coverage.runtime_versions.insert(v.clone());
        }
        let Some(kind) = raw.kind.as_deref() else {
            coverage.records_malformed += 1;
            continue;
        };
        let Some(consumed) = ConsumedType::from_str(kind) else {
            coverage.count_unconsumed(kind.to_string());
            continue;
        };
        let (Some(uuid), Some(timestamp), Some(session)) =
            (&raw.uuid, raw.timestamp, &raw.session_id)
        else {
            coverage.records_malformed += 1;
            continue;
        };
        let citation = Citation {
            session: session.clone(),
            file: path.to_path_buf(),
            uuid: uuid.clone(),
            timestamp,
        };
        let content = raw.message.as_ref().and_then(|m| m.content.as_ref());

        match consumed {
            ConsumedType::User => {
                let authorship = classify(&raw);
                let text = content.and_then(text_of);
                // A tool result is a `user` record carrying no turn. Counting
                // one as a turn the runtime declined to attribute describes the
                // protocol rather than the operator.
                if text.is_some() {
                    coverage.count_authorship(authorship);
                }
                let result = raw.tool_use_result.as_ref();
                let denial = raw.tool_denial_kind.as_ref().map(|k| {
                    let call = tool_use_id_of(content).and_then(|id| thread.calls.get(id));
                    Denial {
                        kind: k.clone(),
                        tool: call.map(|(tool, _)| tool.clone()),
                        input: call.map(|(_, input)| input.clone()),
                    }
                });
                let failed_tool = (raw.tool_denial_kind.is_none() && content.is_some_and(errored))
                    .then(|| {
                        tool_use_id_of(content)
                            .and_then(|id| thread.calls.get(id))
                            .map(|(tool, _)| tool.clone())
                    })
                    .flatten();
                let results = blocks_of(content)
                    .iter()
                    .filter(|b| {
                        b.get("type").and_then(serde_json::Value::as_str) == Some("tool_result")
                    })
                    .map(|b| tool_result(b, &thread.calls))
                    .collect();
                out.push(Record::User(UserTurn {
                    citation,
                    authorship,
                    text,
                    text_only: content.is_some_and(text_only),
                    results,
                    compact_summary: raw.is_compact_summary.unwrap_or(false),
                    queued: raw.prompt_source.as_deref() == Some(QUEUED_PROMPT_SOURCE),
                    follows_agent_output: arrival.spoke,
                    interrupted: raw.interrupted_message_id.is_some(),
                    commit: result.and_then(commit_of),
                    edited_file: result.and_then(edited_file_of),
                    denial,
                    failed_tool,
                    prompt_id: raw.prompt_id.clone(),
                }));
            }
            ConsumedType::Assistant => {
                let mut actions = Vec::new();
                let mut chars = 0;
                let mut thinking = 0;
                for block in blocks_of(content) {
                    match block.get("type").and_then(serde_json::Value::as_str) {
                        Some("tool_use") => {}
                        // `redacted_thinking` is the API's other thinking
                        // block.
                        Some("thinking" | "redacted_thinking") => {
                            thinking += 1;
                            continue;
                        }
                        _ => {
                            chars += text_block(block).map_or(0, |t| t.chars().count());
                            continue;
                        }
                    }
                    let Some(tool) = block.get("name").and_then(serde_json::Value::as_str) else {
                        continue;
                    };
                    let input = block
                        .get("input")
                        .cloned()
                        .unwrap_or(serde_json::Value::Null);
                    actions.push(ToolAction {
                        tool: tool.to_string(),
                        asset: asset_of(tool, &input),
                        input_chars: input.to_string().chars().count(),
                    });
                }
                let message = raw.message.as_ref();
                let model = message.and_then(|m| m.model.clone());
                if let Some(model) = &model {
                    coverage.models.insert(model.clone());
                }
                let tokens = message
                    .and_then(|m| m.usage.as_ref())
                    .map(RawUsage::tokens)
                    .unwrap_or_default();
                let spent = message.and_then(|m| m.usage.as_ref()).is_some();
                let named = message.and_then(|m| m.id.clone());
                out.push(Record::Assistant(AssistantTurn {
                    citation,
                    actions,
                    tokens,
                    message: named,
                    model,
                    sidechain: raw.is_sidechain.unwrap_or(false),
                    chars,
                    thinking,
                    edits: arrival.edits,
                }));
                // The latest record of a message holds it, and the two counts
                // reach it differently. `usage` is the message's running total
                // repeated on every record, so the last one is already the
                // settled figure and the earlier one is cleared. Prose is not
                // repeated — a text block and the tool call after it are
                // separate records — so the earlier record's characters move
                // forward instead, and clearing them there would lose the
                // whole message's text whenever a tool call closed it.
                match message.and_then(|m| m.id.as_deref()) {
                    Some(id) => {
                        if let Some(previous) = charged.insert(id.to_string(), out.len() - 1) {
                            let carried = match &mut out[previous] {
                                Record::Assistant(turn) => {
                                    turn.tokens = TokenUse::default();
                                    std::mem::take(&mut turn.chars)
                                }
                                _ => 0,
                            };
                            if let Some(Record::Assistant(turn)) = out.last_mut() {
                                turn.chars += carried;
                            }
                        }
                    }
                    // Charging it is the only answer left — dropping it would
                    // undercount — and a charge nothing can be held against is
                    // the shape that made this counter necessary, so it is
                    // reported rather than assumed away.
                    None if spent => coverage.turns_charged_without_a_message += 1,
                    None => {}
                }
            }
            ConsumedType::Attachment => {
                let Some(attachment) = raw.attachment.as_ref() else {
                    coverage.records_malformed += 1;
                    continue;
                };
                let Some(name) = attachment.get("type").and_then(serde_json::Value::as_str) else {
                    coverage.records_malformed += 1;
                    continue;
                };
                let rendered = match raw.rendered.as_ref().map(rendered_chars) {
                    None => None,
                    Some(Some(chars)) => Some(chars),
                    Some(None) => {
                        coverage.records_malformed += 1;
                        continue;
                    }
                };
                let Some(memory) = arrival.memory else {
                    coverage.records_malformed += 1;
                    continue;
                };
                out.push(Record::Attachment(Attachment {
                    citation,
                    kind: name.to_string(),
                    rendered,
                    memory,
                    sidechain: raw.is_sidechain.unwrap_or(false),
                }));
            }
            ConsumedType::System => {
                let subtype = raw.subtype.as_deref().unwrap_or_default();
                if subtype == COMPACT_BOUNDARY_SUBTYPE {
                    let Some(meta) = raw.compact_metadata else {
                        coverage.records_malformed += 1;
                        continue;
                    };
                    out.push(Record::Compaction(Compaction {
                        citation,
                        trigger: meta.trigger.unwrap_or_default(),
                        pre_tokens: meta.pre_tokens.unwrap_or_default(),
                        post_tokens: meta.post_tokens.unwrap_or_default(),
                        cumulative_dropped_tokens: meta
                            .cumulative_dropped_tokens
                            .unwrap_or_default(),
                        duration_ms: meta.duration_ms.unwrap_or_default(),
                        // Both are filled once the whole session is read: the
                        // request that resumed is written after this record,
                        // and so is the command that caused it. See
                        // `session::attach_instructions`.
                        resumed_tokens: None,
                        instruction_chars: None,
                        instruction: None,
                        sidechain: raw.is_sidechain.unwrap_or(false),
                    }));
                    continue;
                }
                if subtype != STOP_SUMMARY_SUBTYPE {
                    coverage.count_unconsumed(format!("{kind}:{subtype}"));
                    continue;
                }
                let hooks = raw
                    .hook_infos
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|h| {
                        Some(HookRun {
                            command: h.command?,
                            duration_ms: h.duration_ms.unwrap_or(0),
                        })
                    })
                    .collect();
                out.push(Record::StopSummary(StopSummary {
                    citation,
                    hooks,
                    errors: raw.hook_errors.map(|e| e.len()).unwrap_or(0),
                    prevented_continuation: raw.prevented_continuation.unwrap_or(false),
                }));
            }
        }
    }
    coverage.files_read += 1;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(json: &str) -> (Vec<Record>, Coverage) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.jsonl");
        std::fs::write(&path, json).unwrap();
        let mut cov = Coverage::default();
        let recs = read_transcript(&path, Window::default(), &mut cov).unwrap();
        (recs, cov)
    }

    const BASE: &str =
        r#""uuid":"u1","timestamp":"2026-08-26T00:00:00Z","sessionId":"s1","version":"2.1.246""#;

    #[test]
    fn typed_human_turn_is_authored() {
        let (recs, cov) = rec(&format!(
            r#"{{"type":"user",{BASE},"origin":{{"kind":"human"}},"promptSource":"typed","message":{{"content":"hi"}}}}"#
        ));
        assert_eq!(recs.len(), 1);
        match &recs[0] {
            Record::User(u) => {
                assert_eq!(u.authorship, Authorship::Authored);
                assert_eq!(u.text.as_deref(), Some("hi"));
            }
            _ => panic!("expected a user turn"),
        }
        assert_eq!(cov.authorship_ratio(), Some(1.0));
    }

    #[test]
    fn unknown_prompt_source_never_counts_as_authored() {
        let (_, cov) = rec(&format!(
            r#"{{"type":"user",{BASE},"origin":{{"kind":"human"}},"promptSource":"a-source-shipped-tomorrow","message":{{"content":"hi"}}}}"#
        ));
        assert_eq!(
            cov.user_turns_by_authorship
                .get(Authorship::SourceUnrecognised.as_str()),
            Some(&1)
        );
        assert_eq!(cov.authorship_ratio(), Some(0.0));
    }

    #[test]
    fn absent_origin_is_unclaimed_and_outside_the_ratio() {
        let (_, cov) = rec(&format!(
            r#"{{"type":"user",{BASE},"message":{{"content":"[Request interrupted by user]"}}}}"#
        ));
        assert_eq!(
            cov.user_turns_by_authorship
                .get(Authorship::Unclaimed.as_str()),
            Some(&1)
        );
        assert_eq!(cov.authorship_ratio(), None);
    }

    #[test]
    fn tool_result_content_yields_no_turn_text() {
        let (recs, _) = rec(&format!(
            r#"{{"type":"user",{BASE},"origin":{{"kind":"human"}},"promptSource":"typed","message":{{"content":[{{"type":"tool_result","content":"out"}}]}}}}"#
        ));
        match &recs[0] {
            Record::User(u) => assert!(u.text.is_none()),
            _ => panic!("expected a user turn"),
        }
    }

    #[test]
    fn a_user_record_carries_the_prompt_it_was_made_under() {
        let (recs, _) = rec(&format!(
            r#"{{"type":"user",{BASE},"promptId":"p1","message":{{"content":[{{"type":"tool_result","content":"out"}}]}}}}"#
        ));
        match &recs[0] {
            Record::User(u) => assert_eq!(u.prompt_id.as_deref(), Some("p1")),
            _ => panic!("expected a user turn"),
        }
    }

    #[test]
    fn unconsumed_record_type_is_counted_by_name_not_dropped() {
        let (recs, cov) = rec(
            r#"{"type":"artifact-comment-monitor","uuid":"u","timestamp":"2026-08-26T00:00:00Z","sessionId":"s"}"#,
        );
        assert!(recs.is_empty());
        assert_eq!(
            cov.record_types_unconsumed.get("artifact-comment-monitor"),
            Some(&1)
        );
        assert_eq!(cov.records_malformed, 0);
    }

    #[test]
    fn an_unconsumed_subtype_is_counted_under_its_qualified_name() {
        let (recs, cov) = rec(&format!(
            r#"{{"type":"system",{BASE},"subtype":"local_command"}}"#
        ));
        assert!(recs.is_empty());
        assert_eq!(
            cov.record_types_unconsumed.get("system:local_command"),
            Some(&1)
        );
    }

    #[test]
    fn an_attachment_of_any_type_is_read_with_what_it_rendered() {
        let (recs, cov) = rec(&format!(
            "{}\n{}",
            format_args!(
                r#"{{"type":"attachment",{BASE},"rendered":[{{"content":"ab"}},{{"content":"cde"}}],"attachment":{{"type":"shipped_tomorrow"}}}}"#
            ),
            format_args!(
                r#"{{"type":"attachment","uuid":"u2","timestamp":"2026-08-26T00:00:01Z","sessionId":"s1","attachment":{{"type":"hook_success"}}}}"#
            )
        ));
        let read: Vec<(&str, Option<usize>)> = recs
            .iter()
            .map(|r| match r {
                Record::Attachment(a) => (a.kind.as_str(), a.rendered),
                _ => panic!("expected an attachment"),
            })
            .collect();
        assert_eq!(
            read,
            [("shipped_tomorrow", Some(5)), ("hook_success", None)],
            "an absent `rendered` is an unrecorded size, not a size of zero"
        );
        assert!(cov.record_types_unconsumed.is_empty());
    }

    #[test]
    fn a_rendered_shape_this_reader_does_not_know_is_malformed_not_zero() {
        let (recs, cov) = rec(&format!(
            r#"{{"type":"attachment",{BASE},"rendered":"flat text","attachment":{{"type":"file"}}}}"#
        ));
        assert!(recs.is_empty());
        assert_eq!(cov.records_malformed, 1);
    }

    #[test]
    fn every_record_read_lands_in_exactly_one_bucket() {
        // One of each way a line can end: kept, unreadable, a type this module
        // does not consume, a consumed type missing what places it in time, and
        // a copy the runtime replayed out of another session.
        let (kept, cov) = rec(&format!(
            "{}\n{}\n{}\n{}\n{}",
            format_args!(
                r#"{{"type":"user",{BASE},"origin":{{"kind":"human"}},"promptSource":"typed","message":{{"content":"hi"}}}}"#
            ),
            "not json",
            format_args!(r#"{{"type":"artifact-comment-monitor",{BASE}}}"#),
            r#"{"type":"user","uuid":"u2","sessionId":"s","message":{"content":"no timestamp"}}"#,
            format_args!(
                r#"{{"type":"user",{BASE},"forkedFrom":{{"sessionId":"earlier"}},"origin":{{"kind":"human"}},"promptSource":"typed","message":{{"content":"replayed"}}}}"#
            ),
        ));

        let accounted = kept.len()
            + cov.records_malformed
            + cov.records_forked
            + cov.record_types_unconsumed.values().sum::<usize>();
        assert_eq!(
            accounted, cov.records_total,
            "a record read and neither kept nor counted has gone missing"
        );
        assert_eq!(
            (kept.len(), cov.records_forked, cov.records_malformed),
            (1, 1, 2)
        );
    }

    #[test]
    fn malformed_line_does_not_abort_the_file() {
        let (recs, cov) = rec(&format!(
            "not json\n{{\"type\":\"user\",{BASE},\"origin\":{{\"kind\":\"human\"}},\"promptSource\":\"typed\",\"message\":{{\"content\":\"hi\"}}}}\n"
        ));
        assert_eq!(recs.len(), 1);
        assert_eq!(cov.records_malformed, 1);
        assert_eq!(cov.records_total, 2);
    }

    #[test]
    fn a_denial_resolves_to_the_tool_it_answered_without_reading_the_message() {
        let (recs, _) = rec(&format!(
            "{}\n{}",
            format_args!(
                r#"{{"type":"assistant",{BASE},"message":{{"content":[{{"type":"tool_use","id":"t1","name":"Bash","input":{{"command":"rm -rf /"}}}}]}}}}"#
            ),
            format_args!(
                r#"{{"type":"user","uuid":"u2","timestamp":"2026-08-26T00:00:01Z","sessionId":"s1","toolDenialKind":"permission-rule","message":{{"content":[{{"type":"tool_result","tool_use_id":"t1","content":"Permission to use Bash with command rm -rf / has been denied."}}]}}}}"#
            )
        ));
        match &recs[1] {
            Record::User(u) => {
                let d = u.denial.as_ref().expect("denial");
                assert_eq!(d.kind, "permission-rule");
                assert_eq!(d.tool.as_deref(), Some("Bash"));
            }
            _ => panic!("expected a user turn"),
        }
    }

    #[test]
    fn a_denial_whose_call_is_not_in_this_transcript_names_no_tool() {
        let (recs, _) = rec(
            r#"{"type":"user","uuid":"u2","timestamp":"2026-08-26T00:00:01Z","sessionId":"s1","toolDenialKind":"user-rejected","message":{"content":[{"type":"tool_result","tool_use_id":"elsewhere","content":"no"}]}}"#,
        );
        match &recs[0] {
            Record::User(u) => assert!(u.denial.as_ref().unwrap().tool.is_none()),
            _ => panic!("expected a user turn"),
        }
    }

    #[test]
    fn a_rule_load_carries_its_path_and_the_characters_it_cost() {
        let (recs, _) = rec(&format!(
            r#"{{"type":"attachment",{BASE},"attachment":{{"type":"nested_memory","path":"/repo/.claude/rules/testing.md","content":{{"content":"abcde"}}}}}}"#
        ));
        match &recs[0] {
            Record::Attachment(a) => {
                assert_eq!(a.memory.len(), 1);
                assert_eq!(
                    a.memory[0].path,
                    PathBuf::from("/repo/.claude/rules/testing.md")
                );
                assert_eq!(a.memory[0].chars, 5);
                assert!(!a.sidechain);
            }
            _ => panic!("expected an attachment"),
        }
    }

    #[test]
    fn a_rule_load_taken_by_a_subagent_says_so() {
        let (recs, _) = rec(&format!(
            r#"{{"type":"attachment",{BASE},"isSidechain":true,"attachment":{{"type":"nested_memory","path":"/repo/.claude/rules/testing.md","content":{{"content":"abcde"}}}}}}"#
        ));
        match &recs[0] {
            Record::Attachment(a) => assert!(a.sidechain),
            _ => panic!("expected an attachment"),
        }
    }

    #[test]
    fn an_instructions_attachment_carries_every_file_it_gave_the_window() {
        let (recs, _) = rec(&format!(
            r#"{{"type":"attachment",{BASE},"attachment":{{"type":"instructions","files":[{{"path":"/home/me/.claude/CLAUDE.md","content":"ab","type":"User"}},{{"path":"/repo/.claude/rules/constitution.md","content":"cdefg","type":"Project"}}]}}}}"#
        ));
        match &recs[0] {
            Record::Attachment(a) => {
                let files: Vec<(&str, usize)> = a
                    .memory
                    .iter()
                    .map(|f| (f.path.to_str().unwrap(), f.chars))
                    .collect();
                assert_eq!(
                    files,
                    [
                        ("/home/me/.claude/CLAUDE.md", 2),
                        ("/repo/.claude/rules/constitution.md", 5)
                    ]
                );
            }
            _ => panic!("expected an attachment"),
        }
    }

    #[test]
    fn an_instructions_file_without_its_content_makes_the_record_malformed() {
        let (recs, cov) = rec(&format!(
            r#"{{"type":"attachment",{BASE},"attachment":{{"type":"instructions","files":[{{"path":"/repo/CLAUDE.md","content":"ab"}},{{"path":"/repo/.claude/rules/x.md"}}]}}}}"#
        ));
        assert!(recs.is_empty());
        assert_eq!(cov.records_malformed, 1);
    }

    #[test]
    fn a_text_the_thread_already_holds_is_a_reload_until_a_compaction_clears_it() {
        let load = |uuid: &str, second: u32, path: &str, text: &str| {
            format!(
                r#"{{"type":"attachment","uuid":"{uuid}","timestamp":"2026-08-26T00:00:{second:02}Z","sessionId":"s1","attachment":{{"type":"nested_memory","path":"{path}","content":{{"content":"{text}"}}}}}}"#
            )
        };
        let (recs, _) = rec(&[
            load("m1", 1, "/repo/CLAUDE.md", "same"),
            load("m2", 2, "/repo/.claude/worktrees/w/CLAUDE.md", "same"),
            load("m3", 3, "/repo/pkg/CLAUDE.md", "other"),
            r#"{"type":"system","uuid":"k1","timestamp":"2026-08-26T00:00:04Z","sessionId":"s1","subtype":"compact_boundary","compactMetadata":{"trigger":"auto","preTokens":9,"postTokens":1}}"#.to_string(),
            load("m4", 5, "/repo/CLAUDE.md", "same"),
        ]
        .join("\n"));
        let reloads: Vec<bool> = recs
            .iter()
            .filter_map(|r| match r {
                Record::Attachment(a) => Some(a.memory[0].reload),
                _ => None,
            })
            .collect();
        assert_eq!(reloads, [false, true, false, false]);
    }

    #[test]
    fn an_attachment_without_its_body_or_its_type_is_malformed() {
        let (recs, cov) = rec(&format!(
            "{}\n{}",
            format_args!(r#"{{"type":"attachment",{BASE}}}"#),
            format_args!(
                r#"{{"type":"attachment","uuid":"u2","timestamp":"2026-08-26T00:00:01Z","sessionId":"s1","attachment":{{"path":"/repo/CLAUDE.md"}}}}"#
            )
        ));
        assert!(recs.is_empty());
        assert_eq!(cov.records_malformed, 2);
    }

    #[test]
    fn a_turn_carrying_an_image_beside_its_text_is_not_sized_by_its_text() {
        let (recs, _) = rec(&format!(
            "{}\n{}",
            format_args!(
                r#"{{"type":"user",{BASE},"origin":{{"kind":"human"}},"promptSource":"typed","message":{{"content":[{{"type":"image","source":{{}}}},{{"type":"text","text":"look"}}]}}}}"#
            ),
            format_args!(
                r#"{{"type":"user","uuid":"u2","timestamp":"2026-08-26T00:00:01Z","sessionId":"s1","origin":{{"kind":"human"}},"promptSource":"typed","message":{{"content":[{{"type":"text","text":"read"}},{{"type":"tool_result","tool_use_id":"t","content":"x"}}]}}}}"#
            )
        ));
        let sized: Vec<bool> = recs
            .iter()
            .map(|r| match r {
                Record::User(u) => u.text_only,
                _ => panic!("expected a user turn"),
            })
            .collect();
        assert_eq!(sized, [false, true]);
    }

    #[test]
    fn a_boundary_missing_its_figures_still_ends_what_the_thread_held_whatever_the_window() {
        let lines = [
            r#"{"type":"attachment","uuid":"m1","timestamp":"2026-08-26T00:00:01Z","sessionId":"s1","attachment":{"type":"nested_memory","path":"/repo/CLAUDE.md","content":{"content":"same"}}}"#,
            r#"{"type":"system","uuid":"k1","timestamp":"2026-08-26T00:00:02Z","sessionId":"s1","subtype":"compact_boundary"}"#,
            r#"{"type":"attachment","uuid":"m2","timestamp":"2026-08-26T00:00:03Z","sessionId":"s1","attachment":{"type":"nested_memory","path":"/repo/CLAUDE.md","content":{"content":"same"}}}"#,
        ];
        let last_reload = |since: &str| match read_since(&lines, since).0.last() {
            Some(Record::Attachment(a)) => a.memory[0].reload,
            _ => panic!("expected the last load"),
        };

        assert!(!last_reload("2026-08-26T00:00:00Z"));
        assert!(!last_reload("2026-08-26T00:00:03Z"));
    }

    /// Every line of `lines` read under a window opening at `since`.
    fn read_since(lines: &[&str], since: &str) -> (Vec<Record>, Coverage) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.jsonl");
        std::fs::write(&path, lines.join("\n")).unwrap();
        let mut cov = Coverage::default();
        let window = Window {
            since: Some(since.parse().unwrap()),
            ..Window::default()
        };
        let recs = read_transcript(&path, window, &mut cov).unwrap();
        (recs, cov)
    }

    #[test]
    fn whether_the_agent_had_spoken_crosses_the_window_edge() {
        let spoke = r#"{"type":"assistant","uuid":"g1","timestamp":"2026-08-26T00:00:01Z","sessionId":"s1","message":{"id":"m1","content":[{"type":"text","text":"working"}]}}"#;
        let typed = r#"{"type":"user","uuid":"a1","timestamp":"2026-08-26T00:00:02Z","sessionId":"s1","origin":{"kind":"human"},"promptSource":"typed","message":{"content":"next"}}"#;
        let queued = r#"{"type":"user","uuid":"a2","timestamp":"2026-08-26T00:00:04Z","sessionId":"s1","origin":{"kind":"human"},"promptSource":"queued","message":{"content":"also"}}"#;
        let follows = |lines: &[&str]| match read_since(lines, "2026-08-26T00:00:03Z").0.last() {
            Some(Record::User(u)) => u.follows_agent_output,
            _ => panic!("expected the queued turn"),
        };

        assert!(
            follows(&[spoke, queued]),
            "the agent spoke before the window"
        );
        assert!(
            !follows(&[spoke, typed, queued]),
            "and a person answered it before the window too"
        );
    }

    #[test]
    fn a_record_this_reader_cannot_emit_is_still_held_by_the_thread() {
        let unplaced = r#"{"type":"attachment","timestamp":"2026-08-26T00:00:01Z","sessionId":"s1","attachment":{"type":"nested_memory","path":"/repo/CLAUDE.md","content":{"content":"same"}}}"#;
        let load = r#"{"type":"attachment","uuid":"m2","timestamp":"2026-08-26T00:00:03Z","sessionId":"s1","attachment":{"type":"nested_memory","path":"/repo/.claude/worktrees/w/CLAUDE.md","content":{"content":"same"}}}"#;
        let reload = |since: &str| {
            let (recs, _) = read_since(&[unplaced, load], since);
            match recs.last() {
                Some(Record::Attachment(a)) => a.memory[0].reload,
                _ => panic!("expected the second load"),
            }
        };

        assert!(reload("2026-08-26T00:00:00Z"));
        assert!(reload("2026-08-26T00:00:02Z"));
    }

    #[test]
    fn a_system_record_that_is_not_a_boundary_leaves_what_the_thread_held() {
        let lines = [
            r#"{"type":"attachment","uuid":"m1","timestamp":"2026-08-26T00:00:01Z","sessionId":"s1","attachment":{"type":"nested_memory","path":"/repo/CLAUDE.md","content":{"content":"same"}}}"#,
            r#"{"type":"system","uuid":"x1","timestamp":"2026-08-26T00:00:02Z","sessionId":"s1","subtype":"local_command"}"#,
            r#"{"type":"attachment","uuid":"m2","timestamp":"2026-08-26T00:00:03Z","sessionId":"s1","attachment":{"type":"nested_memory","path":"/repo/CLAUDE.md","content":{"content":"same"}}}"#,
        ];
        match read_since(&lines, "2026-08-26T00:00:03Z").0.last() {
            Some(Record::Attachment(a)) => assert!(a.memory[0].reload),
            _ => panic!("expected the last load"),
        }
    }

    #[test]
    fn a_rule_load_without_its_content_is_malformed_rather_than_free() {
        let (recs, cov) = rec(&format!(
            r#"{{"type":"attachment",{BASE},"attachment":{{"type":"nested_memory","path":"/repo/.claude/rules/testing.md"}}}}"#
        ));
        assert!(recs.is_empty());
        assert_eq!(cov.records_malformed, 1);
    }

    #[test]
    fn a_tool_result_is_sized_by_its_text_and_says_when_that_is_not_all_of_it() {
        let (recs, _) = rec(&format!(
            "{}\n{}",
            format_args!(
                r#"{{"type":"assistant",{BASE},"message":{{"content":[{{"type":"tool_use","id":"t1","name":"Read","input":{{"file_path":"/a"}}}},{{"type":"tool_use","id":"t2","name":"Read","input":{{"file_path":"/b.png"}}}}]}}}}"#
            ),
            format_args!(
                r#"{{"type":"user","uuid":"u2","timestamp":"2026-08-26T00:00:01Z","sessionId":"s1","message":{{"content":[{{"type":"tool_result","tool_use_id":"t1","content":"한글 text"}},{{"type":"tool_result","tool_use_id":"t2","content":[{{"type":"text","text":"ab"}},{{"type":"image","source":{{}}}}]}},{{"type":"tool_result","tool_use_id":"gone","content":[{{"type":"text","text":"xyz"}}]}}]}}}}"#
            )
        ));
        match &recs[1] {
            Record::User(u) => assert_eq!(
                u.results,
                [
                    ToolResult {
                        tool: Some("Read".into()),
                        chars: 7,
                        text_only: true
                    },
                    ToolResult {
                        tool: Some("Read".into()),
                        chars: 2,
                        text_only: false
                    },
                    ToolResult {
                        tool: None,
                        chars: 3,
                        text_only: true
                    },
                ]
            ),
            _ => panic!("expected a user turn"),
        }
    }

    #[test]
    fn an_assistant_record_carries_its_call_sizes_and_counts_thinking_it_cannot_size() {
        let (recs, _) = rec(&format!(
            r#"{{"type":"assistant",{BASE},"message":{{"content":[{{"type":"thinking","thinking":"","signature":"s"}},{{"type":"redacted_thinking","data":"d"}},{{"type":"text","text":"ok"}},{{"type":"tool_use","name":"Bash","input":{{"command":"ls"}}}}]}}}}"#
        ));
        match &recs[0] {
            Record::Assistant(a) => {
                assert_eq!(a.thinking, 2);
                assert_eq!(a.chars, 2);
                assert_eq!(
                    a.actions[0].input_chars,
                    r#"{"command":"ls"}"#.chars().count()
                );
            }
            _ => panic!("expected an assistant turn"),
        }
    }

    #[test]
    fn a_compaction_summary_is_marked_as_one() {
        let (recs, _) = rec(&format!(
            r#"{{"type":"user",{BASE},"isCompactSummary":true,"message":{{"content":"This session is being continued"}}}}"#
        ));
        match &recs[0] {
            Record::User(u) => {
                assert!(u.compact_summary);
                assert_eq!(u.authorship, Authorship::Unclaimed);
            }
            _ => panic!("expected a user turn"),
        }
    }

    #[test]
    fn a_stop_summary_carries_each_hook_and_whether_it_held_the_agent() {
        let (recs, _) = rec(&format!(
            r#"{{"type":"system",{BASE},"subtype":"stop_hook_summary","hookInfos":[{{"command":"afplay chime &","durationMs":2543}}],"hookErrors":[],"preventedContinuation":false}}"#
        ));
        match &recs[0] {
            Record::StopSummary(s) => {
                assert_eq!(s.hooks[0].command, "afplay chime &");
                assert_eq!(s.hooks[0].duration_ms, 2543);
                assert_eq!(s.errors, 0);
                assert!(!s.prevented_continuation);
            }
            _ => panic!("expected a stop summary"),
        }
    }

    #[test]
    fn assistant_actions_carry_tool_names() {
        let (recs, _) = rec(&format!(
            r#"{{"type":"assistant",{BASE},"message":{{"content":[{{"type":"tool_use","name":"Bash","input":{{"command":"ls"}}}}]}}}}"#
        ));
        match &recs[0] {
            Record::Assistant(a) => assert_eq!(a.actions[0].tool, "Bash"),
            _ => panic!("expected an assistant turn"),
        }
    }

    #[test]
    fn an_invocation_carries_the_size_of_what_it_handed_the_element() {
        // Characters, not bytes: the charge is what entered a context.
        let agent = asset_of(
            "Agent",
            &serde_json::json!({"subagent_type": "reviewer", "prompt": "리뷰해 줘"}),
        )
        .expect("an agent call");
        assert_eq!(agent.name, "reviewer");
        assert_eq!(agent.chars, 5);

        let skill = asset_of(
            "Skill",
            &serde_json::json!({"skill": "release", "args": "0.1.0"}),
        )
        .expect("a skill call");
        assert_eq!(skill.chars, 5);
    }

    #[test]
    fn a_call_that_handed_nothing_reads_as_nothing_handed() {
        // A `Skill` call without `args` passed the name alone, and a charge
        // the record does not carry as a string is not one this reads past.
        for input in [
            serde_json::json!({"skill": "release"}),
            serde_json::json!({"skill": "release", "args": null}),
            serde_json::json!({"skill": "release", "args": {"version": "0.1.0"}}),
        ] {
            let call = asset_of("Skill", &input).expect("a skill call");
            assert_eq!(call.chars, 0, "{input}");
        }
    }
}
