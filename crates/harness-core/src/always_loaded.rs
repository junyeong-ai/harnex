//! # always_loaded — the text a repository puts into every Claude Code session
//!
//! Part of every session's context is assembled from files a repository
//! commits: its memory files and what they import, the rules that carry no
//! scope, the output style its settings select, and one listing entry per
//! skill, command and agent. [`resolve`] reads that set the way the runtime
//! does and counts what each member contributes, so a budget can be held over
//! the whole set rather than over one rule file at a time ([`over_budget`]).
//!
//! The reading is the runtime's, measured from the request it sends and the
//! loader it ships:
//!
//! - A session reads its own directory and each one above it up to the
//!   repository's top, with its own directory's settings alone ([`levels`]).
//!   The home directory's `.claude/` holds the user's memory and rules, and
//!   no skill, command, agent or output style is read from it or above it.
//!   Memory is read from the top down, so a file two levels reach goes by the
//!   higher one. A skill, command, agent or output style defined at two
//!   levels is the nearest one's, and a skill's name hides a command's
//!   wherever either is defined, unless the skill waits on `paths:`.
//! - `CLAUDE.md` and `.claude/CLAUDE.md` both load; `AGENTS.md` and
//!   `.claude/AGENTS.md` load in their place at every level when no level
//!   holds either ([`reads_agents_md`]).
//! - A file loads only as a regular file within its kind's size limit
//!   ([`MEMORY_FILE_LIMIT`], [`SKILL_FILE_LIMIT`], [`DEFINITION_FILE_LIMIT`]),
//!   decoded as UTF-8 with invalid bytes replaced.
//! - Frontmatter is split as [`frontmatter::split`] reads it; without it the
//!   whole file is body. YAML that does not parse is parsed again after the
//!   runtime's repair — a `key: value` line whose unquoted value holds a YAML
//!   indicator is quoted, leading tabs become spaces — and yields no keys when
//!   that fails too.
//! - A rule under `.claude/rules/`, and each file its imports reach, loads when
//!   its own `paths:` scopes nothing (`validate::path_globs::declares_scope`);
//!   a file `CLAUDE.md` imports loads whatever its `paths:` says. A skill
//!   whose `paths:` scopes something waits for a matching file and is not
//!   listed.
//! - A memory file loses each top-level HTML block that opens with a comment,
//!   and a file holding a comment has its line breaks read as `\n`. An inline
//!   comment, and one inside a list or a quote, stays.
//! - `@path` imports a file when it opens a text run or follows whitespace
//!   outside code and comments, begins with a letter, a digit, `.`, `_`, `-`,
//!   `~/` or `/`, and names a file. It resolves against the directory the
//!   importing file's content lives in, a link's target included, reaches
//!   [`MAX_IMPORT_HOPS`] deep, and loads a file once; every file any route
//!   reaches within that depth counts, which for a budget is the safe
//!   direction. The page names no file type an import refuses, so every file
//!   one names counts, read as any memory file is; a build that leaves a binary
//!   file out loads less, and for a budget that over-count is the safe
//!   direction.
//! - A path ending in `.` or `,` is read both without that character and as
//!   written, and every reading that names a file counts, because Claude Code
//!   builds differ on which one loads. For a budget the over-count is the safe
//!   direction: an under-count is the false pass the budget exists to catch.
//!   Each such import is named in `punctuated_imports`, and
//!   [`punctuation_findings`] gives the spelling every build reads alike.
//! - `claudeMdExcludes` removes a memory file whose absolute path it matches —
//!   a rule's path under `.claude/rules/` or its link target — and a relative
//!   pattern matches nothing. The patterns are picomatch's; one
//!   whose glob lies outside the dialect [`ExcludeGlob`] reads is named in
//!   `unread_excludes` and excludes here only a path equal to it.
//! - The output style is the body of the file whose `name`, or else, for a
//!   file declaring none, whose file name is `outputStyle`, comments included.
//! - A skill or command lists `description` — else its body's first non-empty
//!   line, a heading's text, cut to [`FALLBACK_DESCRIPTION_CAP`] — and
//!   ` - when_to_use`, cut to [`LISTING_ENTRY_CAP`], unless
//!   `disable-model-invocation` is set or the committed `skillOverrides`
//!   offer it `off`, `user-invocable-only` or `name-only`. An agent with a
//!   usable `name` lists its `description`. A file reached twice is listed
//!   once, and an agent name registers once.
//!
//! A member counts its own text. The framing the runtime writes around it —
//! a file header, a list marker, an agent's tools — is not the repository's
//! to cut. When the whole skill listing outgrows the runtime's budget, which
//! scales with the model's context window, some entries are sent as a name
//! alone, so a listing member counts what the repository asks for.
//!
//! ## What this module refuses to do
//!
//! - Never counts what the repository does not own. `CLAUDE.local.md`, a
//!   user-level memory file, a memory file or rule above the repository, auto
//!   memory and `settings.local.json` are each developer's own, and reading
//!   the last would pass a tree locally that CI fails. A `CLAUDE.local.md`
//!   keeps `AGENTS.md` out of its developer's sessions, and does not decide
//!   the set here either. Text whose file lies
//!   outside the repository — an import reaching out, a link pointing out —
//!   and an output style it does not ship are [`Unmeasured`], named rather
//!   than guessed.
//! - Never runs a hook. A `SessionStart` hook's output joins every session
//!   too, and its size is the script's to bound.
//! - Never counts tokens. That needs the model's tokenizer, which is not
//!   available offline, and characters are exact.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use regex::Regex;
use serde::Serialize;
use yaml_serde::{Mapping, Value};

use crate::envelope::{Finding, Location, Severity};
use crate::error::{Error, Result};
use crate::validate::frontmatter::{self, flag, js_string};
use crate::validate::{
    AgentValidator, RuleValidator, SkillValidator, SurfaceValidator, path_globs,
};
use crate::wire_enum::wire_enum;
/// How many imports deep a chain loads, counted from the memory file or rule
/// that starts it.
pub const MAX_IMPORT_HOPS: usize = 4;

/// Length a listing entry's text is cut to, the last character an ellipsis,
/// counted as [`runtime_len`] counts — unless the committed settings set
/// `skillListingMaxDescChars`.
pub const LISTING_ENTRY_CAP: usize = 1536;

/// Length a description taken from a body line is cut to, counted as
/// [`runtime_len`] counts.
pub const FALLBACK_DESCRIPTION_CAP: usize = 100;

/// Bytes past which the runtime skips a memory file whole — `CLAUDE.md`, a
/// rule, an import.
pub const MEMORY_FILE_LIMIT: u64 = 4_194_304;

/// Bytes past which the runtime skips a skill's `SKILL.md`.
pub const SKILL_FILE_LIMIT: u64 = 1_000_000;

/// Bytes past which the runtime skips a command, an agent or an output style.
pub const DEFINITION_FILE_LIMIT: u64 = 1_048_576;

/// Commands and output styles are read from every directory below their root.
const COMMAND_GLOB: &str = ".claude/commands/**/*.md";
const OUTPUT_STYLE_GLOB: &str = ".claude/output-styles/**/*.md";

/// A top-level `key: value` line, as the runtime's YAML repair matches one.
static PLAIN_PAIR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([a-zA-Z_-]+):\s+([^\n\r\u{2028}\u{2029}]+)$").expect("PLAIN_PAIR regex")
});

/// A value the runtime's YAML repair quotes.
static INDICATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[{}\[\]*&#!|>%@`]|: ").expect("INDICATOR regex"));

wire_enum! {
    /// Why a member is in every session.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
    #[serde(rename_all = "kebab-case")]
    pub enum MemberKind {
        Memory => "memory",
        Rule => "rule",
        Import => "import",
        OutputStyle => "output-style",
        Skill => "skill",
        Command => "command",
        Agent => "agent",
    }
}

wire_enum! {
    /// Why a member that loads is not counted.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
    #[serde(rename_all = "kebab-case")]
    pub enum UnmeasuredReason {
        /// Text whose file lies outside the project's repository: an import
        /// reaching out, `~/` included, or a link pointing out.
        OutsideProject => "outside-project",
        /// An output style no level of the repository ships: built in, or a
        /// user's.
        NotInProject => "not-in-project",
    }
}

/// One file's contribution to every session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct Member {
    pub kind: MemberKind,
    /// Project-relative path of the file the text comes from.
    pub path: String,
    pub chars: usize,
}

/// A member that loads and is not counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct Unmeasured {
    pub kind: MemberKind,
    /// The import as written, the style's name, or the file's project path.
    pub name: String,
    pub reason: UnmeasuredReason,
}

/// An import whose path ends in `.` or `,` and names a file under either
/// reading, with or without that character. Claude Code builds differ on
/// which one loads, so each reading that names a file is counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct PunctuatedImport {
    /// Project-relative path of the file that writes the import.
    pub file: String,
    /// The import as written.
    pub written: String,
}

/// Everything the repository puts into every session, largest first.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct AlwaysLoaded {
    pub total_chars: usize,
    pub members: Vec<Member>,
    pub unmeasured: Vec<Unmeasured>,
    /// `claudeMdExcludes` patterns harnex does not read as the runtime does:
    /// a memory file one of them excludes is counted all the same.
    pub unread_excludes: Vec<String>,
    /// Imports counted under both readings of a path ending in `.` or `,`.
    pub punctuated_imports: Vec<PunctuatedImport>,
}

/// Read the set a session started in `project`, the directory `harness.toml`
/// lives in, loads from the repository it lies in.
pub fn resolve(project: &Path) -> Result<AlwaysLoaded> {
    let home = home();
    resolve_under(project, home.as_deref())
}

/// [`resolve`] for a user whose home directory is `home`, canonical.
fn resolve_under(project: &Path, home: Option<&Path>) -> Result<AlwaysLoaded> {
    let project = canonical_root(project)?;
    let levels = levels(&project);
    // The home directory's `.claude/` is the user's: the runtime reads its
    // memory and rules as the user's, and reads skills, commands, agents and
    // output styles only from the levels below it.
    let user_dir = home.map(|home| home.join(".claude"));
    let definitions: Vec<&Path> = levels
        .iter()
        .copied()
        .take_while(|level| Some(*level) != home)
        .collect();
    let settings = ProjectSettings::read(&project)?;
    let mut walk = Walk {
        top: levels.last().expect("a project is its own first level"),
        project: &project,
        excludes: &settings.excludes,
        listing_cap: settings.listing_cap,
        overrides: &settings.skill_overrides,
        seen: HashMap::new(),
        listed: HashSet::new(),
        names: HashSet::new(),
        agents: HashSet::new(),
        members: Vec::new(),
        unmeasured: Vec::new(),
        punctuated: Vec::new(),
    };

    // Memory from the top down: a file two levels reach — a rule imported from
    // another level — goes by the first that reads it, and reading a rule
    // marks it read even where its `paths:` then holds it back.
    let own = |path: &PathBuf| user_dir.as_ref().is_none_or(|dir| !path.starts_with(dir));
    let names = memory_names(reads_agents_md(&levels, CLAUDE_MEMORY_NAMES, home));
    for level in levels.iter().rev() {
        for path in present(level, names).into_iter().filter(own) {
            walk.memory_file(&path, MemberKind::Memory, 0, Tree::Memory);
        }
        for path in discover(level, <RuleValidator as SurfaceValidator>::GLOB)?
            .into_iter()
            .filter(own)
        {
            walk.memory_file(&path, MemberKind::Rule, 0, Tree::Rules);
        }
    }
    if let Some(name) = &settings.output_style {
        walk.output_style(name, &definitions)?;
    }
    // Every level's skills before any command: a skill's name hides a
    // command's wherever either is defined.
    for level in &definitions {
        for path in discover(level, <SkillValidator as SurfaceValidator>::GLOB)? {
            let name = path
                .parent()
                .and_then(Path::file_name)
                .map(|dir| dir.to_string_lossy().into_owned());
            walk.listing(&path, MemberKind::Skill, name);
        }
    }
    for level in &definitions {
        for (path, name) in commands(level)? {
            walk.listing(&path, MemberKind::Command, Some(name));
        }
    }
    for level in &definitions {
        for path in discover(level, <AgentValidator as SurfaceValidator>::GLOB)? {
            walk.listing(&path, MemberKind::Agent, None);
        }
    }

    let Walk {
        mut members,
        mut unmeasured,
        mut punctuated,
        ..
    } = walk;
    members.sort_by(|a, b| b.chars.cmp(&a.chars).then_with(|| a.path.cmp(&b.path)));
    unmeasured.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.name.cmp(&b.name)));
    punctuated.sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.written.cmp(&b.written)));
    Ok(AlwaysLoaded {
        total_chars: members.iter().map(|m| m.chars).sum(),
        members,
        unmeasured,
        unread_excludes: settings.excludes.unread.clone(),
        punctuated_imports: punctuated,
    })
}

/// Whether `dir` is the top of a repository: it holds `.git` — the directory,
/// or the file a linked worktree or a submodule keeps. A `.git` git itself
/// would reject still counts, where git's own search goes on upward.
pub(crate) fn is_checkout_top(dir: &Path) -> bool {
    dir.join(".git").exists()
}

/// The top of the repository `dir` lies in: the nearest of `dir` and the
/// directories above it that [`is_checkout_top`].
pub(crate) fn checkout_top(dir: &Path) -> Option<&Path> {
    dir.ancestors().find(|dir| is_checkout_top(dir))
}

/// `project` and each directory above it up to the top of the repository it
/// lies in ([`checkout_top`]), nearest first: where a session started in
/// `project` reads its harness from. Outside any repository the runtime still
/// climbs, but nothing it finds there is the repository's, so `project` stands
/// alone. A linked worktree whose top has no `.claude/` skills, commands,
/// agents or output styles is given the main checkout's by the runtime (read
/// from the loader); that is another checkout's tree, and is not counted.
pub(crate) fn levels(project: &Path) -> Vec<&Path> {
    let Some(top) = checkout_top(project) else {
        return vec![project];
    };
    project
        .ancestors()
        .take_while(|dir| dir.starts_with(top))
        .collect()
}

/// The memory files a repository commits that keep every `AGENTS.md` out of
/// a session started at or below them.
pub(crate) const CLAUDE_MEMORY_NAMES: &[&str] = &["CLAUDE.md", ".claude/CLAUDE.md"];

/// [`CLAUDE_MEMORY_NAMES`] and a developer's `CLAUDE.local.md`, which does
/// the same for that developer's sessions.
pub(crate) const SESSION_CLAUDE_NAMES: &[&str] =
    &["CLAUDE.md", ".claude/CLAUDE.md", "CLAUDE.local.md"];

/// The memory files read in place of [`CLAUDE_MEMORY_NAMES`].
pub(crate) const AGENTS_MEMORY_NAMES: &[&str] = &["AGENTS.md", ".claude/AGENTS.md"];

/// The user's home directory, canonical, as every reader of the user's files
/// under it takes it.
pub(crate) fn home() -> Option<PathBuf> {
    std::env::home_dir().and_then(|home| std::fs::canonicalize(home).ok())
}

/// Whether a session started at the first of `levels` reads `AGENTS.md` in
/// place of `CLAUDE.md`, as the default Project instructions decide it: no
/// level holds a file of `deciding`. `.claude/CLAUDE.md` under `home` is the
/// user's memory and does not count, a repository rooted at `home` included.
/// The value a user or managed setting chooses instead is not the
/// repository's.
pub(crate) fn reads_agents_md(levels: &[&Path], deciding: &[&str], home: Option<&Path>) -> bool {
    let user_memory = home.map(|home| home.join(".claude/CLAUDE.md"));
    levels.iter().all(|level| {
        present(level, deciding)
            .iter()
            .all(|path| Some(path) == user_memory.as_ref())
    })
}

/// [`reads_agents_md`] for a session this machine starts at `project`: over
/// [`SESSION_CLAUDE_NAMES`] in every directory from `project` up, since the
/// runtime's memory walk does not stop where the repository does.
pub(crate) fn machine_reads_agents_md(project: &Path, home: Option<&Path>) -> bool {
    let levels: Vec<&Path> = project.ancestors().collect();
    reads_agents_md(&levels, SESSION_CLAUDE_NAMES, home)
}

fn memory_names(reads_agents_md: bool) -> &'static [&'static str] {
    if reads_agents_md {
        AGENTS_MEMORY_NAMES
    } else {
        CLAUDE_MEMORY_NAMES
    }
}

/// Whether a session started at `project` reads `AGENTS.md`, as far as the
/// repository decides it: over its own levels, by the files it commits.
pub(crate) fn project_reads_agents_md(project: &Path) -> bool {
    reads_agents_md(&levels(project), CLAUDE_MEMORY_NAMES, home().as_deref())
}

/// The memory files a session started at `project` reads from that
/// directory at launch.
pub(crate) fn memory_files(project: &Path) -> Vec<PathBuf> {
    present(project, memory_names(project_reads_agents_md(project)))
}

/// The finding a set over `max_chars` is, located at its largest member.
pub fn over_budget(loaded: &AlwaysLoaded, max_chars: usize, root: &Path) -> Option<Finding> {
    if loaded.total_chars <= max_chars {
        return None;
    }
    let first = loaded.members.first()?;
    // A member above the project is written `../`; below a relative root there
    // is nothing to climb lexically, and the joined path names the same file.
    let at = root.join(&first.path);
    let largest: Vec<String> = loaded
        .members
        .iter()
        .take(5)
        .map(|m| format!("{} {}", m.path, m.chars))
        .collect();
    Some(Finding {
        slug: "always-loaded-over-budget".into(),
        severity: Severity::Major,
        location: Location::file(normalize(&at).unwrap_or(at)),
        message: format!(
            "{} characters load into every session, over max_chars={max_chars}; largest of \
             {}: {}",
            loaded.total_chars,
            loaded.members.len(),
            largest.join(", ")
        ),
        hint: Some(
            "scope detail to the files it governs with `paths:`, or move it to a file read \
             on demand — every character here is paid on every turn. `harnex validate \
             always-loaded` lists each member."
                .into(),
        ),
    })
}

/// One advisory finding per import counted under both of its readings,
/// located at the file that writes it, naming the spelling every Claude Code
/// build reads alike.
pub fn punctuation_findings(loaded: &AlwaysLoaded, root: &Path) -> Vec<Finding> {
    loaded
        .punctuated_imports
        .iter()
        .map(|import| {
            let at = root.join(&import.file);
            Finding {
                slug: "always-loaded-import-punctuated".into(),
                severity: Severity::Info,
                location: Location::file(normalize(&at).unwrap_or(at)),
                message: format!(
                    "`@{}` ends in punctuation that Claude Code builds read differently — as \
                     part of the path or after it — so every reading that names a file is \
                     counted",
                    import.written
                ),
                hint: Some(
                    "separate the path from the punctuation with whitespace if the file is meant \
                     to load, or wrap the import in backticks if it only mentions the file; \
                     every build then reads it alike"
                        .into(),
                ),
            }
        })
        .collect()
}

/// `claudeMdExcludes` as the runtime reads it: patterns matched against the
/// absolute path of a memory file, with the project root as the runtime sees
/// it — resolved through links — so a relative pattern matches nothing.
pub(crate) struct Excludes {
    root: PathBuf,
    canonical_root: PathBuf,
    patterns: Vec<ExcludeGlob>,
    /// Patterns, as written, whose glob harnex cannot apply whole — outside
    /// the dialect [`ExcludeGlob`] reads, or reaching through a link to a path
    /// that is: each excludes here only a path equal to it, whatever its glob
    /// excludes in a session.
    unread: Vec<String>,
}

impl Excludes {
    /// The patterns the committed project settings declare.
    pub(crate) fn read(root: &Path) -> Result<Self> {
        Ok(ProjectSettings::read(root)?.excludes)
    }

    /// Whether the runtime skips the memory file at `path`, reached under the
    /// root this was read for. A rule is matched at its path under
    /// `.claude/rules/` and at its link target; any other memory file at the
    /// path it was reached by.
    pub(crate) fn matches(&self, path: &Path, kind: MemberKind) -> bool {
        let reached = match path.strip_prefix(&self.root) {
            Ok(relative) => self.canonical_root.join(relative),
            Err(_) => path.to_path_buf(),
        };
        let target = match kind {
            MemberKind::Rule => std::fs::canonicalize(path).ok(),
            _ => None,
        };
        std::iter::once(reached).chain(target).any(|candidate| {
            let candidate = candidate.to_string_lossy().replace('\\', "/");
            self.patterns.iter().any(|glob| glob.matches(&candidate))
        })
    }
}

/// One `claudeMdExcludes` pattern as the runtime reads it — picomatch with
/// `dot` — which skips a file whose absolute path equals the
/// pattern, whatever the pattern holds, or matches its glob.
///
/// The glob becomes the regex picomatch builds for it
/// (`harnex_reads_its_dialect_as_picomatch_does`), matched as JavaScript
/// matches it: over UTF-16 code units, so `?` or a class takes half of a
/// character beyond the BMP. The glob of a pattern that asks picomatch for
/// what the translation does not carry — negation, an escape, quoting, a
/// parenthesis or `|`, braces left open or holding a range or one
/// alternative, a POSIX class or one JavaScript rejects, a `+` repeating what
/// precedes it — is left unread rather than applied.
///
/// The paths matched are absolute and normalized, and a file's never ends in
/// `/`: over those, picomatch's guards against a `.` or `..` segment and its
/// optional trailing slash decide nothing, and are not carried. A caller
/// passing another path would need them. Its `(?=.)` also fails before a
/// JavaScript line terminator, which is not carried: one where a guarded star
/// begins is read as any other character would be.
struct ExcludeGlob {
    pattern: String,
    /// `None` for a glob outside the dialect.
    regex: Option<Regex>,
}

/// Any code unit JavaScript's `.` matches: all but the line terminators.
const JS_DOT: &str = r"[^\n\r\x{2028}\x{2029}]";

impl ExcludeGlob {
    fn read(pattern: &str) -> Self {
        Self {
            pattern: pattern.to_string(),
            regex: Self::compile(pattern),
        }
    }

    fn matches(&self, path: &str) -> bool {
        path == self.pattern
            || self
                .regex
                .as_ref()
                .is_some_and(|regex| regex.is_match(&utf16_units(path)))
    }

    /// The regex for `pattern`'s glob; `None` outside the dialect.
    fn compile(pattern: &str) -> Option<Regex> {
        let tokens = match GlobToken::shortcut(pattern) {
            Some(tokens) => tokens,
            None => {
                let mut glob = pattern;
                while let Some(rest) = glob.strip_prefix("./") {
                    glob = rest;
                }
                if glob.starts_with('!') {
                    return None;
                }
                let chars: Vec<char> = glob.chars().collect();
                GlobToken::parse(&chars, &mut 0, false)?
            }
        };
        let (source, _) = GlobPiece::sequence(&tokens, false, true);
        Regex::new(&format!("^(?:{source})$")).ok()
    }
}

/// `text` as the UTF-16 code units a JavaScript regex reads, one `char` each
/// ([`unit_char`]).
fn utf16_units(text: &str) -> String {
    text.encode_utf16().map(unit_char).collect()
}

/// A UTF-16 code unit as one `char`: a surrogate is carried as the
/// private-use character `0xF0000` above it, which no text reaches as a
/// single code unit.
fn unit_char(unit: u16) -> char {
    let unit = u32::from(unit);
    char::from_u32(unit)
        .or_else(|| char::from_u32(0xF0000 + unit))
        .expect("a code unit, or a surrogate moved into plane 15, is a char")
}

/// Append the regex escape for one code unit, as [`unit_char`] carries it.
fn write_unit(unit: u16, out: &mut String) {
    out.push_str(&format!(r"\x{{{:x}}}", u32::from(unit_char(unit))));
}

/// Append `c` as an escape per UTF-16 code unit.
fn write_units(c: char, out: &mut String) {
    for &unit in c.encode_utf16(&mut [0; 2]).iter() {
        write_unit(unit, out);
    }
}

/// A unit of a `claudeMdExcludes` glob, as picomatch reads the pattern.
#[derive(Debug, PartialEq)]
enum GlobToken {
    Literal(char),
    Slash,
    /// `guarded` is picomatch's `(?=.)` before the star, which then matches
    /// nothing at the end of the text.
    Star {
        guarded: bool,
    },
    /// Exactly two stars that open a segment or a group's alternative, and
    /// close it or open a group.
    Globstar,
    Question,
    /// A JavaScript class, over UTF-16 code units. `literal`, for one written
    /// without regex characters, is the text picomatch also matches it as.
    Class {
        negated: bool,
        ranges: Vec<(u16, u16)>,
        literal: Option<String>,
    },
    Group(Vec<Vec<GlobToken>>),
}

impl GlobToken {
    /// The tokens of a pattern picomatch compiles without parsing: one
    /// opening with `*` or `.` whose shape, after a leading `./`, is one of a
    /// few, each optionally followed by extensions. There `**` crosses
    /// segments whatever follows it, and the star after a dot is guarded.
    fn shortcut(pattern: &str) -> Option<Vec<Self>> {
        if !pattern.starts_with(['*', '.']) {
            return None;
        }
        Self::shape(pattern.strip_prefix("./").unwrap_or(pattern))
    }

    fn shape(glob: &str) -> Option<Vec<Self>> {
        let star = |guarded| Self::Star { guarded };
        Some(match glob {
            "*" => vec![star(true)],
            ".*" => vec![Self::Literal('.'), star(true)],
            "*.*" => vec![star(false), Self::Literal('.'), star(true)],
            "*/*" => vec![star(false), Self::Slash, star(true)],
            "**" => vec![Self::Globstar],
            "**/*" => vec![Self::Globstar, Self::Slash, star(true)],
            "**/*.*" => vec![
                Self::Globstar,
                Self::Slash,
                star(false),
                Self::Literal('.'),
                star(true),
            ],
            "**/.*" => vec![Self::Globstar, Self::Slash, Self::Literal('.'), star(true)],
            _ => {
                let (base, extension) = glob.rsplit_once('.')?;
                let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
                if extension.is_empty() || !extension.chars().all(word) {
                    return None;
                }
                let mut tokens = Self::shape(base)?;
                tokens.extend(format!(".{extension}").chars().map(Self::Literal));
                tokens
            }
        })
    }

    /// The tokens from `at` to the end, or in a group to the `,` or `}` that
    /// ends the alternative, as picomatch's parser reads them; `None` where
    /// it would write what this does not carry.
    fn parse(chars: &[char], at: &mut usize, in_group: bool) -> Option<Vec<Self>> {
        let mut out = Vec::new();
        // picomatch reads plain text with the run of characters after it
        // that it gives no meaning, so a `"` inside the run is text.
        let mut in_text = false;
        // After a class, a `[` read as text or a group, picomatch writes a
        // `+` bare, repeating it.
        let mut repeatable = false;
        while let Some(&c) = chars.get(*at) {
            let i = *at;
            let (token, used) = match c {
                ',' | '}' if in_group => break,
                '"' if in_text => (Self::Literal(c), 1),
                '"' | '\\' | '(' | ')' | '|' => return None,
                '+' if repeatable || (in_group && out.is_empty()) => return None,
                '{' => {
                    *at += 1;
                    out.push(Self::group(chars, at)?);
                    in_text = false;
                    repeatable = true;
                    continue;
                }
                '[' if chars[i + 1..].contains(&']') => {
                    let (class, used) = Self::class(&chars[i + 1..])?;
                    (class, used + 1)
                }
                '*' => {
                    let run = chars[i..].iter().take_while(|&&c| c == '*').count();
                    let opens = match out.last() {
                        None | Some(Self::Slash) => true,
                        Some(Self::Group(_)) => in_group,
                        Some(_) => false,
                    };
                    let closes = chars.get(i + run).is_none_or(|&c| {
                        matches!(c, '/' | '{') || (in_group && matches!(c, ',' | '}'))
                    });
                    let token = if run == 2 && opens && closes {
                        Self::Globstar
                    } else {
                        let starts_segment = match out.last() {
                            None => !in_group,
                            Some(last) => *last == Self::Slash,
                        };
                        Self::Star {
                            guarded: run == 1 && starts_segment,
                        }
                    };
                    (token, run)
                }
                '?' => (Self::Question, 1),
                '/' => (Self::Slash, 1),
                c => (Self::Literal(c), 1),
            };
            in_text = matches!(token, Self::Literal(c) if !"[]},.+@".contains(c));
            repeatable = matches!(token, Self::Class { .. } | Self::Literal('['));
            out.push(token);
            *at += used;
        }
        // picomatch drops a whole-segment `/**` after a globstar, where a `/`
        // or the end of the pattern comes next.
        let mut i = 0;
        while i + 2 < out.len() {
            let next = match out.get(i + 3) {
                Some(token) => *token == Self::Slash,
                None => !in_group,
            };
            if next && out[i..i + 3] == [Self::Globstar, Self::Slash, Self::Globstar] {
                out.drain(i + 1..i + 3);
            } else {
                i += 1;
            }
        }
        Some(out)
    }

    /// The group whose alternatives start at `at`, through its `}`.
    fn group(chars: &[char], at: &mut usize) -> Option<Self> {
        let mut alternatives = Vec::new();
        loop {
            let alternative = Self::parse(chars, at, true)?;
            // Two dots in a row ask picomatch for a range.
            if alternative
                .windows(2)
                .any(|pair| pair == [Self::Literal('.'), Self::Literal('.')])
            {
                return None;
            }
            alternatives.push(alternative);
            let separator = *chars.get(*at)?;
            *at += 1;
            if separator == '}' {
                break;
            }
        }
        (alternatives.len() > 1).then_some(Self::Group(alternatives))
    }

    /// The class from the character after `[` through its `]`, which a `]`
    /// first does not end, and the characters that spans.
    fn class(chars: &[char]) -> Option<(Self, usize)> {
        let negated = chars.first() == Some(&'^');
        let first = usize::from(negated);
        let end = first + 1 + chars.get(first + 1..)?.iter().position(|&c| c == ']')?;
        let members = &chars[first..end];
        // A `\` escapes, and a `:` after a `[` may name a POSIX class.
        let posix = members
            .iter()
            .position(|&c| c == '[')
            .is_some_and(|open| members[open..].contains(&':'));
        if posix || members.contains(&'\\') {
            return None;
        }
        let units: Vec<u16> = members.iter().collect::<String>().encode_utf16().collect();
        let mut ranges = Vec::new();
        let mut i = 0;
        while let Some(&from) = units.get(i) {
            let to = match units.get(i + 1..i + 3) {
                Some(&[dash, to]) if dash == u16::from(b'-') => {
                    i += 3;
                    to
                }
                _ => {
                    i += 1;
                    from
                }
            };
            if to < from {
                return None;
            }
            ranges.push((from, to));
        }
        let written: String = chars[..end].iter().collect();
        let literal = (!written.contains([
            '-', '*', '+', '?', '.', '^', '$', '{', '}', '(', '|', ')', '[', ']',
        ]))
        .then(|| format!("[{written}]"));
        let class = Self::Class {
            negated,
            ranges,
            literal,
        };
        Some((class, end + 1))
    }

    /// Append the regex for this token, and say whether it can match
    /// nothing at the end of the text with what follows it, which
    /// `rest_empty` says of the rest.
    fn write(&self, rest_empty: bool, out: &mut String) -> bool {
        match self {
            Self::Literal(c) => {
                write_units(*c, out);
                false
            }
            Self::Slash => {
                out.push('/');
                false
            }
            Self::Star { guarded } => {
                out.push_str("[^/]*");
                rest_empty && !guarded
            }
            Self::Globstar => {
                out.push_str(&format!("{JS_DOT}*"));
                rest_empty
            }
            Self::Question => {
                out.push_str("[^/]");
                false
            }
            Self::Class {
                negated,
                ranges,
                literal,
            } => {
                if let Some(literal) = literal {
                    out.push_str("(?:");
                    literal.chars().for_each(|c| write_units(c, out));
                    out.push('|');
                }
                out.push_str(if *negated { "[^/" } else { "[" });
                for &(from, to) in ranges {
                    // Apart at the surrogates, which `unit_char` moves.
                    let spans = [
                        (from, to.min(0xD7FF)),
                        (from.max(0xD800), to.min(0xDFFF)),
                        (from.max(0xE000), to),
                    ];
                    for (low, high) in spans.into_iter().filter(|(low, high)| low <= high) {
                        write_unit(low, out);
                        if low < high {
                            out.push('-');
                            write_unit(high, out);
                        }
                    }
                }
                out.push(']');
                if literal.is_some() {
                    out.push(')');
                }
                false
            }
            Self::Group(alternatives) => {
                out.push_str("(?:");
                let mut empty = false;
                for (n, alternative) in alternatives.iter().enumerate() {
                    if n > 0 {
                        out.push('|');
                    }
                    let (regex, alternative_empty) =
                        GlobPiece::sequence(alternative, true, rest_empty);
                    out.push_str(&regex);
                    empty |= alternative_empty;
                }
                out.push(')');
                empty
            }
        }
    }
}

/// A globstar's form, which picomatch decides from where it stands.
enum GlobPiece<'a> {
    Token(&'a GlobToken),
    /// `**/` opening the pattern.
    Leading,
    /// `/**` closing the pattern, after anything but a star.
    Trailing,
    /// `/**/` after the pattern's first character, or anywhere in a group.
    Middle,
}

impl GlobPiece<'_> {
    fn place(tokens: &[GlobToken], in_group: bool) -> Vec<GlobPiece<'_>> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < tokens.len() {
            let (piece, used) = match (&tokens[i], tokens.get(i + 1), tokens.get(i + 2)) {
                (GlobToken::Globstar, Some(GlobToken::Slash), _) if i == 0 && !in_group => {
                    (GlobPiece::Leading, 2)
                }
                (GlobToken::Slash, Some(GlobToken::Globstar), None)
                    if i > 0 && !in_group && !matches!(tokens[i - 1], GlobToken::Star { .. }) =>
                {
                    (GlobPiece::Trailing, 2)
                }
                (GlobToken::Slash, Some(GlobToken::Globstar), Some(GlobToken::Slash))
                    if i > 0 || in_group =>
                {
                    (GlobPiece::Middle, 3)
                }
                (token, ..) => (GlobPiece::Token(token), 1),
            };
            out.push(piece);
            i += used;
        }
        out
    }

    /// The regex for `tokens`, and whether it can match nothing at the end of
    /// the text with what follows, which `rest_empty` says of the rest. It is
    /// written from the end so that each piece knows the same of what follows
    /// it. A `/**/` with anything after it, as a group's always has, matches
    /// there too, which only such a rest reaches: the `(?=.)` on a guarded
    /// star is the one guard that fails at the end of a normalized path, and
    /// it is carried by the star not matching empty.
    fn sequence(tokens: &[GlobToken], in_group: bool, mut rest_empty: bool) -> (String, bool) {
        let mut out = String::new();
        for piece in GlobPiece::place(tokens, in_group).iter().rev() {
            let mut regex = String::new();
            rest_empty = match piece {
                // Closing the pattern, a guarded star stands where `(?=.)`
                // fails unless it takes a character.
                GlobPiece::Token(GlobToken::Star { guarded: true })
                    if !in_group && out.is_empty() =>
                {
                    regex.push_str("[^/]+");
                    false
                }
                GlobPiece::Token(token) => token.write(rest_empty, &mut regex),
                GlobPiece::Leading => {
                    regex = format!("(?:{JS_DOT}*/)?");
                    rest_empty
                }
                GlobPiece::Trailing => {
                    regex = format!("(?:/{JS_DOT}*)?");
                    true
                }
                GlobPiece::Middle => {
                    let end = rest_empty && (in_group || !out.is_empty());
                    regex = format!("(?:/{JS_DOT}*/|/{})", if end { "|$" } else { "" });
                    end
                }
            };
            out.insert_str(0, &regex);
        }
        (out, rest_empty)
    }
}

/// The `claudeMdExcludes` patterns `settings` declares, as the runtime
/// receives them: backslashes turned to slashes, empty ones dropped.
fn exclude_patterns(settings: &serde_json::Value) -> Vec<String> {
    settings
        .get("claudeMdExcludes")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .map(|pattern| pattern.replace('\\', "/"))
        .filter(|pattern| !pattern.is_empty())
        .collect()
}

/// The `claudeMdExcludes` patterns `settings` declares that harnex leaves
/// unread ([`ExcludeGlob`]).
pub(crate) fn unread_excludes(settings: &serde_json::Value) -> Vec<String> {
    exclude_patterns(settings)
        .into_iter()
        .filter(|pattern| ExcludeGlob::compile(pattern).is_none())
        .collect()
}

/// What the committed project settings select for every session.
struct ProjectSettings {
    output_style: Option<String>,
    listing_cap: usize,
    /// `skillOverrides`: a skill's or command's name to how it is offered.
    skill_overrides: serde_json::Map<String, serde_json::Value>,
    excludes: Excludes,
}

impl ProjectSettings {
    fn read(root: &Path) -> Result<Self> {
        // Settings that are absent or not JSON select nothing; the malformed
        // file is `validate.settings`' finding.
        let value = std::fs::read_to_string(root.join(".claude/settings.json"))
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
        let output_style = value
            .as_ref()
            .and_then(|v| v.get("outputStyle"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let mut patterns = Vec::new();
        let mut unread = Vec::new();
        for pattern in value.as_ref().map(exclude_patterns).unwrap_or_default() {
            let mut whole = true;
            for variant in with_resolved_prefix(&pattern) {
                let glob = ExcludeGlob::read(&variant);
                whole &= glob.regex.is_some();
                patterns.push(glob);
            }
            if !whole {
                unread.push(pattern);
            }
        }
        let listing_cap = value
            .as_ref()
            .and_then(|v| v.get("skillListingMaxDescChars"))
            .and_then(|v| v.as_u64())
            .filter(|&cap| cap > 0)
            .map_or(LISTING_ENTRY_CAP, |cap| cap as usize);
        let skill_overrides = value
            .as_ref()
            .and_then(|v| v.get("skillOverrides"))
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        Ok(Self {
            output_style,
            listing_cap,
            skill_overrides,
            excludes: Excludes {
                root: root.to_path_buf(),
                canonical_root: canonical_root(root)?,
                patterns,
                unread,
            },
        })
    }
}

/// `pattern`, and for an absolute one whose literal directory reaches through
/// a link, the same pattern over that link's target — the runtime matches
/// both.
fn with_resolved_prefix(pattern: &str) -> Vec<String> {
    let mut variants = vec![pattern.to_string()];
    if pattern.starts_with('/') {
        let literal = &pattern[..pattern.find(['*', '?', '{', '[']).unwrap_or(pattern.len())];
        if let Some(dir) = Path::new(literal).parent()
            && let Ok(resolved) = std::fs::canonicalize(dir)
            && resolved != dir
        {
            let rest = &pattern[dir.as_os_str().len()..];
            variants.push(format!("{}{rest}", resolved.display()));
        }
    }
    variants
}

fn canonical_root(root: &Path) -> Result<PathBuf> {
    std::fs::canonicalize(root).map_err(|source| Error::IoFailure {
        path: root.to_path_buf(),
        source,
    })
}

/// The walk a memory file was reached in. A rule's own `paths:` decides
/// whether it loads, and so does that of every file its imports reach; a file
/// reached from `CLAUDE.md` loads whatever its `paths:` says.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tree {
    Memory,
    Rules,
}

struct Walk<'a> {
    /// The repository's top, canonical, so a member's content is the
    /// repository's exactly when its own canonical path starts with this.
    top: &'a Path,
    /// Canonical; a member's path is written relative to it.
    project: &'a Path,
    excludes: &'a Excludes,
    listing_cap: usize,
    overrides: &'a serde_json::Map<String, serde_json::Value>,
    /// Canonical paths already read, each with the shallowest hop it was
    /// walked at: a file reached twice loads once, and its imports reach as
    /// far as its shallowest route lets them.
    seen: HashMap<PathBuf, usize>,
    /// Canonical paths of skills and commands already listed, the names
    /// skills and commands already hold, and agent names already registered:
    /// the runtime lists each once, from the nearest level that defines it.
    listed: HashSet<PathBuf>,
    names: HashSet<String>,
    agents: HashSet<String>,
    members: Vec<Member>,
    unmeasured: Vec<Unmeasured>,
    punctuated: Vec<PunctuatedImport>,
}

impl Walk<'_> {
    /// `path` relative to the project, climbing out of it for a level above.
    fn relative(&self, path: &Path) -> String {
        let below = path
            .strip_prefix(self.top)
            .expect("every path the walk reads was found or kept under the top");
        let project = self
            .project
            .strip_prefix(self.top)
            .expect("the project is one of the levels below the top");
        let shared = below
            .components()
            .zip(project.components())
            .take_while(|(a, b)| a == b)
            .count();
        let mut relative = PathBuf::new();
        for _ in project.components().skip(shared) {
            relative.push(Component::ParentDir);
        }
        for part in below.components().skip(shared) {
            relative.push(part);
        }
        relative.to_string_lossy().into_owned()
    }

    fn unmeasured(&mut self, kind: MemberKind, name: String, reason: UnmeasuredReason) {
        let entry = Unmeasured { kind, name, reason };
        if !self.unmeasured.contains(&entry) {
            self.unmeasured.push(entry);
        }
    }

    /// Count `text` for the file reached at `path` whose content is at
    /// `target`, or name it where that content lies outside the project.
    fn admit(&mut self, kind: MemberKind, path: &Path, target: &Path, text: &str) -> bool {
        let name = self.relative(path);
        if !target.starts_with(self.top) {
            self.unmeasured(kind, name, UnmeasuredReason::OutsideProject);
            return false;
        }
        self.members.push(Member {
            kind,
            path: name,
            chars: text.chars().count(),
        });
        true
    }

    /// A memory file and what it imports, and whether the runtime reads it:
    /// neither excluded nor past its size limit. Its imports resolve against
    /// the directory its content lives in, and are followed whether or not the
    /// file itself loads. A file reached again at a shallower hop than before
    /// is not admitted again, and its imports are followed again from there.
    fn memory_file(&mut self, path: &Path, kind: MemberKind, depth: usize, tree: Tree) -> bool {
        if self.excludes.matches(path, kind) {
            return false;
        }
        let Some((target, source)) = read(path, MEMORY_FILE_LIMIT) else {
            return false;
        };
        let first = match self.seen.get(&target) {
            Some(&walked) if walked <= depth => return true,
            walked => walked.is_none(),
        };
        self.seen.insert(target.clone(), depth);
        let read = read_memory(&source.body);
        let text = runtime_trim(&read.text);
        if text.is_empty() {
            return true;
        }
        let loads = tree == Tree::Memory || !path_globs::declares_scope(source.fields.get("paths"));
        if first && loads {
            self.admit(kind, path, &target, text);
        }
        if !target.starts_with(self.top) || depth == MAX_IMPORT_HOPS {
            return true;
        }
        let from = target.parent().unwrap_or(self.top).to_path_buf();
        for written in read.imports {
            self.import(path, &from, &written, depth + 1, tree);
        }
        true
    }

    /// One import `importer` writes, under every reading of its path
    /// ([`readings`]). A reading inside the project loads as a memory file;
    /// the import is named once where a reading reaches out, and in
    /// `punctuated` where it has two readings and the runtime reads one.
    fn import(&mut self, importer: &Path, from: &Path, written: &str, depth: usize, tree: Tree) {
        let Some(target) = import_target(written) else {
            return;
        };
        let readings = readings(&target);
        let mut outside = false;
        let mut names_a_file = false;
        for reading in &readings {
            if reading.starts_with("~/") {
                outside = true;
                continue;
            }
            let Some(path) = normalize(&from.join(reading)) else {
                continue;
            };
            if path.starts_with(self.top) {
                names_a_file |= self.memory_file(&path, MemberKind::Import, depth, tree);
            } else if !self.excludes.matches(&path, MemberKind::Import) {
                outside = true;
            }
        }
        if outside {
            self.unmeasured(
                MemberKind::Import,
                written.to_string(),
                UnmeasuredReason::OutsideProject,
            );
        }
        if names_a_file && readings.len() > 1 {
            let import = PunctuatedImport {
                file: self.relative(importer),
                written: written.to_string(),
            };
            if !self.punctuated.contains(&import) {
                self.punctuated.push(import);
            }
        }
    }

    /// The style `selected` names, from the nearest level that defines it.
    fn output_style(&mut self, selected: &str, levels: &[&Path]) -> Result<()> {
        for level in levels {
            if self.output_style_in(level, selected)? {
                return Ok(());
            }
        }
        if !selected.eq_ignore_ascii_case("default") {
            self.unmeasured(
                MemberKind::OutputStyle,
                selected.to_string(),
                UnmeasuredReason::NotInProject,
            );
        }
        Ok(())
    }

    /// Admit the style `level` defines under `selected`: the file whose
    /// `name` it is, else one declaring no name whose file name it is.
    fn output_style_in(&mut self, level: &Path, selected: &str) -> Result<bool> {
        let mut by_stem = None;
        for path in discover(level, OUTPUT_STYLE_GLOB)? {
            let Some((target, source)) = read(&path, DEFINITION_FILE_LIMIT) else {
                continue;
            };
            match source.fields.get("name").and_then(js_string) {
                Some(name) if name == selected => {
                    self.admit(
                        MemberKind::OutputStyle,
                        &path,
                        &target,
                        runtime_trim(&source.body),
                    );
                    return Ok(true);
                }
                None if by_stem.is_none() && path.file_stem().is_some_and(|s| s == selected) => {
                    by_stem = Some((path, target, source.body));
                }
                _ => {}
            }
        }
        Ok(match by_stem {
            Some((path, target, body)) => {
                self.admit(MemberKind::OutputStyle, &path, &target, runtime_trim(&body));
                true
            }
            None => false,
        })
    }

    /// One listing entry: a skill or command offered under `name`, or an
    /// agent, which names itself.
    fn listing(&mut self, path: &Path, kind: MemberKind, name: Option<String>) {
        let limit = match kind {
            MemberKind::Skill => SKILL_FILE_LIMIT,
            _ => DEFINITION_FILE_LIMIT,
        };
        let Some((target, source)) = read(path, limit) else {
            return;
        };
        let entry = match kind {
            MemberKind::Agent => agent_entry(&source.fields)
                .filter(|(name, _)| self.agents.insert(name.clone()))
                .map(|(_, entry)| entry),
            _ => {
                // A skill waiting on `paths:` is set aside at launch, name and
                // all, so a command or a farther skill of its name still lists.
                if kind == MemberKind::Skill
                    && path_globs::declares_scope(source.fields.get("paths"))
                {
                    return;
                }
                if let Some(name) = &name
                    && !self.names.insert(name.clone())
                {
                    return;
                }
                let offered = name
                    .and_then(|name| self.overrides.get(&name))
                    .and_then(|mode| mode.as_str());
                let described =
                    !matches!(offered, Some("off" | "user-invocable-only" | "name-only"));
                (described && self.listed.insert(target.clone()))
                    .then(|| invocable_entry(&source, kind, self.listing_cap))
                    .flatten()
            }
        };
        if let Some(entry) = entry {
            self.admit(kind, path, &target, &entry);
        }
    }
}

/// A file's frontmatter keys and body, split as the runtime splits them.
struct Source {
    fields: Mapping,
    body: String,
}

impl Source {
    fn parse(text: &str) -> Self {
        let (yaml, body) = frontmatter::split(text);
        Self {
            fields: yaml.map(fields).unwrap_or_default(),
            body: body.to_string(),
        }
    }
}

/// The file at `path` as the runtime reads it — its content's canonical path
/// and text — or `None` where the runtime loads nothing: not a regular file,
/// over `limit` bytes, or unreadable.
fn read(path: &Path, limit: u64) -> Option<(PathBuf, Source)> {
    let target = std::fs::canonicalize(path).ok()?;
    let metadata = std::fs::metadata(&target).ok()?;
    if !metadata.is_file() || metadata.len() > limit {
        return None;
    }
    let bytes = std::fs::read(&target).ok()?;
    Some((target, Source::parse(&String::from_utf8_lossy(&bytes))))
}

/// Frontmatter keys: the YAML, else the YAML after the runtime's repair, and
/// none where the one that parses is not a mapping.
fn fields(yaml: &str) -> Mapping {
    let parse = |text: &str| yaml_serde::from_str::<Value>(text).ok();
    match parse(yaml).or_else(|| parse(&repaired(yaml))) {
        Some(Value::Mapping(fields)) => fields,
        _ => Mapping::new(),
    }
}

/// YAML as the runtime repairs it after a failed parse: a `key: value` line
/// whose unquoted value holds an indicator is quoted, and each leading tab
/// becomes two spaces.
fn repaired(yaml: &str) -> String {
    let lines: Vec<String> = yaml
        .split('\n')
        .map(|line| {
            let line = match PLAIN_PAIR.captures(line) {
                Some(pair) if needs_quotes(&pair[2]) => format!(
                    "{}: \"{}\"",
                    &pair[1],
                    pair[2].replace('\\', "\\\\").replace('"', "\\\"")
                ),
                _ => line.to_string(),
            };
            let tabs = line.len() - line.trim_start_matches('\t').len();
            format!("{}{}", "  ".repeat(tabs), &line[tabs..])
        })
        .collect();
    lines.join("\n")
}

fn needs_quotes(value: &str) -> bool {
    let quoted = (value.starts_with('"') && value.ends_with('"'))
        || (value.starts_with('\'') && value.ends_with('\''));
    let flow_list = value.starts_with('[')
        && value.ends_with(']')
        && matches!(yaml_serde::from_str::<Value>(value), Ok(Value::Sequence(_)));
    !quoted && !flow_list && INDICATOR.is_match(value)
}

/// A skill's or command's listing text, or `None` where it is not listed at
/// launch.
fn invocable_entry(source: &Source, kind: MemberKind, listing_cap: usize) -> Option<String> {
    let fields = &source.fields;
    if fields.get("disable-model-invocation").and_then(flag) == Some(true) {
        return None;
    }
    Some(cap(&listed(source, kind), listing_cap, "\u{2026}"))
}

/// The text a `SKILL.md` lists before the runtime cuts it, whether or not the
/// skill is listed at launch.
pub(crate) fn skill_listing_text(text: &str) -> String {
    listed(&Source::parse(text), MemberKind::Skill)
}

/// The text a skill or command lists before the runtime cuts it: its
/// `description`, else its body's first line, then ` - when_to_use` unless
/// that is empty.
fn listed(source: &Source, kind: MemberKind) -> String {
    let unnamed = match kind {
        MemberKind::Skill => "Skill",
        _ => "Custom command",
    };
    let description = description(source.fields.get("description"))
        .unwrap_or_else(|| fallback_description(&source.body, unnamed));
    match source
        .fields
        .get("when_to_use")
        .and_then(js_string)
        .filter(|when| !when.is_empty())
    {
        Some(when) => format!("{description} - {when}"),
        None => description,
    }
}

/// An agent's registered name and listing text.
fn agent_entry(fields: &Mapping) -> Option<(String, String)> {
    let name = fields
        .get("name")?
        .as_str()
        .filter(|name| crate::validate::agents::name_is_valid(name))?;
    let description = fields
        .get("description")?
        .as_str()
        .filter(|description| !description.is_empty())?;
    Some((name.to_string(), description.replace("\\n", "\n")))
}

/// A `description` the runtime lists: text trimmed, a number or boolean
/// spelled out, and nothing for an empty one or any other shape.
fn description(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => Some(runtime_trim(text))
            .filter(|t| !t.is_empty())
            .map(str::to_string),
        scalar @ (Value::Bool(_) | Value::Number(_)) => js_string(scalar),
        _ => None,
    }
}

/// A memory file's text as the runtime injects it, and the imports it names
/// as written.
struct MemoryText {
    text: String,
    imports: Vec<String>,
}

/// A memory file's body as the runtime injects it, trimmed.
pub(crate) fn injected_text(body: &str) -> String {
    runtime_trim(&read_memory(body).text).to_owned()
}

fn read_memory(body: &str) -> MemoryText {
    // The runtime rebuilds a file that holds a comment from its lexer's
    // tokens, and that lexer reads every line break as `\n`.
    let normalized;
    let body = if body.contains("<!--") {
        normalized = body.replace("\r\n", "\n").replace('\r', "\n");
        normalized.as_str()
    } else {
        body
    };
    let mut text = String::with_capacity(body.len());
    let mut copied = 0usize;
    let mut containers = 0usize;
    let mut in_code = false;
    let mut run = String::new();
    let mut imports = Vec::new();
    for (event, range) in Parser::new_ext(body, Options::empty()).into_offset_iter() {
        if let Event::Text(chunk) = &event
            && !in_code
        {
            run.push_str(chunk);
            continue;
        }
        scan_imports(&run, &mut imports);
        run.clear();
        match event {
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => in_code = false,
            Event::Start(Tag::BlockQuote(_) | Tag::List(_)) => containers += 1,
            Event::End(TagEnd::BlockQuote(_) | TagEnd::List(_)) => containers -= 1,
            Event::Start(Tag::HtmlBlock) => {
                // The runtime's block token runs through the line breaks that
                // follow it, so a comment removed whole takes its blank lines.
                let end = range.end
                    + body[range.end..]
                        .bytes()
                        .take_while(|&b| b == b'\n')
                        .count();
                if let Some(rest) = without_comments(&body[range.start..end]) {
                    let kept = !runtime_trim(&rest).is_empty();
                    if kept {
                        scan_imports(&rest, &mut imports);
                    }
                    if containers == 0 {
                        text.push_str(&body[copied..range.start]);
                        if kept {
                            text.push_str(&rest);
                        }
                        copied = end;
                    }
                }
            }
            _ => {}
        }
    }
    scan_imports(&run, &mut imports);
    text.push_str(&body[copied..]);
    MemoryText { text, imports }
}
/// `raw` with every `<!-- … -->` removed, when it opens with a comment and
/// closes one; `None` for HTML the runtime keeps and does not read.
fn without_comments(raw: &str) -> Option<String> {
    if !(raw
        .trim_start_matches(frontmatter::is_js_space)
        .starts_with("<!--")
        && raw.contains("-->"))
    {
        return None;
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(open) = rest.find("<!--") {
        let Some(close) = rest[open + 4..].find("-->") else {
            break;
        };
        out.push_str(&rest[..open]);
        rest = &rest[open + 4 + close + 3..];
    }
    out.push_str(rest);
    Some(out)
}

/// Every `@token` that opens `run` or follows whitespace in it. A backslash
/// continues a token only before a space.
fn scan_imports(run: &str, out: &mut Vec<String>) {
    let mut previous: Option<char> = None;
    let mut at = 0;
    while let Some(c) = run[at..].chars().next() {
        if c == '@' && previous.is_none_or(char::is_whitespace) {
            let start = at + 1;
            let mut end = start;
            while let Some(d) = run[end..].chars().next() {
                if d == '\\' && run[end + 1..].starts_with(' ') {
                    end += 2;
                } else if d == '\\' || d.is_whitespace() {
                    break;
                } else {
                    end += d.len_utf8();
                }
            }
            out.push(run[start..end].to_string());
            previous = run[..end].chars().next_back();
            at = end;
            continue;
        }
        previous = Some(c);
        at += c.len_utf8();
    }
}

/// The path an import names, or `None` for a token the runtime does not read
/// as one.
fn import_target(written: &str) -> Option<String> {
    let path = written.split('#').next().unwrap_or_default();
    let path = path.replace("\\ ", " ");
    let first = path.chars().next()?;
    let accepted = first.is_ascii_alphanumeric()
        || matches!(first, '.' | '_' | '-')
        || path.starts_with("~/")
        || (first == '/' && path != "/");
    accepted.then_some(path)
}

/// The paths an import may name: as written, and for one ending in `.` or
/// `,`, without that character as well — Claude Code builds differ on which
/// one loads.
fn readings(path: &str) -> Vec<&str> {
    match path.strip_suffix(['.', ',']) {
        Some(bare) if !bare.is_empty() => vec![bare, path],
        _ => vec![path],
    }
}

/// `path` with `.` and `..` resolved lexically, or `None` above the root.
pub(crate) fn normalize(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            other => out.push(other),
        }
    }
    Some(out)
}

/// The body's first non-empty line, a heading's text in place of the line, and
/// `unnamed` for a body with none.
fn fallback_description(body: &str, unnamed: &str) -> String {
    let Some(line) = body.lines().map(runtime_trim).find(|l| !l.is_empty()) else {
        return unnamed.to_string();
    };
    let heading = line
        .strip_prefix('#')
        .map(|rest| rest.trim_start_matches('#'))
        .filter(|rest| rest.starts_with(char::is_whitespace))
        .map(runtime_trim)
        .filter(|text| !text.is_empty());
    cap(heading.unwrap_or(line), FALLBACK_DESCRIPTION_CAP, "...")
}

/// A text's length as the runtime measures one it cuts: UTF-16 code units, so
/// a character outside the Basic Multilingual Plane counts twice.
pub(crate) fn runtime_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `text` trimmed as the runtime's JavaScript `trim` trims it.
pub(crate) fn runtime_trim(text: &str) -> &str {
    text.trim_matches(frontmatter::is_js_space)
}

/// `text` cut as the runtime cuts it: past `limit` ([`runtime_len`]), the code
/// units before `marker`, then `marker`. A cut through a surrogate pair leaves
/// half a character, which reaches the model as U+FFFD.
fn cap(text: &str, limit: usize, marker: &str) -> String {
    if runtime_len(text) <= limit {
        return text.to_string();
    }
    let keep = limit - runtime_len(marker);
    let mut out: String = char::decode_utf16(text.encode_utf16().take(keep))
        .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    out.push_str(marker);
    out
}

fn present(root: &Path, names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| root.join(name))
        .filter(|path| path.is_file())
        .collect()
}

/// The commands the runtime registers under `.claude/commands/`, each with the
/// name `skillOverrides` knows it by: its directories below that one joined by
/// `:`, then its file name without `.md`. A directory holding a `SKILL.md`
/// registers that file alone, named by the directory.
fn commands(root: &Path) -> Result<Vec<(PathBuf, String)>> {
    let base = root.join(".claude/commands");
    let namespaced = |dir: &Path, leaf: &str| {
        let namespace: Vec<String> = dir
            .strip_prefix(&base)
            .into_iter()
            .flat_map(Path::components)
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        if namespace.is_empty() {
            leaf.to_string()
        } else {
            format!("{}:{leaf}", namespace.join(":"))
        }
    };
    let mut by_dir: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for path in discover(root, COMMAND_GLOB)? {
        let dir = path.parent().unwrap_or(&base).to_path_buf();
        by_dir.entry(dir).or_default().push(path);
    }
    let mut out = Vec::new();
    for (dir, files) in by_dir {
        let skill = files.iter().find(|file| {
            file.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("skill.md"))
        });
        match skill {
            Some(skill) => {
                let leaf = dir.file_name().unwrap_or_default().to_string_lossy();
                out.push((
                    skill.clone(),
                    namespaced(dir.parent().unwrap_or(&dir), &leaf),
                ));
            }
            None => {
                for file in files {
                    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
                    let name = namespaced(&dir, &stem);
                    out.push((file, name));
                }
            }
        }
    }
    Ok(out)
}

fn discover(root: &Path, pattern: &str) -> Result<Vec<PathBuf>> {
    let rooted = crate::glob_root::rooted(root, pattern)?;
    let mut out = Vec::new();
    for entry in glob::glob(&rooted).map_err(|e| Error::IoFailure {
        path: root.join(pattern),
        source: std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("glob: {e}")),
    })? {
        let path = entry.map_err(|e| Error::IoFailure {
            path: e.path().to_path_buf(),
            source: e.into(),
        })?;
        if path.is_file() {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, content) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        dir
    }

    /// A repository of its own, so no directory above the temp dir is read.
    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tree(files);
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        dir
    }

    fn loaded(files: &[(&str, &str)]) -> AlwaysLoaded {
        let dir = project(files);
        resolve(dir.path()).unwrap()
    }

    fn paths(loaded: &AlwaysLoaded) -> Vec<&str> {
        let mut paths: Vec<&str> = loaded.members.iter().map(|m| m.path.as_str()).collect();
        paths.sort();
        paths
    }

    fn chars_of(loaded: &AlwaysLoaded, path: &str) -> usize {
        loaded
            .members
            .iter()
            .find(|m| m.path == path)
            .unwrap_or_else(|| panic!("{path} is not a member: {:?}", loaded.members))
            .chars
    }

    fn unmeasured(loaded: &AlwaysLoaded) -> Vec<(&str, UnmeasuredReason)> {
        loaded
            .unmeasured
            .iter()
            .map(|u| (u.name.as_str(), u.reason))
            .collect()
    }

    #[test]
    fn wire_strings_are_the_serialised_form() {
        for kind in MemberKind::ALL {
            assert_eq!(serde_json::to_value(kind).unwrap(), kind.as_str());
        }
        for reason in UnmeasuredReason::ALL {
            assert_eq!(serde_json::to_value(reason).unwrap(), reason.as_str());
        }
    }

    #[test]
    fn both_claude_md_locations_load_and_agents_md_only_without_them() {
        let with = loaded(&[
            ("CLAUDE.md", "root\n"),
            (".claude/CLAUDE.md", "dot\n"),
            ("AGENTS.md", "agents\n"),
        ]);
        assert_eq!(paths(&with), [".claude/CLAUDE.md", "CLAUDE.md"]);
        let without = loaded(&[("AGENTS.md", "agents\n"), (".claude/AGENTS.md", "dot\n")]);
        assert_eq!(paths(&without), [".claude/AGENTS.md", "AGENTS.md"]);
    }

    #[test]
    fn agents_md_loads_only_where_no_level_holds_a_committed_claude_md() {
        let cases = [
            (
                vec![("CLAUDE.md", "root\n"), ("pkg/AGENTS.md", "pkg\n")],
                vec!["../CLAUDE.md"],
            ),
            (
                vec![("AGENTS.md", "root\n"), ("pkg/AGENTS.md", "pkg\n")],
                vec!["../AGENTS.md", "AGENTS.md"],
            ),
            (
                vec![("CLAUDE.local.md", "mine\n"), ("pkg/AGENTS.md", "pkg\n")],
                vec!["AGENTS.md"],
            ),
        ];
        for (files, expected) in cases {
            let dir = project(&files);
            let loaded = resolve(&dir.path().join("pkg")).unwrap();
            assert_eq!(paths(&loaded), expected, "{files:?}");
        }
    }

    // What Claude Code sent from a session started in a package: every
    // level up to the repository's top, nothing from a sibling, and above the
    // top memory files and rules, which are not the repository's to count.
    #[test]
    fn a_session_reads_its_directory_and_each_one_above_it_up_to_the_top() {
        let dir = tree(&[
            ("CLAUDE.md", "above\n"),
            (".claude/rules/above.md", "above\n"),
            ("repo/CLAUDE.md", "top\n"),
            ("repo/.claude/rules/top.md", "top\n"),
            (
                "repo/.claude/skills/top/SKILL.md",
                "---\ndescription: top\n---\n",
            ),
            (
                "repo/.claude/commands/top-cmd.md",
                "---\ndescription: top\n---\n",
            ),
            (
                "repo/.claude/agents/top.md",
                "---\nname: top\ndescription: top\n---\n",
            ),
            ("repo/packages/CLAUDE.md", "mid\n"),
            ("repo/packages/app/CLAUDE.md", "app\n"),
            ("repo/packages/app/.claude/rules/app.md", "app\n"),
            ("repo/packages/other/CLAUDE.md", "sibling\n"),
        ]);
        std::fs::create_dir(dir.path().join("repo/.git")).unwrap();
        let set = resolve(&dir.path().join("repo/packages/app")).unwrap();
        assert_eq!(
            paths(&set),
            [
                "../../.claude/agents/top.md",
                "../../.claude/commands/top-cmd.md",
                "../../.claude/rules/top.md",
                "../../.claude/skills/top/SKILL.md",
                "../../CLAUDE.md",
                "../CLAUDE.md",
                ".claude/rules/app.md",
                "CLAUDE.md",
            ]
        );
    }

    // A session in `packages/app`: the top's rule waiting on `paths:`
    // stayed out though the package's CLAUDE.md imported it, and the
    // package's such rule loaded once the top's CLAUDE.md imported it.
    #[test]
    fn memory_is_read_from_the_top_down_so_the_higher_level_decides_a_shared_file() {
        let scoped = "---\npaths: [\"src/**\"]\n---\nscoped\n";
        let held = project(&[
            (".claude/rules/scoped.md", scoped),
            ("packages/app/CLAUDE.md", "@../../.claude/rules/scoped.md\n"),
        ]);
        let set = resolve(&held.path().join("packages/app")).unwrap();
        assert_eq!(paths(&set), ["CLAUDE.md"]);
        let loaded = project(&[
            ("CLAUDE.md", "@packages/app/.claude/rules/scoped.md\n"),
            ("packages/app/.claude/rules/scoped.md", scoped),
        ]);
        let set = resolve(&loaded.path().join("packages/app")).unwrap();
        assert_eq!(paths(&set), ["../../CLAUDE.md", ".claude/rules/scoped.md"]);
    }

    // Claude Code listed the command, and the top's skill, beside a skill of
    // their name that waits on `paths:`.
    #[test]
    fn a_skill_waiting_on_paths_holds_no_name() {
        let waiting = "---\npaths: [\"src/**\"]\n---\nwaiting\n";
        let set = loaded(&[
            (".claude/skills/deploy/SKILL.md", waiting),
            (
                ".claude/commands/deploy.md",
                "---\ndescription: deploy\n---\n",
            ),
            (
                ".claude/skills/dup/SKILL.md",
                "---\ndescription: top\n---\n",
            ),
            ("app/.claude/skills/dup/SKILL.md", waiting),
        ]);
        assert_eq!(
            paths(&set),
            [".claude/commands/deploy.md", ".claude/skills/dup/SKILL.md"]
        );
    }

    #[test]
    fn a_repository_rooted_at_home_reads_agents_md_beside_the_user_s_memory() {
        let dir = project(&[("AGENTS.md", "agents\n"), (".claude/CLAUDE.md", "user\n")]);
        let home = std::fs::canonicalize(dir.path()).unwrap();
        assert_eq!(
            paths(&resolve_under(&home, Some(&home)).unwrap()),
            ["AGENTS.md"]
        );
        let elsewhere = home.join("elsewhere");
        assert_eq!(
            paths(&resolve_under(&home, Some(&elsewhere)).unwrap()),
            [".claude/CLAUDE.md"]
        );
    }

    #[test]
    fn the_home_directory_s_claude_is_the_user_s_and_nothing_is_listed_from_it_or_above() {
        let skill = |d: &str| format!("---\ndescription: {d}\n---\n");
        let files = [
            ("CLAUDE.md", "top\n".to_string()),
            (".claude/skills/top/SKILL.md", skill("top")),
            ("home/CLAUDE.md", "home\n".into()),
            ("home/.claude/CLAUDE.md", "user\n".into()),
            ("home/.claude/rules/user.md", "user rule\n".into()),
            ("home/.claude/skills/user/SKILL.md", skill("user")),
            ("home/.claude/output-styles/terse.md", "terse\n".into()),
            ("home/app/CLAUDE.md", "own\n".into()),
            ("home/app/.claude/skills/own/SKILL.md", skill("own")),
            (
                "home/app/.claude/settings.json",
                r#"{"outputStyle": "terse"}"#.into(),
            ),
        ];
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let dir = project(&files);
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let app = top.join("home/app");

        let at_home = resolve_under(&app, Some(&top.join("home"))).unwrap();
        assert_eq!(
            paths(&at_home),
            [
                "../../CLAUDE.md",
                "../CLAUDE.md",
                ".claude/skills/own/SKILL.md",
                "CLAUDE.md"
            ]
        );
        assert_eq!(at_home.unmeasured.len(), 1, "{:?}", at_home.unmeasured);

        let at_top = resolve_under(&app, Some(&top)).unwrap();
        assert_eq!(
            paths(&at_top),
            [
                "../../CLAUDE.md",
                "../.claude/CLAUDE.md",
                "../.claude/output-styles/terse.md",
                "../.claude/rules/user.md",
                "../.claude/skills/user/SKILL.md",
                "../CLAUDE.md",
                ".claude/skills/own/SKILL.md",
                "CLAUDE.md"
            ]
        );

        // A home off the way up is met by neither walk.
        let elsewhere = resolve_under(&app, Some(&top.join("elsewhere"))).unwrap();
        assert_eq!(
            paths(&elsewhere),
            paths(&resolve_under(&app, None).unwrap())
        );
        assert!(paths(&elsewhere).contains(&"../../.claude/skills/top/SKILL.md"));
    }

    #[test]
    fn a_git_file_ends_the_walk_as_a_git_directory_does() {
        let dir = tree(&[
            ("CLAUDE.md", "above\n"),
            ("worktree/.git", "gitdir: /elsewhere/.git/worktrees/w\n"),
            ("worktree/CLAUDE.md", "top\n"),
            ("worktree/app/CLAUDE.md", "app\n"),
        ]);
        let set = resolve(&dir.path().join("worktree/app")).unwrap();
        assert_eq!(paths(&set), ["../CLAUDE.md", "CLAUDE.md"]);
    }

    #[test]
    fn outside_any_repository_the_project_stands_alone() {
        let dir = tree(&[("CLAUDE.md", "above\n"), ("project/CLAUDE.md", "own\n")]);
        assert!(
            dir.path().ancestors().all(|d| !d.join(".git").exists()),
            "{} lies inside a repository; point TMPDIR outside one",
            dir.path().display()
        );
        let set = resolve(&dir.path().join("project")).unwrap();
        assert_eq!(paths(&set), ["CLAUDE.md"]);
    }

    // Claude Code read a package session's settings from the package alone: the
    // top's selected nothing and excluded nothing there, while the package's
    // reached every level.
    #[test]
    fn only_the_project_s_own_settings_apply_and_they_apply_at_every_level() {
        let dir = project(&[
            (
                ".claude/settings.json",
                r#"{"outputStyle": "top-style", "claudeMdExcludes": ["**/packages/CLAUDE.md"]}"#,
            ),
            (
                ".claude/output-styles/top.md",
                "---\nname: top-style\n---\ntop\n",
            ),
            ("CLAUDE.md", "top\n"),
            (
                ".claude/skills/top/SKILL.md",
                "---\ndescription: top\n---\n",
            ),
            ("packages/CLAUDE.md", "mid\n"),
        ]);
        let top = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(dir.path().join("packages/app/.claude")).unwrap();
        std::fs::write(
            dir.path().join("packages/app/.claude/settings.json"),
            serde_json::json!({
                "outputStyle": "top-style",
                "skillOverrides": {"top": "off"},
                "claudeMdExcludes": [top.join("CLAUDE.md")],
            })
            .to_string(),
        )
        .unwrap();
        let app = resolve(&dir.path().join("packages/app")).unwrap();
        assert_eq!(
            paths(&app),
            ["../../.claude/output-styles/top.md", "../CLAUDE.md"]
        );
        let at_top = resolve(dir.path()).unwrap();
        assert_eq!(
            paths(&at_top),
            [
                ".claude/output-styles/top.md",
                ".claude/skills/top/SKILL.md",
                "CLAUDE.md"
            ]
        );
    }

    // Claude Code kept one definition per name, the nearest level's, and
    // listed a skill over a command of its name whichever level held either.
    #[test]
    fn a_name_is_the_nearest_level_s_and_a_skill_s_name_hides_a_command() {
        let skill = |d: &str| format!("---\ndescription: {d}\n---\n");
        let agent = |d: &str| format!("---\nname: shared\ndescription: {d}\n---\n");
        let style = |d: &str| format!("---\nname: shared\n---\n{d}\n");
        let files = [
            (".claude/output-styles/shared.md", style("top")),
            (".claude/agents/shared.md", agent("top")),
            (".claude/skills/shared/SKILL.md", skill("top")),
            (".claude/commands/cmd.md", skill("top")),
            (".claude/skills/dup1/SKILL.md", skill("top")),
            (".claude/commands/dup3.md", skill("top")),
            ("packages/.claude/commands/cmd.md", skill("mid")),
            (
                "packages/app/.claude/settings.json",
                r#"{"outputStyle": "shared"}"#.into(),
            ),
            ("packages/app/.claude/output-styles/shared.md", style("app")),
            ("packages/app/.claude/agents/shared.md", agent("app")),
            ("packages/app/.claude/skills/shared/SKILL.md", skill("app")),
            ("packages/app/.claude/commands/dup1.md", skill("app")),
            ("packages/app/.claude/skills/dup2/SKILL.md", skill("app")),
            ("packages/app/.claude/commands/dup2.md", skill("app")),
            ("packages/app/.claude/skills/dup3/SKILL.md", skill("app")),
        ];
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let dir = project(&files);
        let set = resolve(&dir.path().join("packages/app")).unwrap();
        assert_eq!(
            paths(&set),
            [
                "../../.claude/skills/dup1/SKILL.md",
                "../.claude/commands/cmd.md",
                ".claude/agents/shared.md",
                ".claude/output-styles/shared.md",
                ".claude/skills/dup2/SKILL.md",
                ".claude/skills/dup3/SKILL.md",
                ".claude/skills/shared/SKILL.md",
            ]
        );
    }

    #[test]
    fn skill_overrides_and_precedence_use_the_directory_name() {
        for (key, mode, listed) in [
            ("deploy", "on", true),
            ("deploy", "off", true),
            ("deploy", "user-invocable-only", true),
            ("deploy", "name-only", true),
            ("deploy-staging", "off", false),
        ] {
            let settings = serde_json::json!({"skillOverrides": {key: mode}}).to_string();
            let dir = project(&[
                (".claude/settings.json", &settings),
                (
                    ".claude/skills/deploy-staging/SKILL.md",
                    "---\nname: deploy\ndescription: Deploy staging\n---\n",
                ),
                (
                    ".claude/commands/deploy-staging.md",
                    "---\ndescription: Shadowed command\n---\n",
                ),
            ]);
            let set = resolve(dir.path()).unwrap();
            let expected = if listed {
                vec![".claude/skills/deploy-staging/SKILL.md"]
            } else {
                vec![]
            };
            assert_eq!(paths(&set), expected, "{key}: {mode}");
        }
    }

    #[test]
    fn display_aliases_do_not_shadow_other_skill_directories() {
        for alias in ["b", "shared", "👩‍💻"] {
            let md = format!("---\nname: {alias}\ndescription: Other skill\n---\n");
            let dir = project(&[
                (
                    ".claude/skills/a/SKILL.md",
                    "---\nname: b\ndescription: Shared skill\n---\n",
                ),
                (".claude/skills/b/SKILL.md", &md),
                (
                    ".claude/commands/b.md",
                    "---\ndescription: Hidden command\n---\n",
                ),
            ]);
            let set = resolve(dir.path()).unwrap();
            assert_eq!(
                paths(&set),
                [".claude/skills/a/SKILL.md", ".claude/skills/b/SKILL.md"],
                "{alias:?}"
            );
        }
    }

    #[test]
    fn an_import_into_another_directory_of_the_repository_is_counted() {
        let dir = project(&[
            ("shared/conventions.md", "shared\n"),
            ("packages/app/CLAUDE.md", "@../../shared/conventions.md\n"),
        ]);
        let set = resolve(&dir.path().join("packages/app")).unwrap();
        assert_eq!(paths(&set), ["../../shared/conventions.md", "CLAUDE.md"]);
        assert!(set.unmeasured.is_empty(), "{:?}", set.unmeasured);
    }

    /// Verdicts of picomatch 4.0.7 with `{ dot: true }` — the matcher Claude
    /// Code compiles `claudeMdExcludes` with — on the patterns after
    /// its backslash-to-slash turn, over canonical absolute paths.
    const PICOMATCH_PATHS: &[&str] = &[
        "/r/CLAUDE.md",
        "/r/a/CLAUDE.md",
        "/r/a/b/CLAUDE.md",
        "/r/.claude/rules/x.md",
        "/r/.claude/rules/sub/y.md",
        "/r/.hidden/CLAUDE.md",
        "/r/docs/x.md",
        "/r/한 글/CLAUDE.md",
        "/r/My Drive (Work)/CLAUDE.md",
        "/r/{a,b}/CLAUDE.md",
        "/r/[slug]/CLAUDE.md",
        "/r/a+b@c/CLAUDE.md",
        "/r/claude.md",
        "/x/CLAUDE.md",
        "/r/x.txt",
        "/r/ab.md",
        "/r/a",
        "/r/docs",
        "/CLAUDE.md",
        "/r",
        "/r/[draft.md",
        "/r/s/CLAUDE.md",
        "/r/é",
        "/r/😀",
        "/r/CLAUDE.local.md",
        "/r/a\"b",
        "/r/]",
        "/r/[",
        "/r/a,b}",
        "/r/q/[[a]",
        "/r/a.",
        "/r/.h",
        "/r/x.md.bak",
        "/r/x.m-d",
    ];
    const PICOMATCH_VERDICTS: &[(&str, &[&str])] = &[
        ("/r/CLAUDE.md", &["/r/CLAUDE.md"]),
        (
            "/r/*/CLAUDE.md",
            &[
                "/r/a/CLAUDE.md",
                "/r/.hidden/CLAUDE.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/s/CLAUDE.md",
            ],
        ),
        (
            "/r/**/CLAUDE.md",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.hidden/CLAUDE.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/s/CLAUDE.md",
            ],
        ),
        (
            "**/CLAUDE.md",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.hidden/CLAUDE.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/x/CLAUDE.md",
                "/CLAUDE.md",
                "/r/s/CLAUDE.md",
            ],
        ),
        (
            "**/.claude/rules/**",
            &["/r/.claude/rules/x.md", "/r/.claude/rules/sub/y.md"],
        ),
        ("/r/.claude/rules/*.md", &["/r/.claude/rules/x.md"]),
        (
            "/r/**",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.claude/rules/x.md",
                "/r/.claude/rules/sub/y.md",
                "/r/.hidden/CLAUDE.md",
                "/r/docs/x.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/claude.md",
                "/r/x.txt",
                "/r/ab.md",
                "/r/a",
                "/r/docs",
                "/r",
                "/r/[draft.md",
                "/r/s/CLAUDE.md",
                "/r/é",
                "/r/😀",
                "/r/CLAUDE.local.md",
                "/r/a\"b",
                "/r/]",
                "/r/[",
                "/r/a,b}",
                "/r/q/[[a]",
                "/r/a.",
                "/r/.h",
                "/r/x.md.bak",
                "/r/x.m-d",
            ],
        ),
        (
            "/r/*",
            &[
                "/r/CLAUDE.md",
                "/r/claude.md",
                "/r/x.txt",
                "/r/ab.md",
                "/r/a",
                "/r/docs",
                "/r/[draft.md",
                "/r/é",
                "/r/😀",
                "/r/CLAUDE.local.md",
                "/r/a\"b",
                "/r/]",
                "/r/[",
                "/r/a,b}",
                "/r/a.",
                "/r/.h",
                "/r/x.md.bak",
                "/r/x.m-d",
            ],
        ),
        (
            "/r/a**/CLAUDE.md",
            &["/r/a/CLAUDE.md", "/r/a+b@c/CLAUDE.md"],
        ),
        ("*CLAUDE.md", &[]),
        ("CLAUDE.md", &[]),
        (
            "/r/{a,docs}/**",
            &[
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/docs/x.md",
                "/r/a",
                "/r/docs",
            ],
        ),
        (
            "/r/*.{md,txt}",
            &[
                "/r/CLAUDE.md",
                "/r/claude.md",
                "/r/x.txt",
                "/r/ab.md",
                "/r/[draft.md",
                "/r/CLAUDE.local.md",
            ],
        ),
        ("/r/{a,b}{.md,b.md}", &["/r/ab.md"]),
        (
            "/r/{a,b}/CLAUDE.md",
            &["/r/a/CLAUDE.md", "/r/{a,b}/CLAUDE.md"],
        ),
        ("/r/한 글/CLAUDE.md", &["/r/한 글/CLAUDE.md"]),
        ("/r/a+b@c/CLAUDE.md", &["/r/a+b@c/CLAUDE.md"]),
        ("/r/a\\b/CLAUDE.md", &["/r/a/b/CLAUDE.md"]),
        ("/r/a/**", &["/r/a/CLAUDE.md", "/r/a/b/CLAUDE.md", "/r/a"]),
        (
            "/r/a*/**",
            &["/r/a/CLAUDE.md", "/r/a/b/CLAUDE.md", "/r/a+b@c/CLAUDE.md"],
        ),
        ("**/docs/**", &["/r/docs/x.md", "/r/docs"]),
        ("/r/?", &["/r/a", "/r/é", "/r/]", "/r/["]),
        ("/r/??", &["/r/😀", "/r/a.", "/r/.h"]),
        ("/r?a", &[]),
        ("/r[^a]a", &[]),
        ("/r/[^a]", &["/r/é", "/r/]", "/r/["]),
        (
            "/r/[slug]/CLAUDE.md",
            &["/r/[slug]/CLAUDE.md", "/r/s/CLAUDE.md"],
        ),
        ("/r/[draft.md", &["/r/[draft.md"]),
        ("/r/[a-\u{ffff}]?", &["/r/😀", "/r/a."]),
        (
            "/r/a/**/***",
            &["/r/a/CLAUDE.md", "/r/a/b/CLAUDE.md", "/r/a"],
        ),
        ("/r/a/**/*", &["/r/a/CLAUDE.md", "/r/a/b/CLAUDE.md"]),
        ("/r/a/**/", &[]),
        (
            "/r/a/**/{*,x}",
            &["/r/a/CLAUDE.md", "/r/a/b/CLAUDE.md", "/r/a"],
        ),
        (
            "/r/**{CLAUDE.md,x.md}",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.claude/rules/x.md",
                "/r/.hidden/CLAUDE.md",
                "/r/docs/x.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/s/CLAUDE.md",
            ],
        ),
        (
            "/r/**/**/CLAUDE.md",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.hidden/CLAUDE.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/s/CLAUDE.md",
            ],
        ),
        (
            "/r/a/**/**{*,x}",
            &["/r/a/CLAUDE.md", "/r/a/b/CLAUDE.md", "/r/a"],
        ),
        (
            "**/***/CLAUDE.md",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.hidden/CLAUDE.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/x/CLAUDE.md",
                "/CLAUDE.md",
                "/r/s/CLAUDE.md",
            ],
        ),
        (
            "/r/{[,s],a}/CLAUDE.md",
            &["/r/a/CLAUDE.md", "/r/s/CLAUDE.md"],
        ),
        ("/r/[slug]/*.md", &["/r/[slug]/CLAUDE.md", "/r/s/CLAUDE.md"]),
        (
            "/r/CLAUDE{,.local}.md",
            &["/r/CLAUDE.md", "/r/CLAUDE.local.md"],
        ),
        ("/r/a/**/{,x}", &["/r/a"]),
        ("/r/a\"*", &["/r/a\"b"]),
        ("/r/a+*/CLAUDE.md", &["/r/a+b@c/CLAUDE.md"]),
        ("/r/*,b}", &["/r/a,b}"]),
        (
            "/r/{x,{a,docs}}/**",
            &[
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/docs/x.md",
                "/r/a",
                "/r/docs",
            ],
        ),
        ("/r/{docs/**,a/b/**}", &["/r/a/b/CLAUDE.md", "/r/docs/x.md"]),
        (
            "/r/{**,x}/CLAUDE.md",
            &[
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.hidden/CLAUDE.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/s/CLAUDE.md",
            ],
        ),
        (
            "/r/{x,**}",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.claude/rules/x.md",
                "/r/.claude/rules/sub/y.md",
                "/r/.hidden/CLAUDE.md",
                "/r/docs/x.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/claude.md",
                "/r/x.txt",
                "/r/ab.md",
                "/r/a",
                "/r/docs",
                "/r/[draft.md",
                "/r/s/CLAUDE.md",
                "/r/é",
                "/r/😀",
                "/r/CLAUDE.local.md",
                "/r/a\"b",
                "/r/]",
                "/r/[",
                "/r/a,b}",
                "/r/q/[[a]",
                "/r/a.",
                "/r/.h",
                "/r/x.md.bak",
                "/r/x.m-d",
            ],
        ),
        (
            "/r/{x,{a,b}**}",
            &[
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/ab.md",
                "/r/a",
                "/r/a\"b",
                "/r/a,b}",
                "/r/a.",
            ],
        ),
        (
            "/r/{a/**/CLAUDE.md,x}",
            &["/r/a/CLAUDE.md", "/r/a/b/CLAUDE.md"],
        ),
        ("/r/{a/**/,x}", &["/r/a"]),
        (
            "/r/{a/**/**/CLAUDE.md,x}",
            &["/r/a/CLAUDE.md", "/r/a/b/CLAUDE.md"],
        ),
        (
            "/r/{a/**/**,x}",
            &["/r/a/CLAUDE.md", "/r/a/b/CLAUDE.md", "/r/a"],
        ),
        (
            "./**/CLAUDE.md",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.hidden/CLAUDE.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/x/CLAUDE.md",
                "/CLAUDE.md",
                "/r/s/CLAUDE.md",
            ],
        ),
        ("/r/[]a]", &["/r/a", "/r/]"]),
        ("/r/[[a]", &["/r/a", "/r/["]),
        ("/r[/]a", &["/r/a"]),
        ("/r/[😀][😀]", &["/r/😀"]),
        (
            "/r/{**/CLAUDE.md,x}",
            &[
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.hidden/CLAUDE.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/s/CLAUDE.md",
            ],
        ),
        (
            "/r{/**/CLAUDE.md,x}",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.hidden/CLAUDE.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/s/CLAUDE.md",
            ],
        ),
        ("/r/*/[[a]", &[]),
        (
            "**.md",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.claude/rules/x.md",
                "/r/.claude/rules/sub/y.md",
                "/r/.hidden/CLAUDE.md",
                "/r/docs/x.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/claude.md",
                "/x/CLAUDE.md",
                "/r/ab.md",
                "/CLAUDE.md",
                "/r/[draft.md",
                "/r/s/CLAUDE.md",
                "/r/CLAUDE.local.md",
            ],
        ),
        (
            "./**",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.claude/rules/x.md",
                "/r/.claude/rules/sub/y.md",
                "/r/.hidden/CLAUDE.md",
                "/r/docs/x.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/claude.md",
                "/x/CLAUDE.md",
                "/r/x.txt",
                "/r/ab.md",
                "/r/a",
                "/r/docs",
                "/CLAUDE.md",
                "/r",
                "/r/[draft.md",
                "/r/s/CLAUDE.md",
                "/r/é",
                "/r/😀",
                "/r/CLAUDE.local.md",
                "/r/a\"b",
                "/r/]",
                "/r/[",
                "/r/a,b}",
                "/r/q/[[a]",
                "/r/a.",
                "/r/.h",
                "/r/x.md.bak",
                "/r/x.m-d",
            ],
        ),
        (
            "./**.md",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.claude/rules/x.md",
                "/r/.claude/rules/sub/y.md",
                "/r/.hidden/CLAUDE.md",
                "/r/docs/x.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/claude.md",
                "/x/CLAUDE.md",
                "/r/ab.md",
                "/CLAUDE.md",
                "/r/[draft.md",
                "/r/s/CLAUDE.md",
                "/r/CLAUDE.local.md",
            ],
        ),
        (
            "**/*.*",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.claude/rules/x.md",
                "/r/.claude/rules/sub/y.md",
                "/r/.hidden/CLAUDE.md",
                "/r/docs/x.md",
                "/r/한 글/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/{a,b}/CLAUDE.md",
                "/r/[slug]/CLAUDE.md",
                "/r/a+b@c/CLAUDE.md",
                "/r/claude.md",
                "/x/CLAUDE.md",
                "/r/x.txt",
                "/r/ab.md",
                "/CLAUDE.md",
                "/r/[draft.md",
                "/r/s/CLAUDE.md",
                "/r/CLAUDE.local.md",
                "/r/.h",
                "/r/x.md.bak",
                "/r/x.m-d",
            ],
        ),
        ("**/.*", &["/r/.h"]),
        ("**.md.bak", &["/r/x.md.bak"]),
        ("**.m-d", &[]),
    ];

    #[test]
    fn harnex_reads_its_dialect_as_picomatch_does() {
        let written: Vec<&str> = PICOMATCH_VERDICTS.iter().map(|(p, _)| *p).collect();
        let patterns = exclude_patterns(&serde_json::json!({ "claudeMdExcludes": written }));
        assert_eq!(patterns.len(), PICOMATCH_VERDICTS.len());
        for ((written, expected), pattern) in PICOMATCH_VERDICTS.iter().zip(&patterns) {
            let glob = ExcludeGlob::read(pattern);
            assert!(
                glob.regex.is_some(),
                "`{written}` is written in the dialect harnex reads"
            );
            let matched: Vec<&str> = PICOMATCH_PATHS
                .iter()
                .copied()
                .filter(|path| glob.matches(path))
                .collect();
            assert_eq!(&matched, expected, "`{written}`");
        }
        for unread in [
            "/r/{a}/CLAUDE.md",
            "/r/{a/CLAUDE.md",
            "/r/{a,{b,c}/CLAUDE.md",
            "/r/c{1..2}/CLAUDE.md",
            "/r/{a..c,x}/CLAUDE.md",
            "/r/{+a,b}/CLAUDE.md",
            "/r/{a,b}+/CLAUDE.md",
            "/r/[ab]+/CLAUDE.md",
            "/r/My Drive (Work)/CLAUDE.md",
            "/r/(a/CLAUDE.md",
            "/r/a)/CLAUDE.md",
            "/r/@(a|b)/CLAUDE.md",
            "/r/a|b/CLAUDE.md",
            "/r/\"a\"/CLAUDE.md",
            "/r/a.\"b\"/CLAUDE.md",
            "/r/a]\"b\"/CLAUDE.md",
            "/r/a}\"b\"/CLAUDE.md",
            "/r/a,\"b\"/CLAUDE.md",
            "/r/a+\"b\"/CLAUDE.md",
            "/r/a@\"b\"/CLAUDE.md",
            "/r/[\"b\"/CLAUDE.md",
            "/r/a\\b/CLAUDE.md",
            "/r/[a\\b]/CLAUDE.md",
            "/r/[[:alpha:]]/CLAUDE.md",
            "/r/[z-a]/CLAUDE.md",
            "/r/[^z-a]/CLAUDE.md",
            "!/r/CLAUDE.md",
            "./!/r/CLAUDE.md",
        ] {
            let glob = ExcludeGlob::read(unread);
            assert!(glob.regex.is_none(), "`{unread}`");
            assert!(glob.matches(unread), "`{unread}` still names itself");
        }
    }

    // Claude Code read an unclosed bracket as a literal one and applied every
    // other pattern in the list: picomatch compiles each on its own, and
    // compares the path with the pattern before any glob. harnex names a
    // pattern whose glob it cannot read instead of refusing the settings.
    #[test]
    fn a_pattern_outside_the_dialect_is_named_and_the_rest_still_apply() {
        let dir = project(&[
            ("CLAUDE.md", "memory\n"),
            (".claude/rules/[unclosed.md", "bracket\n"),
            (".claude/rules/draft.md", "draft\n"),
            (".claude/rules/(wip).md", "group\n"),
            (".claude/rules/plain.md", "plain\n"),
        ]);
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let bracket = format!("{}/.claude/rules/[unclosed.md", top.display());
        let extglob = format!("{}/.claude/rules/@(draft|wip).md", top.display());
        let verbatim = format!("{}/.claude/rules/(wip).md", top.display());
        let backslashed = format!("{}\\.claude\\rules\\plain.md", top.display());
        std::fs::write(
            dir.path().join(".claude/settings.json"),
            serde_json::json!({ "claudeMdExcludes": [bracket, &extglob, &verbatim, backslashed] })
                .to_string(),
        )
        .unwrap();
        let set = resolve(dir.path()).unwrap();
        assert_eq!(paths(&set), [".claude/rules/draft.md", "CLAUDE.md"]);
        assert_eq!(set.unread_excludes, [extglob, verbatim]);
    }

    #[cfg(unix)]
    #[test]
    fn a_pattern_whose_link_target_is_outside_the_dialect_is_named_as_written() {
        let dir = tree(&[
            ("real (x)/CLAUDE.md", "memory\n"),
            ("real (x)/.claude/rules/r.md", "rule\n"),
        ]);
        let top = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir(top.join("real (x)/.git")).unwrap();
        std::os::unix::fs::symlink(top.join("real (x)"), top.join("link")).unwrap();
        let written = format!("{}/link/.claude/rules/**", top.display());
        std::fs::write(
            top.join("real (x)/.claude/settings.json"),
            serde_json::json!({ "claudeMdExcludes": [&written] }).to_string(),
        )
        .unwrap();
        let set = resolve(&top.join("real (x)")).unwrap();
        assert_eq!(paths(&set), [".claude/rules/r.md", "CLAUDE.md"]);
        assert_eq!(set.unread_excludes, [written]);
    }

    // Claude Code skipped a rule named `a\b.md` for `**/.claude/rules/a/b.md`,
    // and loaded it with no exclude: the path's backslashes turn too.
    #[cfg(unix)]
    #[test]
    fn a_backslash_in_the_path_reads_as_a_slash() {
        let set = loaded(&[
            (
                ".claude/settings.json",
                r#"{"claudeMdExcludes": ["**/.claude/rules/a/b.md"]}"#,
            ),
            (".claude/rules/a\\b.md", "rule\n"),
        ]);
        assert!(set.members.is_empty(), "{:?}", set.members);
    }

    #[test]
    fn the_counted_text_is_the_text_the_runtime_injects() {
        // A removed comment block takes the line breaks after it, and the
        // whole text is trimmed — what the runtime sent for this file.
        let set = loaded(&[("CLAUDE.md", "\nfirst\n\n<!-- note -->\n\nsecond\n\n")]);
        assert_eq!(chars_of(&set, "CLAUDE.md"), "first\n\nsecond".len());
        // A file holding a comment reaches the model with `\n` line breaks;
        // one without keeps its `\r\n` — the runtime sent 29 and 32 here.
        let crlf = loaded(&[
            (
                "CLAUDE.md",
                "MARK_CRLF_A\r\n\r\n<!-- c -->\r\n\r\nMARK_CRLF_B\r\nline\r\n",
            ),
            (
                ".claude/CLAUDE.md",
                "MARK_CRLF2_A\r\nline\r\nMARK_CRLF2_B\r\n",
            ),
        ]);
        assert_eq!(chars_of(&crlf, "CLAUDE.md"), 29);
        assert_eq!(chars_of(&crlf, ".claude/CLAUDE.md"), 32);
    }

    #[test]
    fn a_member_counts_characters_not_bytes() {
        let set = loaded(&[("CLAUDE.md", "한국어 문장\n")]);
        assert_eq!(set.total_chars, "한국어 문장".chars().count());
    }

    #[test]
    fn frontmatter_and_top_level_comment_blocks_leave_the_text() {
        let text = read_memory(
            "a\n\n<!-- gone -->\n\n<!--\nalso gone\n-->\n\n<!-- gone --> kept\n\nb <!-- inline stays -->\n\n- item\n\n  <!-- listed stays -->\n\n> <!-- quoted stays -->\n\n<!-- gone after the list -->\n",
        )
        .text;
        assert!(!text.contains("gone"), "{text:?}");
        assert!(text.contains(" kept"), "{text:?}");
        assert!(text.contains("inline stays"), "{text:?}");
        assert!(text.contains("listed stays"), "{text:?}");
        assert!(text.contains("quoted stays"), "{text:?}");
        let set = loaded(&[("CLAUDE.md", "---\ntitle: x\n---\nbody\n")]);
        assert_eq!(chars_of(&set, "CLAUDE.md"), "body".len());
    }

    #[test]
    fn frontmatter_is_split_and_repaired_as_the_runtime_does() {
        let unclosed = "---\nA rule under a thematic break.\n\nbody\n";
        let set = loaded(&[
            ("CLAUDE.md", unclosed),
            (".claude/CLAUDE.md", "---\ntitle: a---\nbody\n"),
            (
                ".claude/rules/repaired.md",
                "---\npaths: **/*.ts\n---\nscoped once repaired\n",
            ),
            (
                ".claude/rules/listed.md",
                "---\npaths:\n  - **/*.ts\n---\nbeyond repair\n",
            ),
            (
                ".claude/rules/tabbed.md",
                "---\npaths:\n\t- \"src/**\"\n---\nscoped once untabbed\n",
            ),
        ]);
        assert_eq!(chars_of(&set, "CLAUDE.md"), unclosed.trim().len());
        assert_eq!(chars_of(&set, ".claude/CLAUDE.md"), "body".len());
        assert_eq!(
            paths(&set),
            [".claude/CLAUDE.md", ".claude/rules/listed.md", "CLAUDE.md"]
        );
        assert_eq!(
            chars_of(&set, ".claude/rules/listed.md"),
            "beyond repair".len()
        );
    }

    #[test]
    fn a_file_the_runtime_skips_loads_nothing_and_bad_bytes_are_replaced() {
        let oversized = "x".repeat(MEMORY_FILE_LIMIT as usize + 1);
        let at_limit = "y".repeat(SKILL_FILE_LIMIT as usize - "---\ndescription: z\n---\n".len());
        let dir = project(&[
            ("CLAUDE.md", "@big.md\n"),
            ("big.md", &oversized),
            (
                ".claude/skills/edge/SKILL.md",
                &format!("---\ndescription: z\n---\n{at_limit}"),
            ),
            (
                ".claude/skills/over/SKILL.md",
                &format!("---\ndescription: z\n---\n{at_limit}!"),
            ),
        ]);
        std::fs::write(dir.path().join(".claude/CLAUDE.md"), b"ok \xff\n").unwrap();
        let set = resolve(dir.path()).unwrap();
        assert_eq!(
            paths(&set),
            [
                ".claude/CLAUDE.md",
                ".claude/skills/edge/SKILL.md",
                "CLAUDE.md"
            ]
        );
        assert_eq!(
            chars_of(&set, ".claude/CLAUDE.md"),
            "ok \u{fffd}".chars().count()
        );
    }

    #[test]
    fn an_import_is_a_token_the_runtime_reads_as_one() {
        let set = loaded(&[
            (
                "CLAUDE.md",
                "@docs/start.md\n\nsee @docs/space.md here\n\n# @docs/heading.md\n\n\
                 See @docs/dot.md. later\n\n`@docs/span.md`\n\n```\n@docs/fence.md\n```\n\n    \
                 @docs/indented.md\n\nmail a@docs/mail.md\n\n(@docs/paren.md)\n\n\
                 <!-- @docs/comment.md -->\n\nsee @docs/sp\\ ace.md here\n\n@docs/missing.md\n\n\
                 @docs\n\nline one\n@docs/wrapped.md\n\n<div> @docs/html.md --></div>\n",
            ),
            ("docs/start.md", "x"),
            ("docs/space.md", "x"),
            ("docs/heading.md", "x"),
            ("docs/dot.md", "x"),
            ("docs/span.md", "x"),
            ("docs/fence.md", "x"),
            ("docs/indented.md", "x"),
            ("docs/mail.md", "x"),
            ("docs/paren.md", "x"),
            ("docs/comment.md", "x"),
            ("docs/sp ace.md", "x"),
            ("docs/wrapped.md", "x"),
            ("docs/html.md", "x"),
        ]);
        assert_eq!(
            paths(&set),
            [
                "CLAUDE.md",
                "docs/dot.md",
                "docs/heading.md",
                "docs/sp ace.md",
                "docs/space.md",
                "docs/start.md",
                "docs/wrapped.md"
            ]
        );
    }

    #[test]
    fn an_import_counts_every_file_it_names_whatever_its_bytes() {
        let dir = project(&[
            (
                "CLAUDE.md",
                "@a.MD\n\n@Makefile\n\n@a.toml\n\n@a.weirdext\n\n@a.mdx\n\n@latin1.md\n\n\
                 @a.png\n\n@docs\n\n@~/pic.png\n",
            ),
            ("a.MD", "x"),
            ("Makefile", "x"),
            ("a.toml", "x"),
            ("a.weirdext", "x"),
            ("a.mdx", "x"),
            ("docs/x.md", "x"),
        ]);
        std::fs::write(dir.path().join("latin1.md"), b"caf\xe9").unwrap();
        std::fs::write(dir.path().join("a.png"), b"\x89PNG\r\n\x1a\n\xff").unwrap();
        let set = resolve(dir.path()).unwrap();
        assert_eq!(
            paths(&set),
            [
                "CLAUDE.md",
                "Makefile",
                "a.MD",
                "a.mdx",
                "a.png",
                "a.toml",
                "a.weirdext",
                "latin1.md"
            ]
        );
        let latin1 = set.members.iter().find(|m| m.path == "latin1.md").unwrap();
        assert_eq!(latin1.chars, "caf\u{fffd}".chars().count());
        assert_eq!(
            unmeasured(&set),
            [("~/pic.png", UnmeasuredReason::OutsideProject)]
        );
    }

    #[test]
    fn an_import_ending_in_a_full_stop_or_a_comma_counts_every_reading_that_names_a_file() {
        let set = loaded(&[
            (
                "CLAUDE.md",
                "See @docs/dot.md. Then @docs/comma.md, and @docs/both.md.\n\n\
                 @docs/none.md,\n\nagain @docs/dot.md.\n",
            ),
            ("docs/dot.md", "dot\n\nsee @inner.md,\n"),
            ("docs/inner.md", "inner"),
            ("docs/comma.md", "comma"),
            ("docs/both.md", "both"),
            ("docs/both.md.", "as written"),
        ]);
        assert_eq!(
            paths(&set),
            [
                "CLAUDE.md",
                "docs/both.md",
                "docs/both.md.",
                "docs/comma.md",
                "docs/dot.md",
                "docs/inner.md"
            ]
        );
        let named: Vec<(&str, &str)> = set
            .punctuated_imports
            .iter()
            .map(|i| (i.file.as_str(), i.written.as_str()))
            .collect();
        assert_eq!(
            named,
            [
                ("CLAUDE.md", "docs/both.md."),
                ("CLAUDE.md", "docs/comma.md,"),
                ("CLAUDE.md", "docs/dot.md."),
                ("docs/dot.md", "inner.md,")
            ]
        );
        assert!(set.unmeasured.is_empty(), "{:?}", set.unmeasured);
    }

    #[test]
    fn a_punctuated_import_is_named_only_where_the_runtime_reads_a_reading() {
        let set = loaded(&[
            (
                ".claude/settings.json",
                r#"{"claudeMdExcludes": ["**/docs/excluded.md"]}"#,
            ),
            ("CLAUDE.md", "@docs/excluded.md, and @docs/read.md,\n"),
            ("docs/excluded.md", "excluded"),
            ("docs/read.md", "read"),
        ]);
        assert_eq!(paths(&set), ["CLAUDE.md", "docs/read.md"]);
        let named: Vec<&str> = set
            .punctuated_imports
            .iter()
            .map(|i| i.written.as_str())
            .collect();
        assert_eq!(named, ["docs/read.md,"]);
    }

    #[test]
    fn a_punctuated_import_outside_the_project_is_named_once() {
        let set = loaded(&[("CLAUDE.md", "@~/.claude/mine.md.\n\n@../../elsewhere.md,\n")]);
        assert_eq!(
            unmeasured(&set),
            [
                ("../../elsewhere.md,", UnmeasuredReason::OutsideProject),
                ("~/.claude/mine.md.", UnmeasuredReason::OutsideProject)
            ]
        );
        assert!(set.punctuated_imports.is_empty());
    }

    #[test]
    fn imports_reach_four_hops_and_load_a_file_once() {
        let set = loaded(&[
            ("CLAUDE.md", "@d/1.md\n\n@d/shared.md\n\n@d/empty.md\n"),
            (".claude/CLAUDE.md", "@../d/shared.md\n"),
            ("d/1.md", "@2.md\n"),
            ("d/2.md", "@3.md\n"),
            ("d/3.md", "@4.md\n"),
            ("d/4.md", "@5.md\n"),
            ("d/5.md", "five\n"),
            ("d/shared.md", "shared\n"),
            ("d/empty.md", "\n<!-- nothing -->\n"),
        ]);
        assert_eq!(
            paths(&set),
            [
                ".claude/CLAUDE.md",
                "CLAUDE.md",
                "d/1.md",
                "d/2.md",
                "d/3.md",
                "d/4.md",
                "d/shared.md"
            ]
        );
    }

    #[test]
    fn a_file_reached_again_at_a_shallower_hop_follows_its_imports_from_there() {
        let heavy = "h".repeat(500);
        let set = loaded(&[
            ("CLAUDE.md", "@a.md.\n\n@shared.md\n\n@b.md\n"),
            ("a.md", "@b.md\n"),
            ("b.md", "@c.md\n\n@~/mine.md\n"),
            ("c.md", "@shared.md\n"),
            ("shared.md", "@heavy.md\n"),
            ("heavy.md", &heavy),
        ]);
        assert_eq!(
            paths(&set),
            ["CLAUDE.md", "a.md", "b.md", "c.md", "heavy.md", "shared.md"]
        );
        assert_eq!(chars_of(&set, "heavy.md"), 500);
        assert_eq!(
            unmeasured(&set),
            [("~/mine.md", UnmeasuredReason::OutsideProject)]
        );
    }

    #[test]
    fn a_rule_loads_when_its_paths_scope_nothing_and_brings_its_imports() {
        let set = loaded(&[
            (".claude/rules/plain.md", "@../../docs/r.md\n"),
            (".claude/rules/sub/nested.md", "nested\n"),
            (".claude/rules/star.md", "---\npaths: \"**\"\n---\nstar\n"),
            (
                ".claude/rules/scoped.md",
                "---\npaths: \"src/**\"\n---\nscoped\n",
            ),
            (
                ".claude/rules/governed.md",
                "---\npaths: \"src/**\"\ngoverns: not a harnex shape\n---\nscoped\n",
            ),
            ("docs/r.md", "imported\n@ts-only.md\n"),
            (
                ".claude/rules/scoped-importer.md",
                "---\npaths: \"src/**\"\n---\n@../../docs/unscoped.md\n",
            ),
            ("docs/unscoped.md", "loads though its importer waits\n"),
            ("docs/ts-only.md", "---\npaths: \"**/*.ts\"\n---\nwaits\n"),
            ("CLAUDE.md", "@docs/memory-import.md\n"),
            (
                "docs/memory-import.md",
                "---\npaths: \"src/**\"\n---\nloads from CLAUDE.md\n",
            ),
        ]);
        // What the runtime sent: in a rule's tree every file answers to its own
        // `paths:`, and a file `CLAUDE.md` imports loads whatever it says.
        assert_eq!(
            paths(&set),
            [
                ".claude/rules/plain.md",
                ".claude/rules/star.md",
                ".claude/rules/sub/nested.md",
                "CLAUDE.md",
                "docs/memory-import.md",
                "docs/r.md",
                "docs/unscoped.md"
            ]
        );
        assert!(set.members.iter().any(|m| m.path == ".claude/rules/star.md"
            && m.kind == MemberKind::Rule
            && m.chars == "star".len()));
    }

    #[test]
    fn a_rule_imported_first_is_counted_once_as_the_import() {
        let set = loaded(&[
            ("CLAUDE.md", "@.claude/rules/r.md\n"),
            (".claude/rules/r.md", "rule\n"),
        ]);
        let rule: Vec<&Member> = set
            .members
            .iter()
            .filter(|m| m.path == ".claude/rules/r.md")
            .collect();
        assert_eq!(rule.len(), 1);
        assert_eq!(rule[0].kind, MemberKind::Import);
    }

    #[test]
    fn an_exclude_matches_the_absolute_path_and_a_relative_one_matches_nothing() {
        let dir = project(&[
            (
                "CLAUDE.md",
                "@docs/rel.md\n\n@docs/star.md\n\n@docs/spelled.md\n",
            ),
            ("docs/rel.md", "x"),
            ("docs/star.md", "x"),
            ("docs/spelled.md", "x"),
            (".claude/rules/abs.md", "x"),
            (
                ".claude/settings.local.json",
                r#"{"claudeMdExcludes": ["**/CLAUDE.md"]}"#,
            ),
        ]);
        let absolute = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::write(
            dir.path().join(".claude/settings.json"),
            serde_json::json!({ "claudeMdExcludes": [
                "docs/rel.md",
                "**/docs/star.md",
                format!("{}/.claude/rules/*.md", absolute.display()),
                format!("{}/docs/spelled.md", dir.path().display()),
            ]})
            .to_string(),
        )
        .unwrap();
        let set = resolve(dir.path()).unwrap();
        assert_eq!(paths(&set), ["CLAUDE.md", "docs/rel.md"]);
    }

    #[test]
    fn an_import_outside_the_project_is_named_and_not_counted() {
        let set = loaded(&[
            (
                "CLAUDE.md",
                "@~/.claude/mine.md\n\n@../../elsewhere.md\n\n@../../skipped.md\n\n\
                 @/etc/elsewhere.md\n\n@/\n",
            ),
            (
                ".claude/settings.json",
                r#"{"claudeMdExcludes": ["**/skipped.md"]}"#,
            ),
        ]);
        assert_eq!(paths(&set), ["CLAUDE.md"]);
        assert_eq!(
            unmeasured(&set),
            [
                ("../../elsewhere.md", UnmeasuredReason::OutsideProject),
                ("/etc/elsewhere.md", UnmeasuredReason::OutsideProject),
                ("~/.claude/mine.md", UnmeasuredReason::OutsideProject)
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_counted_where_its_content_lives() {
        use std::os::unix::fs::symlink;
        let rules = project(&[("shared.md", "shared rule\n")]);
        let file = project(&[("secret.md", "secret\n")]);
        let dir = project(&[
            ("CLAUDE.md", "@docs/import.md\n"),
            ("docs/local.md", "local\n"),
        ]);
        let root = dir.path();
        symlink(file.path().join("secret.md"), root.join("docs/import.md")).unwrap();
        std::fs::create_dir_all(root.join(".claude/rules")).unwrap();
        symlink(rules.path(), root.join(".claude/rules/shared")).unwrap();
        symlink("../../docs/local.md", root.join(".claude/rules/local.md")).unwrap();
        symlink("../CLAUDE.md", root.join(".claude/CLAUDE.md")).unwrap();
        let set = resolve(root).unwrap();
        assert_eq!(paths(&set), [".claude/rules/local.md", "CLAUDE.md"]);
        assert_eq!(
            unmeasured(&set),
            [
                (
                    ".claude/rules/shared/shared.md",
                    UnmeasuredReason::OutsideProject
                ),
                ("docs/import.md", UnmeasuredReason::OutsideProject),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_rule_is_excluded_by_its_rules_path_or_its_target() {
        use std::os::unix::fs::symlink;
        for (pattern, loads) in [
            ("**/.claude/rules/linked/*.md", 0),
            ("**/docs/target.md", 0),
            ("**/docs/elsewhere.md", 1),
        ] {
            let dir = project(&[
                ("docs/target.md", "rule\n"),
                (
                    ".claude/settings.json",
                    &serde_json::json!({ "claudeMdExcludes": [pattern] }).to_string(),
                ),
            ]);
            std::fs::create_dir_all(dir.path().join(".claude/rules")).unwrap();
            symlink("../../docs", dir.path().join(".claude/rules/linked")).unwrap();
            let set = resolve(dir.path()).unwrap();
            assert_eq!(set.members.len(), loads, "{pattern}: {:?}", set.members);
        }
    }

    #[test]
    fn the_selected_style_is_found_by_name_before_file_name() {
        let set = loaded(&[
            (".claude/settings.json", r#"{"outputStyle": "Terse"}"#),
            (
                ".claude/output-styles/x.md",
                "---\nname: Terse\n---\nby name <!-- kept -->\n",
            ),
            (".claude/output-styles/Terse.md", "by file name\n"),
        ]);
        assert_eq!(paths(&set), [".claude/output-styles/x.md"]);
        assert_eq!(
            chars_of(&set, ".claude/output-styles/x.md"),
            "by name <!-- kept -->".len()
        );

        let by_stem = loaded(&[
            (".claude/settings.json", r#"{"outputStyle": "Terse"}"#),
            (".claude/output-styles/other.md", "another style\n"),
            (".claude/output-styles/team/Terse.md", "by file name\n"),
        ]);
        assert_eq!(paths(&by_stem), [".claude/output-styles/team/Terse.md"]);

        let local_is_theirs = loaded(&[
            (".claude/settings.json", r#"{"outputStyle": "Terse"}"#),
            (
                ".claude/settings.local.json",
                r#"{"outputStyle": "Explanatory"}"#,
            ),
            (".claude/output-styles/Terse.md", "by file name\n"),
        ]);
        assert_eq!(paths(&local_is_theirs), [".claude/output-styles/Terse.md"]);

        let renamed = loaded(&[
            (".claude/settings.json", r#"{"outputStyle": "Terse"}"#),
            (
                ".claude/output-styles/Terse.md",
                "---\nname: Concise\n---\nbody\n",
            ),
        ]);
        assert!(renamed.members.is_empty(), "{:?}", renamed.members);

        let unshipped = loaded(&[
            (".claude/settings.json", r#"{"outputStyle": "Explanatory"}"#),
            (".claude/output-styles/other.md", "another style\n"),
        ]);
        assert_eq!(
            unmeasured(&unshipped),
            [("Explanatory", UnmeasuredReason::NotInProject)]
        );
        let built_in = loaded(&[(".claude/settings.json", r#"{"outputStyle": "default"}"#)]);
        assert!(built_in.members.is_empty() && built_in.unmeasured.is_empty());
    }

    #[test]
    fn a_listing_entry_counts_the_text_the_runtime_lists() {
        let long = "x".repeat(2000);
        let set = loaded(&[
            (
                ".claude/skills/both/SKILL.md",
                "---\nname: both\ndescription: \"  Deploy  \"\nwhen_to_use: on release\n---\nbody\n",
            ),
            (
                ".claude/skills/numbered/SKILL.md",
                "---\ndescription: 42\n---\nbody line\n",
            ),
            (
                ".claude/skills/hidden/SKILL.md",
                "---\nname: hidden\ndescription: x\ndisable-model-invocation: \"yes\"\n---\nbody\n",
            ),
            (
                ".claude/skills/conditional/SKILL.md",
                "---\ndescription: x\npaths: \"src/**\"\n---\nbody\n",
            ),
            (
                ".claude/skills/bare/SKILL.md",
                "---\nname: bare\n---\n\n# Heading text\n\nmore\n",
            ),
            (".claude/skills/empty/SKILL.md", "---\nname: empty\n---\n"),
            (
                ".claude/skills/listed/SKILL.md",
                "---\ndescription: Ship\nwhen_to_use:\n  - tagging\n  - releasing\n---\n",
            ),
            (
                ".claude/skills/long/SKILL.md",
                &format!("---\nname: long\ndescription: {long}\n---\nbody\n"),
            ),
            (
                ".claude/skills/emoji/SKILL.md",
                &format!("---\ndescription: {}\n---\nbody\n", "😀".repeat(1000)),
            ),
            (".claude/commands/sub/run.md", "first line\nsecond\n"),
            (".claude/commands/blank.md", ""),
            (
                ".claude/agents/named.md",
                "---\nname: named\ndescription: Reviews\\n\\nthings\n---\nbody\n",
            ),
            (
                ".claude/agents/nameless.md",
                "---\ndescription: Unlisted\n---\nbody\n",
            ),
            (
                ".claude/agents/dashed.md",
                "---\nname: -dashed\ndescription: Unlisted\n---\nbody\n",
            ),
        ]);
        assert_eq!(
            chars_of(&set, ".claude/skills/both/SKILL.md"),
            "Deploy - on release".len()
        );
        assert_eq!(
            chars_of(&set, ".claude/skills/bare/SKILL.md"),
            "Heading text".len()
        );
        assert_eq!(
            chars_of(&set, ".claude/skills/empty/SKILL.md"),
            "Skill".len()
        );
        assert_eq!(chars_of(&set, ".claude/skills/numbered/SKILL.md"), 2);
        assert_eq!(
            chars_of(&set, ".claude/skills/listed/SKILL.md"),
            "Ship - tagging,releasing".len()
        );
        assert_eq!(
            chars_of(&set, ".claude/skills/long/SKILL.md"),
            LISTING_ENTRY_CAP
        );
        // 1,535 code units keep 767 emoji and half of the next.
        assert_eq!(chars_of(&set, ".claude/skills/emoji/SKILL.md"), 767 + 2);
        assert_eq!(
            chars_of(&set, ".claude/commands/sub/run.md"),
            "first line".len()
        );
        assert_eq!(
            chars_of(&set, ".claude/commands/blank.md"),
            "Custom command".len()
        );
        assert_eq!(
            chars_of(&set, ".claude/agents/named.md"),
            "Reviews\n\nthings".len()
        );
        for absent in [
            ".claude/skills/hidden/SKILL.md",
            ".claude/skills/conditional/SKILL.md",
            ".claude/agents/nameless.md",
            ".claude/agents/dashed.md",
        ] {
            assert!(!paths(&set).contains(&absent), "{absent}");
        }
    }

    #[test]
    fn the_committed_listing_cap_replaces_the_default() {
        let entry = |settings: &str| {
            let set = loaded(&[
                (".claude/settings.json", settings),
                (
                    ".claude/skills/s/SKILL.md",
                    "---\ndescription: abcdefghijklmnop\n---\n",
                ),
            ]);
            chars_of(&set, ".claude/skills/s/SKILL.md")
        };
        assert_eq!(entry(r#"{"skillListingMaxDescChars": 10}"#), 10);
        assert_eq!(entry(r#"{"skillListingMaxDescChars": 0}"#), 16);
        assert_eq!(entry("{}"), 16);
    }

    #[test]
    fn a_listing_entry_follows_the_committed_overrides_and_is_listed_once() {
        // What the runtime sent: `off` and `user-invocable-only` leave the
        // listing, `name-only` lists no description, a command is overridden by
        // its `:`-joined name, and one agent name registers once.
        let set = loaded(&[
            (
                ".claude/settings.json",
                r#"{"skillOverrides": {"big": "off", "terse": "name-only",
                    "uio": "user-invocable-only", "sub:run": "off", "kept": "on"}}"#,
            ),
            (
                ".claude/skills/big/SKILL.md",
                "---\ndescription: big\n---\n",
            ),
            (
                ".claude/skills/terse/SKILL.md",
                "---\ndescription: terse\n---\n",
            ),
            (
                ".claude/skills/uio/SKILL.md",
                "---\ndescription: uio\n---\n",
            ),
            (
                ".claude/skills/kept/SKILL.md",
                "---\ndescription: kept\n---\n",
            ),
            (
                ".claude/commands/sub/run.md",
                "---\ndescription: run\n---\n",
            ),
            (".claude/commands/run.md", "---\ndescription: top\n---\n"),
            (
                ".claude/commands/packed/SKILL.md",
                "---\ndescription: packed\n---\n",
            ),
            (
                ".claude/commands/packed/extra.md",
                "---\ndescription: extra\n---\n",
            ),
            (
                ".claude/agents/a.md",
                "---\nname: dup\ndescription: first\n---\n",
            ),
            (
                ".claude/agents/b.md",
                "---\nname: dup\ndescription: second, longer\n---\n",
            ),
            (
                ".claude/agents/colon.md",
                "---\nname: 리뷰어\u{ff1a}코드\ndescription: unregistered\n---\n",
            ),
        ]);
        assert_eq!(
            paths(&set),
            [
                ".claude/agents/a.md",
                ".claude/commands/packed/SKILL.md",
                ".claude/commands/run.md",
                ".claude/skills/kept/SKILL.md"
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_file_reached_through_a_link_is_read_where_it_lives() {
        use std::os::unix::fs::symlink;
        let dir = project(&[
            ("shared/rules/common.md", "common\n\n@./style.md\n"),
            ("shared/rules/style.md", "style\n"),
            (
                ".claude/skills/deploy/SKILL.md",
                "---\ndescription: deploy\n---\n",
            ),
        ]);
        let root = dir.path();
        std::fs::create_dir_all(root.join(".claude/rules")).unwrap();
        symlink(
            "../../shared/rules/common.md",
            root.join(".claude/rules/common.md"),
        )
        .unwrap();
        symlink("deploy", root.join(".claude/skills/ship")).unwrap();
        let set = resolve(root).unwrap();
        assert_eq!(
            paths(&set),
            [
                ".claude/rules/common.md",
                ".claude/skills/deploy/SKILL.md",
                "shared/rules/style.md"
            ]
        );
    }

    #[test]
    fn a_description_from_the_body_is_its_first_line_cut_to_a_hundred() {
        assert_eq!(fallback_description("\n\n## Title\nnext", "Skill"), "Title");
        assert_eq!(fallback_description("#tag line", "Skill"), "#tag line");
        assert_eq!(fallback_description("", "Skill"), "Skill");
        let cut = fallback_description(&"y".repeat(150), "Skill");
        assert_eq!(cut.chars().count(), FALLBACK_DESCRIPTION_CAP);
        assert!(cut.ends_with("..."));
        let emoji = fallback_description(&"😀".repeat(60), "Skill");
        assert_eq!(emoji, format!("{}\u{fffd}...", "😀".repeat(48)));
    }

    #[test]
    fn the_repair_quotes_only_an_unquoted_value_holding_an_indicator() {
        // `broken` fails the first parse; every other line is one the repair
        // must leave as it is, or quote, for the whole block to parse right.
        let fields = fields(
            "broken: a: \"b\"\nsingle: a: 'b'\nquoted: 'q: r'\nlist: [\"src/**\", x]\n\
             alias: [*x]\ncommented: [a, b] # c\nclosing: - a ]\nplain: text",
        );
        let text = |key: &str| fields.get(key).and_then(|v| v.as_str());
        assert_eq!(text("broken"), Some("a: \"b\""));
        assert_eq!(text("single"), Some("a: 'b'"));
        assert_eq!(text("quoted"), Some("q: r"));
        assert!(
            fields.get("list").is_some_and(Value::is_sequence),
            "{fields:?}"
        );
        assert_eq!(text("alias"), Some("[*x]"));
        assert_eq!(text("commented"), Some("[a, b] # c"));
        assert_eq!(text("closing"), Some("- a ]"));
        assert_eq!(text("plain"), Some("text"));
    }

    #[test]
    fn a_flag_is_set_the_ways_the_runtime_spells_it() {
        let read = |yaml: &str| fields(yaml).get("f").and_then(flag);
        for set in [
            "f: true",
            "f: \"true\"",
            "f: \"Yes\"",
            "f: \"on\"",
            "f: 1",
            "f: ON",
        ] {
            assert_eq!(read(set), Some(true), "{set}");
        }
        for unset in ["f: false", "f: \"no\"", "f: 0", "f: Off"] {
            assert_eq!(read(unset), Some(false), "{unset}");
        }
        for neither in ["f: [true]", "f: maybe", "f: 2", "g: true"] {
            assert_eq!(read(neither), None, "{neither}");
        }
    }

    #[test]
    fn the_budget_holds_at_its_limit_and_names_the_largest_member_past_it() {
        let dir = project(&[("CLAUDE.md", "12345\n"), (".claude/CLAUDE.md", "1\n")]);
        let set = resolve(dir.path()).unwrap();
        assert_eq!(set.total_chars, 6);
        assert!(over_budget(&set, 6, dir.path()).is_none());
        let finding = over_budget(&set, 5, dir.path()).unwrap();
        assert_eq!(finding.slug, "always-loaded-over-budget");
        assert_eq!(finding.location.path, dir.path().join("CLAUDE.md"));
    }

    #[test]
    fn a_punctuated_import_is_an_advisory_naming_a_spelling_every_build_reads_alike() {
        let dir = project(&[("CLAUDE.md", "See @docs/x.md.\n"), ("docs/x.md", "x")]);
        let set = resolve(dir.path()).unwrap();
        let findings = punctuation_findings(&set, dir.path());
        assert_eq!(findings.len(), 1, "{findings:?}");
        let finding = &findings[0];
        assert_eq!(finding.slug, "always-loaded-import-punctuated");
        assert!(!finding.severity.fails_gate());
        assert_eq!(finding.location.path, dir.path().join("CLAUDE.md"));
        assert!(
            finding.message.contains("`@docs/x.md.`"),
            "{}",
            finding.message
        );
        let hint = finding.hint.as_deref().unwrap();
        assert!(
            hint.contains("whitespace") && hint.contains("backticks"),
            "{hint}"
        );
        let plain = project(&[("CLAUDE.md", "See @docs/x.md here.\n"), ("docs/x.md", "x")]);
        let set = resolve(plain.path()).unwrap();
        assert!(punctuation_findings(&set, plain.path()).is_empty());
    }

    #[test]
    fn a_largest_member_above_the_project_is_located_where_it_lies() {
        let dir = project(&[("CLAUDE.md", "12345\n"), ("app/CLAUDE.md", "1\n")]);
        let app = dir.path().join("app");
        let set = resolve(&app).unwrap();
        let finding = over_budget(&set, 5, &app).unwrap();
        assert_eq!(finding.location.path, dir.path().join("CLAUDE.md"));
    }
}
