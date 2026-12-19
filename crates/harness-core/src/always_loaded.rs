//! # always_loaded — the text a repository puts into every Claude Code session
//!
//! Part of every session's context is assembled from files a repository
//! commits: its memory files and what they import, the rules that carry no
//! scope, the output style its settings select, and one listing entry per
//! skill, command and agent. [`resolve`] reads that set as the Claude Code
//! documentation describes it and counts what each member contributes, so a
//! budget can be held over the whole set rather than over one rule file at a
//! time ([`over_budget`]). [`resolve_with_reads`] counts, the same way, what
//! each instruction a read of a file loads adds on top of it.
//!
//! The reading mirrors what the pages state. Where a page is silent it takes
//! the reading that counts what may load, since an under-count is the false
//! pass the budget exists to catch, and keeps that reading simple, so the
//! project's own budget means the same count across Claude Code builds:
//!
//! - A session reads its own directory and each one above it up to the
//!   repository's top, with its own directory's settings alone ([`levels`]).
//!   The home directory's `.claude/` is the user's, and nothing in it is
//!   counted. An agent or output style defined at two levels
//!   is the nearest one's, as the sub-agents and output-styles pages say.
//!   Every skill and command at every level is listed: the skills page keeps
//!   a nested skill of another's name available and says only which of a
//!   skill and a command of one name runs, and no page leaves a skill waiting
//!   on `paths:` out of the listing.
//! - `CLAUDE.md` and `.claude/CLAUDE.md` both load; `AGENTS.md` and
//!   `.claude/AGENTS.md` load in their place at every level when no level
//!   holds either ([`reads_agents_md`]).
//! - A file loads only as a regular file, decoded as UTF-8 with invalid bytes
//!   replaced, and a `CLAUDE.md`, or an `AGENTS.md` read in its place, only
//!   within [`CLAUDE_MD_LIMIT`], the 4 MiB the memory page names for one. It
//!   names no such skip for a rule, an import, a skill, command, agent or
//!   output style, so each counts whatever its size. The cut the page names
//!   for a file that loads on demand is another limit, which
//!   `rule-cut-when-loaded` reports for a rule.
//! - Frontmatter is split as [`frontmatter::split`] reads it; without it the
//!   whole file is body. YAML that does not parse yields no keys, as the
//!   memory, skills, output-styles and sub-agents pages say: such a rule loads
//!   as if it had no `paths:`, a skill is listed by its body, an output style
//!   is found by its file name, and an agent, which has no `name`, is skipped.
//! - A memory file counts when any route may load it at launch: `CLAUDE.md`,
//!   a rule under `.claude/rules/` whose `paths:` scopes nothing
//!   (`validate::path_globs::declares_scope`), and every file an import
//!   reaches, whatever its `paths:` says. The memory page documents only that
//!   a `CLAUDE.md` loads what it imports; a rule's imports, and a scoped file
//!   one imports, count all the same, which for a budget is the safe
//!   direction. Whether a file reached along two routes loads twice is not
//!   documented, and harnex counts it once, under the first route that loads
//!   it.
//! - A `CLAUDE.md` or `AGENTS.md` loses the comments of each top-level HTML
//!   block that opens with one, as the memory page says of block-level
//!   comments in CLAUDE.md files, and keeps the text around them. A block that
//!   held nothing but comments goes with the blank lines after it, which is
//!   what the runtime records injecting where the page is silent. An inline
//!   comment, one inside a list or a quote, and every comment in a rule or an
//!   import stay: the page names no other file or form whose comments go, and
//!   for a budget counting them is the safe direction.
//! - `@path` imports a file wherever the token after an `@` names one, outside
//!   the code spans and fenced code blocks the memory page says import
//!   parsing skips; a path wrapped in quotes, which it says imports nothing,
//!   is not read, nor is a token after an `@` inside those quotes. The page
//!   says nothing of the
//!   character before the `@`, of the path's first character, or of HTML
//!   comments and indented code, so an `@` after any character, a path opening
//!   with any character, and a token in a comment or indented code all count:
//!   for a budget that is the safe direction, and backticks keep a mention
//!   out. It resolves against
//!   the directory the importing file's content lives in, a link's target
//!   included, and reaches [`MAX_IMPORT_HOPS`] deep; every file any route
//!   reaches within that depth counts. The page names no file type an import
//!   refuses, so every file one names counts, read as any memory file is; a
//!   build that leaves a binary file out loads less, and for a budget that
//!   over-count is the safe direction.
//! - A path ending in `.` or `,` is read both without that character and as
//!   written, and every reading that names a file counts, because the page
//!   does not say whether the character ends the sentence or the path. For a
//!   budget the over-count is the safe direction: an under-count is the false
//!   pass the budget exists to catch. Each such import is named in
//!   `punctuated_imports`, and [`punctuation_findings`] gives a spelling both
//!   readings take alike.
//! - `claudeMdExcludes` removes a memory file whose absolute path it matches —
//!   a rule's path under `.claude/rules/` or its link target — and a relative
//!   pattern matches nothing. The pages show literal paths, `*` within a
//!   segment and `**` across segments; harnex reads that dialect
//!   ([`Excludes`]), excluding less where the pages are silent. A pattern
//!   outside it is named in `unread_excludes` and excludes nothing, so the
//!   files it names are counted.
//! - The output style is the body of the file whose `name`, or else, for a
//!   file declaring none, whose file name is `outputStyle`, comments included.
//! - A skill or command lists `description` — else its body's whole first
//!   non-empty line — and ` - when_to_use`, cut to [`LISTING_ENTRY_CAP`] and
//!   escaped as the listing shows it ([`escaped`]), unless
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

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use serde::Serialize;
use yaml_serde::{Mapping, Value};

use crate::departure::Departure;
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

/// The longest path Linux opens, in bytes, the largest such limit among the
/// platforms harnex ships for (macOS's is 1,024). A token is measured as
/// written, before a `#` cuts it, `\ ` becomes a space, or `.`, `..` and
/// empty segments collapse it, and one longer than this is not read, so a run
/// of `@` with no whitespace costs at most this much per `@`. A token that
/// names a file only once one of those shortens it is missed: telling which
/// would cost each `@` the length of the text after it, so the miss is the
/// price of the bound, paid only by an import written thousands of bytes
/// long.
const PATH_MAX_BYTES: usize = 4096;

/// Characters a listing entry's text is cut to, the last an ellipsis — unless
/// the committed settings set `skillListingMaxDescChars`. The skills page
/// gives the number and not the unit; counted in code points, a cut keeps no
/// fewer characters than in UTF-16 units, which for a budget is the safe
/// direction.
pub const LISTING_ENTRY_CAP: usize = 1536;

/// Bytes past which the runtime skips a `CLAUDE.md` whole: "Claude Code skips
/// a CLAUDE.md file over 4 MiB". An `AGENTS.md` read as project instructions
/// is skipped alike, since the page lists the places it "differs from a
/// `CLAUDE.md`" and size is not among them. The page's other sentence, "skips
/// a file over 4 MiB", does not say which files, so no other file is skipped
/// by size — for a budget the over-count is the safe direction.
pub const CLAUDE_MD_LIMIT: u64 = 4_194_304;

/// The settings a project commits.
pub(crate) const SETTINGS_FILE: &str = ".claude/settings.json";

/// Commands and output styles are read from every directory below their root.
const COMMAND_GLOB: &str = ".claude/commands/**/*.md";
const OUTPUT_STYLE_GLOB: &str = ".claude/output-styles/**/*.md";

/// The rules a level holds, each read as a memory file is.
pub(crate) const RULE_GLOB: &str = <RuleValidator<'static> as SurfaceValidator<'static>>::GLOB;

/// The definitions a level holds beside its rules, whose text names no import.
pub(crate) const DEFINITION_GLOBS: [&str; 4] = [
    <SkillValidator<'static> as SurfaceValidator<'static>>::GLOB,
    COMMAND_GLOB,
    <AgentValidator<'static> as SurfaceValidator<'static>>::GLOB,
    OUTPUT_STYLE_GLOB,
];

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
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
pub struct Unmeasured {
    pub kind: MemberKind,
    /// The import as written, the style's name, or the file's project path.
    pub name: String,
    pub reason: UnmeasuredReason,
}

/// An import whose path ends in `.` or `,` and names a file under either
/// reading, with or without that character. The memory page does not say
/// which one loads, so each reading that names a file is counted.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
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
    /// `claudeMdExcludes` patterns outside the dialect harnex reads: each
    /// excludes nothing here, so a memory file one of them names is counted.
    pub unread_excludes: Vec<String>,
    /// Imports counted under both readings of a path ending in `.` or `,`.
    pub punctuated_imports: Vec<PunctuatedImport>,
}

/// Read the set a session started in `project`, the directory `harness.toml`
/// lives in, loads from the repository it lies in.
pub fn resolve(project: &Path) -> Result<AlwaysLoaded> {
    Ok(resolve_with_reads(&Checkout::here(project)?, &[])?.0)
}

/// Where a tree's files are read, and where the absolute paths its text and
/// its excludes hold name them: one directory, but for a copy read in a
/// repository's place.
#[derive(Clone)]
struct Place {
    read_at: PathBuf,
    named_at: PathBuf,
}

impl Place {
    /// The absolute path that names the file read at `path`.
    fn named(&self, path: &Path) -> PathBuf {
        moved(path, &self.read_at, &self.named_at)
    }

    /// Where the file the absolute path `path` names is read.
    fn read(&self, path: &Path) -> PathBuf {
        moved(path, &self.named_at, &self.read_at)
    }
}

/// `path` as it lies once the tree at `from` stands at `to`; a path outside
/// that tree stays.
pub(crate) fn moved(path: &Path, from: &Path, to: &Path) -> PathBuf {
    match path.strip_prefix(from) {
        Ok(below) => to.join(below),
        Err(_) => path.to_path_buf(),
    }
}

/// A project to read as a session started in it would.
pub(crate) struct Checkout {
    /// The directory `harness.toml` lives in, canonical.
    pub(crate) project: PathBuf,
    /// The user's home directory, canonical, as it lies beside `project`.
    home: Option<PathBuf>,
    place: Place,
}

impl Checkout {
    /// The project in the directory `project`.
    pub(crate) fn here(project: &Path) -> Result<Self> {
        let project = canonical_root(project)?;
        Ok(Self {
            home: home(),
            place: Place {
                read_at: project.clone(),
                named_at: project.clone(),
            },
            project,
        })
    }

    /// The project in the directory `project` of `copy`, which holds files of
    /// the repository at `top` and is read as if it stood there: an exclude,
    /// an import and the user's home directory that name a place in the
    /// repository name the copy's. Each is canonical.
    pub(crate) fn copied(project: PathBuf, copy: &Path, top: &Path) -> Self {
        Self {
            project,
            home: home().map(|home| moved(&home, top, copy)),
            place: Place {
                read_at: copy.to_path_buf(),
                named_at: top.to_path_buf(),
            },
        }
    }

    /// Whether a session started here reads `AGENTS.md`, as far as the
    /// repository decides it: over its own levels, by the files it commits.
    pub(crate) fn reads_agents_md(&self) -> bool {
        reads_agents_md(
            &levels(&self.project),
            CLAUDE_MEMORY_NAMES,
            self.home.as_deref(),
        )
    }
}

/// The set [`resolve`] reads for `checkout`, and what each of `reads` adds to
/// it: an instruction that loads once a session reads a file it governs — a
/// rule, whatever its `paths:` scopes, or a memory file — counted as a member
/// is, with every file its imports reach, less each file the set already
/// counts.
pub(crate) fn resolve_with_reads(
    checkout: &Checkout,
    reads: &[(PathBuf, MemberKind)],
) -> Result<(AlwaysLoaded, Vec<Vec<Member>>)> {
    let project = &checkout.project;
    let home = checkout.home.as_deref();
    let levels = levels(project);
    // The home directory's `.claude/` is the user's: its memory, rules,
    // skills, commands, agents and output styles are not the repository's.
    let user_dir = home.map(|home| home.join(".claude"));
    let definitions: Vec<&Path> = levels
        .iter()
        .copied()
        .filter(|level| Some(*level) != home)
        .collect();
    let settings = ProjectSettings::read(project, checkout.place.clone());
    let top = levels.last().expect("a project is its own first level");
    let mut walk = Walk::new(top, project, &settings);

    let own = |path: &PathBuf| user_dir.as_ref().is_none_or(|dir| !path.starts_with(dir));
    let names = memory_names(reads_agents_md(&levels, CLAUDE_MEMORY_NAMES, home));
    for level in levels.iter().rev() {
        for path in present(level, names).into_iter().filter(own) {
            walk.memory_file(&path, MemberKind::Memory, 0);
        }
        for path in discover(level, RULE_GLOB)?.into_iter().filter(own) {
            walk.memory_file(&path, MemberKind::Rule, 0);
        }
    }
    if let Some(name) = &settings.output_style {
        walk.output_style(name, &definitions)?;
    }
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

    // Each read is walked on its own from what launch counted, so what one
    // read adds never hides what another adds.
    let added = reads
        .iter()
        .map(|(path, kind)| {
            let mut read = Walk::new(top, project, &settings);
            read.counted = walk.counted.clone();
            read.on_read = true;
            read.memory_file(path, *kind, 0);
            read.loaded.into_iter().map(|file| file.member).collect()
        })
        .collect();

    let Walk {
        loaded,
        unmeasured,
        punctuated,
        ..
    } = walk;
    let mut members: Vec<Member> = loaded.into_iter().map(|file| file.member).collect();
    members.sort_by(|a, b| b.chars.cmp(&a.chars).then_with(|| a.path.cmp(&b.path)));
    let set = AlwaysLoaded {
        total_chars: members.iter().map(|m| m.chars).sum(),
        members,
        unmeasured: unmeasured.into_iter().collect(),
        unread_excludes: settings.excludes.unread.clone(),
        punctuated_imports: punctuated.into_iter().collect(),
    };
    Ok((set, added))
}

/// What `reads` put into a session beyond what `held` put there, in the order
/// they load: each memory file with every file its imports reach, canonical,
/// with its text as the runtime injects it — the body past its frontmatter,
/// trimmed, and a `CLAUDE.md`'s or `AGENTS.md`'s without its top-level comment
/// blocks. That is the text a transcript records a window receiving for the
/// file, so where the reading here departs from the runtime's, a file that
/// entered reads as one that did not, and never the other way round.
///
/// `project` is the directory whose settings apply, and both lists hold paths
/// under the repository it lies in.
pub(crate) fn injected(
    project: &Path,
    held: &[(PathBuf, MemberKind)],
    reads: &[(PathBuf, MemberKind)],
) -> Result<Vec<(PathBuf, String)>> {
    let Checkout { project, place, .. } = Checkout::here(project)?;
    let settings = ProjectSettings::read(&project, place);
    let top = checkout_top(&project).unwrap_or(&project);
    let mut walk = Walk::new(top, &project, &settings);
    walk.on_read = true;
    for (path, kind) in held {
        walk.memory_file(path, *kind, 0);
    }
    let held = walk.loaded.len();
    for (path, kind) in reads {
        walk.memory_file(path, *kind, 0);
    }
    Ok(walk
        .loaded
        .into_iter()
        .skip(held)
        .map(|file| (file.target, file.text))
        .collect())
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
/// alone. A linked worktree whose top has no `.claude/skills` loads the main
/// checkout's, and the worktrees page says the same of `.claude/agents` and
/// `.claude/commands`; that is another checkout's tree, and is not counted.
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
/// [`SESSION_CLAUDE_NAMES`] in each directory [`session_levels`] names, since
/// the memory walk does not stop where the repository does.
pub(crate) fn machine_reads_agents_md(project: &Path, home: Option<&Path>) -> bool {
    reads_agents_md(&session_levels(project), SESSION_CLAUDE_NAMES, home)
}

/// `project` and every directory above it but the filesystem root, which the
/// memory page says Claude Code skips when it checks parent directories,
/// nearest first.
fn session_levels(project: &Path) -> Vec<&Path> {
    project
        .ancestors()
        .filter(|dir| *dir == project || dir.parent().is_some())
        .collect()
}

fn memory_names(reads_agents_md: bool) -> &'static [&'static str] {
    if reads_agents_md {
        AGENTS_MEMORY_NAMES
    } else {
        CLAUDE_MEMORY_NAMES
    }
}

/// [`Checkout::reads_agents_md`] for the project at `project`.
pub(crate) fn project_reads_agents_md(project: &Path) -> bool {
    reads_agents_md(&levels(project), CLAUDE_MEMORY_NAMES, home().as_deref())
}

/// The memory files a session started at `project` reads from that
/// directory at launch.
pub(crate) fn memory_files(project: &Path) -> Vec<PathBuf> {
    present(project, memory_names(project_reads_agents_md(project)))
}

/// The finding a set over `max_chars` is, located at its largest member.
///
/// With `base`, the `[validate] budget_base` ref, it gates only where the set
/// has grown past what it held when `HEAD` left that ref, which is read only
/// for a set over the budget.
pub fn over_budget(
    loaded: &AlwaysLoaded,
    max_chars: usize,
    root: &Path,
    base: Option<&str>,
) -> Result<Option<Finding>> {
    let Some(first) = loaded
        .members
        .first()
        .filter(|_| loaded.total_chars > max_chars)
    else {
        return Ok(None);
    };
    let (severity, against) = match base {
        None => (Severity::Major, String::new()),
        Some(base) => {
            let then = Departure::of(root, base, &HashSet::new())?;
            let (held, _) = then.measured(|checkout| resolve_with_reads(checkout, &[]))?;
            let held = held.total_chars;
            match loaded.total_chars > held {
                true => (
                    Severity::Major,
                    format!(", and over the {held} held at `{base}`"),
                ),
                false => (
                    Severity::Minor,
                    format!(", though not over the {held} held at `{base}`"),
                ),
            }
        }
    };
    // A member above the project is written `../`; below a relative root there
    // is nothing to climb lexically, and the joined path names the same file.
    let at = root.join(&first.path);
    let largest: Vec<String> = loaded
        .members
        .iter()
        .take(5)
        .map(|m| format!("{} {}", m.path, m.chars))
        .collect();
    Ok(Some(Finding {
        slug: "always-loaded-over-budget".into(),
        severity,
        location: Location::file(normalize(&at).unwrap_or(at)),
        message: format!(
            "{} characters load into every session, over max_chars={max_chars}{against}; \
             largest of {}: {}",
            loaded.total_chars,
            loaded.members.len(),
            largest.join(", ")
        ),
        hint: Some(
            "scope detail to the files it governs with `paths:`, or move it to a file read \
             on demand — every character here is paid on every turn. Move or delete whole \
             statements: one shortened to fit costs every reader its meaning. `harnex \
             validate always-loaded` lists each member."
                .into(),
        ),
    }))
}

/// One advisory finding per import counted under both of its readings,
/// located at the file that writes it, naming a spelling both readings take
/// alike.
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
                    "`@{}` ends in punctuation the memory page does not place — as part of the \
                     path or after it — so every reading that names a file is counted",
                    import.written
                ),
                hint: Some(
                    "separate the path from the punctuation with whitespace if the file is meant \
                     to load, or wrap the import in backticks if it only mentions the file; \
                     both readings then take it alike"
                        .into(),
                ),
            }
        })
        .collect()
}

/// `claudeMdExcludes` as the memory page describes it: patterns matched
/// against the absolute path of a memory file, with the project root as the
/// runtime sees it — resolved through links — so a relative pattern matches
/// nothing. Only a pattern in the dialect the pages show applies
/// ([`in_dialect`], [`glob_matches`]).
pub(crate) struct Excludes {
    place: Place,
    patterns: Vec<String>,
    /// Patterns, as written, outside the dialect: each excludes nothing here,
    /// whatever it excludes in a session.
    unread: Vec<String>,
}

impl Excludes {
    /// The patterns the committed project settings declare.
    pub(crate) fn read(root: &Path) -> Result<Self> {
        let place = Place {
            read_at: root.to_path_buf(),
            named_at: canonical_root(root)?,
        };
        Ok(ProjectSettings::read(root, place).excludes)
    }

    /// Whether the runtime skips the memory file at `path`, reached under the
    /// place this was read for. A rule is matched at its path under
    /// `.claude/rules/` and at its link target, as the page says for a rule
    /// reached through a link; any other memory file at the path it was
    /// reached by.
    pub(crate) fn matches(&self, path: &Path, kind: MemberKind) -> bool {
        let target = match kind {
            MemberKind::Rule => std::fs::canonicalize(path).ok(),
            _ => None,
        };
        std::iter::once(path).chain(target.as_deref()).any(|path| {
            let candidate = self.place.named(path);
            let candidate = candidate.to_string_lossy();
            self.patterns
                .iter()
                .any(|pattern| glob_matches(pattern, &candidate))
        })
    }
}

/// Whether `pattern` keeps to the dialect the memory and large-codebases pages
/// show: literal text, `*` within a path segment and `**` across segments. A
/// `?`, a bracket or brace expression, an extglob, a backslash or a leading
/// `!` lies outside it. No page says how Claude Code reads one, so such a
/// pattern excludes nothing here and the files it names are counted, which
/// for a budget is the safe direction.
fn in_dialect(pattern: &str) -> bool {
    !pattern.starts_with('!')
        && !pattern.contains(['?', '[', ']', '{', '}', '\\'])
        && !["*(", "+(", "@(", "!("]
            .iter()
            .any(|open| pattern.contains(open))
}

/// Whether the absolute `path` matches `pattern`, written in the dialect. A
/// `**` segment matches any run of segments, none and dot-named ones included,
/// as the pages' `**/packages/web/**` skipping the rules under that package's
/// `.claude/` shows; `*` matches any run of characters within one segment.
/// Where the pages are silent this excludes less, leaving a file counted: a
/// `*` takes no empty segment, and none that begins with `.` unless the
/// pattern's segment does.
fn glob_matches(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('/').collect();
    let path: Vec<&str> = path.split('/').collect();
    segments_match(&pattern, &path)
}

fn segments_match(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| segments_match(rest, &path[skip..])),
        Some((glob, rest)) => path.split_first().is_some_and(|(name, below)| {
            segment_matches(glob, name) && segments_match(rest, below)
        }),
    }
}

fn segment_matches(glob: &str, name: &str) -> bool {
    if !glob.contains('*') {
        return glob == name;
    }
    if name.is_empty() || (name.starts_with('.') && !glob.starts_with('.')) {
        return false;
    }
    let mut pieces = glob.split('*');
    let first = pieces.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let pieces: Vec<&str> = pieces.collect();
    let (last, middle) = pieces
        .split_last()
        .expect("a glob holding `*` has text after it, empty or not");
    for piece in middle {
        match rest.find(piece) {
            Some(at) => rest = &rest[at + piece.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// The `claudeMdExcludes` patterns `settings` declares.
fn exclude_patterns(settings: &serde_json::Value) -> Vec<String> {
    settings
        .get("claudeMdExcludes")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .map(str::to_string)
        .collect()
}

/// The `claudeMdExcludes` patterns `settings` declares outside the dialect
/// harnex reads ([`in_dialect`]).
pub(crate) fn unread_excludes(settings: &serde_json::Value) -> Vec<String> {
    exclude_patterns(settings)
        .into_iter()
        .filter(|pattern| !in_dialect(pattern))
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
    /// The settings the project at `root` commits, its excludes matched as
    /// `place` names its files.
    fn read(root: &Path, place: Place) -> Self {
        // Settings that are absent or not JSON select nothing; the malformed
        // file is `validate.settings`' finding.
        let value = std::fs::read_to_string(root.join(SETTINGS_FILE))
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok());
        let output_style = value
            .as_ref()
            .and_then(|v| v.get("outputStyle"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let (patterns, unread) = value
            .as_ref()
            .map(exclude_patterns)
            .unwrap_or_default()
            .into_iter()
            .partition(|pattern| in_dialect(pattern));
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
        Self {
            output_style,
            listing_cap,
            skill_overrides,
            excludes: Excludes {
                place,
                patterns,
                unread,
            },
        }
    }
}

fn canonical_root(root: &Path) -> Result<PathBuf> {
    std::fs::canonicalize(root).map_err(|source| Error::IoFailure {
        path: root.to_path_buf(),
        source,
    })
}

/// A member the walk counted, with the text it counts.
struct LoadedFile {
    member: Member,
    /// Canonical.
    target: PathBuf,
    text: String,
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
    /// walked at: a file's imports reach as far as its shallowest route lets
    /// them.
    seen: HashMap<PathBuf, usize>,
    /// Canonical paths of memory files already counted: a file counts once,
    /// under the first route that loads it.
    counted: HashSet<PathBuf>,
    /// Memory files already read as a kind: read again as that kind and no
    /// deeper than [`Self::seen`] records, a file decides nothing new, so a
    /// file named many times is read once rather than once per name.
    examined: BTreeSet<(PathBuf, MemberKind)>,
    /// Canonical paths of skills and commands already listed, and agent names
    /// already registered: a file reached twice is listed once, and an agent
    /// name is the nearest level's.
    listed: HashSet<PathBuf>,
    agents: HashSet<String>,
    loaded: Vec<LoadedFile>,
    /// Ordered as the result lists them, which also makes each insert a
    /// lookup rather than a scan of everything named so far.
    unmeasured: BTreeSet<Unmeasured>,
    punctuated: BTreeSet<PunctuatedImport>,
    /// Whether a rule loads whatever its `paths:` scopes: the walk counts what
    /// a read of a file the rule covers brings in.
    on_read: bool,
}

impl<'a> Walk<'a> {
    fn new(top: &'a Path, project: &'a Path, settings: &'a ProjectSettings) -> Self {
        Self {
            top,
            project,
            excludes: &settings.excludes,
            listing_cap: settings.listing_cap,
            overrides: &settings.skill_overrides,
            seen: HashMap::new(),
            counted: HashSet::new(),
            examined: BTreeSet::new(),
            listed: HashSet::new(),
            agents: HashSet::new(),
            loaded: Vec::new(),
            unmeasured: BTreeSet::new(),
            punctuated: BTreeSet::new(),
            on_read: false,
        }
    }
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
        self.unmeasured.insert(Unmeasured { kind, name, reason });
    }

    /// Count `text` for the file reached at `path` whose content is at
    /// `target`, or name it where that content lies outside the project.
    fn admit(&mut self, kind: MemberKind, path: &Path, target: &Path, text: &str) -> bool {
        let name = self.relative(path);
        if !target.starts_with(self.top) {
            self.unmeasured(kind, name, UnmeasuredReason::OutsideProject);
            return false;
        }
        self.loaded.push(LoadedFile {
            member: Member {
                kind,
                path: name,
                chars: text.chars().count(),
            },
            target: target.to_path_buf(),
            text: text.to_owned(),
        });
        true
    }

    /// A memory file and what it imports, and whether the runtime reads it:
    /// not excluded, and for a `CLAUDE.md` or the project instructions,
    /// within [`CLAUDE_MD_LIMIT`]. It counts once, on the first route that
    /// may load it: a rule only where its `paths:` scopes nothing or the walk
    /// is a read's, `CLAUDE.md` and an import always. Its imports resolve
    /// against the directory its content lives in, and are followed whether
    /// or not the file itself loads; reached again at a shallower hop than
    /// before, they are followed again from there.
    fn memory_file(&mut self, path: &Path, kind: MemberKind, depth: usize) -> bool {
        if self.excludes.matches(path, kind) {
            return false;
        }
        let limit = (kind == MemberKind::Memory
            || path.file_name() == Some(std::ffi::OsStr::new("CLAUDE.md")))
        .then_some(CLAUDE_MD_LIMIT);
        let Some(target) = locate(path, limit) else {
            return false;
        };
        let walked = self
            .seen
            .get(&target)
            .is_some_and(|&walked| walked <= depth);
        if walked && self.examined.contains(&(target.clone(), kind)) {
            return true;
        }
        let Some(source) = load(&target) else {
            return false;
        };
        self.examined.insert((target.clone(), kind));
        let read = read_memory(&source.body, kind == MemberKind::Memory);
        let text = runtime_trim(&read.text);
        let loads = kind != MemberKind::Rule
            || self.on_read
            || !path_globs::declares_scope(source.fields.get("paths"));
        if loads && !text.is_empty() && self.counted.insert(target.clone()) {
            self.admit(kind, path, &target, text);
        }
        if walked {
            return true;
        }
        self.seen.insert(target.clone(), depth);
        if !target.starts_with(self.top) || depth == MAX_IMPORT_HOPS {
            return true;
        }
        let from = target.parent().unwrap_or(self.top).to_path_buf();
        for written in &read.imports {
            self.import(path, &from, written, depth + 1);
        }
        true
    }

    /// One import `importer` writes, under every reading of it: the token
    /// after each `@` in the run, each read with and without a trailing `.` or
    /// `,` ([`readings`]). A reading inside the project loads as a memory
    /// file. The import is named once, by its first token with a reading that
    /// reaches out, and in `punctuated` for each token with two readings that
    /// names a file.
    fn import(&mut self, importer: &Path, from: &Path, written: &Written, depth: usize) {
        let mut outside = None;
        for (token, readings) in written.imports() {
            let mut names_a_file = false;
            for reading in &readings {
                if reading.starts_with("~/") {
                    outside.get_or_insert(token);
                    continue;
                }
                let Some(path) = normalize(&from.join(reading)) else {
                    continue;
                };
                let path = self.excludes.place.read(&path);
                if path.starts_with(self.top) {
                    names_a_file |= self.memory_file(&path, MemberKind::Import, depth);
                } else if outside.is_none() && !self.excludes.matches(&path, MemberKind::Import) {
                    outside = Some(token);
                }
            }
            if names_a_file && readings.len() > 1 {
                self.punctuated.insert(PunctuatedImport {
                    file: self.relative(importer),
                    written: token.to_string(),
                });
            }
        }
        if let Some(token) = outside {
            self.unmeasured(
                MemberKind::Import,
                token.to_string(),
                UnmeasuredReason::OutsideProject,
            );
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
            let Some((target, source)) = read(&path, None) else {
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
        let Some((target, source)) = read(path, None) else {
            return;
        };
        let entry = match kind {
            MemberKind::Agent => agent_entry(&source.fields)
                .filter(|(name, _)| self.agents.insert(name.clone()))
                .map(|(_, entry)| entry),
            _ => {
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

/// A file's frontmatter keys and body, split by [`frontmatter::split`].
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
/// over `limit` bytes where its kind has one, or unreadable.
fn read(path: &Path, limit: Option<u64>) -> Option<(PathBuf, Source)> {
    let target = locate(path, limit)?;
    let source = load(&target)?;
    Some((target, source))
}

/// The content's canonical path for `path`, as [`read`] finds it, without
/// reading the content.
fn locate(path: &Path, limit: Option<u64>) -> Option<PathBuf> {
    let target = std::fs::canonicalize(path).ok()?;
    let metadata = std::fs::metadata(&target).ok()?;
    (metadata.is_file() && limit.is_none_or(|limit| metadata.len() <= limit)).then_some(target)
}

/// The content at a path [`locate`] found.
fn load(target: &Path) -> Option<Source> {
    let bytes = std::fs::read(target).ok()?;
    Some(Source::parse(&String::from_utf8_lossy(&bytes)))
}

/// Frontmatter keys, and none where the YAML does not parse or is not a
/// mapping.
fn fields(yaml: &str) -> Mapping {
    match yaml_serde::from_str::<Value>(yaml) {
        Ok(Value::Mapping(fields)) => fields,
        _ => Mapping::new(),
    }
}

/// A skill's or command's listing text, or `None` where it is not listed at
/// launch.
fn invocable_entry(source: &Source, kind: MemberKind, listing_cap: usize) -> Option<String> {
    let fields = &source.fields;
    if fields.get("disable-model-invocation").and_then(flag) == Some(true) {
        return None;
    }
    Some(escaped(&cap(&listed(source, kind), listing_cap)))
}

/// The text a `SKILL.md` lists before the runtime cuts it, as the listing
/// shows it ([`escaped`]), whether or not the skill is listed at launch.
pub(crate) fn skill_listing_text(text: &str) -> String {
    escaped(&listed(&Source::parse(text), MemberKind::Skill))
}

/// `text` with `<` and `>` written `&lt;` and `&gt;`, as the skills page says
/// Claude Code displays them in `description` and `when_to_use`. The listing
/// is cut first and escaped after, which counts no less than the reverse.
fn escaped(text: &str) -> String {
    text.replace('<', "&lt;").replace('>', "&gt;")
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
    imports: Vec<Written>,
}

/// A run of text without whitespace that holds an `@`, from the first `@`
/// whose token is read, and where each such `@` sits in it. Every token is a
/// suffix of the run, so the run is kept once rather than once per `@`.
struct Written {
    text: String,
    ats: Vec<usize>,
}

impl Written {
    /// The token after each `@`, the first `@`'s first, with where that `@`
    /// sits in the run.
    fn tokens(&self) -> impl Iterator<Item = (usize, &str)> {
        self.ats.iter().map(|&at| (at, &self.text[at + 1..]))
    }

    /// Each token that imports, with the paths it may name ([`readings`]).
    fn imports(&self) -> Vec<(&str, Vec<String>)> {
        let mut imports = Vec::new();
        // Where the quotes a token opened close: an `@` before it sits inside
        // them and opens no import.
        let mut quoted_until = 0;
        for (at, token) in self.tokens() {
            if at < quoted_until {
                continue;
            }
            // Wrapped in quotes as written, the token imports nothing, whatever
            // a `#` in it would cut, and its quotes close where the run ends.
            if readings(token).1 {
                break;
            }
            let Some(target) = import_target(token) else {
                continue;
            };
            let (readings, wrapped) = readings(&target);
            if wrapped {
                // The `#` that cut the token closed these quotes.
                quoted_until = at + 1 + token.find('#').unwrap_or(token.len());
            }
            let readings = readings.into_iter().map(str::to_string).collect();
            imports.push((token, readings));
        }
        imports
    }
}

/// Every path a memory file's text may import, as written against the
/// directory its content lives in.
pub(crate) fn imported_paths(text: &str) -> Vec<String> {
    read_memory(&Source::parse(text).body, false)
        .imports
        .iter()
        .flat_map(Written::imports)
        .flat_map(|(_, readings)| readings)
        .filter(|path| !path.starts_with("~/"))
        .collect()
}

/// `body` as the runtime injects it, and the imports it names. With
/// `strip_comments`, each top-level HTML block that opens with a comment
/// loses its comments ([`without_comments`]), and one that held nothing else
/// leaves with the blank lines after it.
fn read_memory(body: &str, strip_comments: bool) -> MemoryText {
    let mut text = String::with_capacity(body.len());
    let mut copied = 0usize;
    let mut containers = 0usize;
    let mut in_fence = false;
    let mut run = String::new();
    let mut imports = Vec::new();
    for (event, range) in Parser::new_ext(body, Options::empty()).into_offset_iter() {
        if let Event::Text(chunk) = &event
            && !in_fence
        {
            run.push_str(chunk);
            continue;
        }
        scan_imports(&run, &mut imports);
        run.clear();
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_))) => in_fence = true,
            Event::End(TagEnd::CodeBlock) => in_fence = false,
            Event::Html(html) | Event::InlineHtml(html) => scan_imports(&html, &mut imports),
            Event::Start(Tag::BlockQuote(_) | Tag::List(_)) => containers += 1,
            Event::End(TagEnd::BlockQuote(_) | TagEnd::List(_)) => containers -= 1,
            Event::Start(Tag::HtmlBlock) if strip_comments && containers == 0 => {
                if let Some(rest) = without_comments(&body[range.clone()]) {
                    text.push_str(&body[copied..range.start]);
                    copied = range.end;
                    match runtime_trim(&rest).is_empty() {
                        true => copied += blank_lines(&body[copied..]),
                        false => text.push_str(&rest),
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

/// Bytes of the whitespace-only lines `text` opens with.
fn blank_lines(text: &str) -> usize {
    text.split_inclusive('\n')
        .take_while(|line| runtime_trim(line).is_empty())
        .map(str::len)
        .sum()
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

/// The token after every `@` in `run`, whatever precedes the `@`. A token runs
/// to the next whitespace, and a backslash continues it only before a space,
/// so every `@` between two such stops ends its token at the same place: each
/// stretch is scanned once and kept as one [`Written`]. An `@` whose token
/// would pass [`PATH_MAX_BYTES`] is not read.
fn scan_imports(run: &str, out: &mut Vec<Written>) {
    let mut start = 0;
    let mut ats = Vec::new();
    let mut index = 0;
    while let Some(c) = run[index..].chars().next() {
        if c == '\\' && run[index + 1..].starts_with(' ') {
            index += 2;
        } else if c == '\\' || c.is_whitespace() {
            keep_written(&run[start..index], &mut ats, out);
            index += c.len_utf8();
            start = index;
        } else {
            if c == '@' {
                ats.push(index - start);
            }
            index += c.len_utf8();
        }
    }
    keep_written(&run[start..], &mut ats, out);
}

/// `stretch` as a [`Written`] from its first `@` whose token is short enough
/// to read, taking the positions in `ats`, or nothing where no token is.
fn keep_written(stretch: &str, ats: &mut Vec<usize>, out: &mut Vec<Written>) {
    let mut read = ats
        .drain(..)
        .filter(|&at| stretch.len() - (at + 1) <= PATH_MAX_BYTES)
        .peekable();
    let Some(&first) = read.peek() else {
        return;
    };
    let ats = read.map(|at| at - first).collect();
    out.push(Written {
        text: stretch[first..].to_string(),
        ats,
    });
}

/// The path an import names, `\ ` read as a space and a `#` with what follows
/// it dropped, or `None` for a token that names none: an empty one, or the
/// filesystem root.
fn import_target(written: &str) -> Option<String> {
    let path = written
        .split('#')
        .next()
        .unwrap_or_default()
        .replace("\\ ", " ");
    (!path.is_empty() && path != "/").then_some(path)
}

/// The paths an import may name: as written, and for one ending in `.` or
/// `,`, without that character as well — the memory page does not say which
/// one loads. A reading wrapped in quotes is left out, since the page says
/// such a path "isn't imported at all", whatever file carries that name; the
/// second value says one was.
fn readings(path: &str) -> (Vec<&str>, bool) {
    let all = match path.strip_suffix(['.', ',']) {
        Some(bare) if !bare.is_empty() => vec![bare, path],
        _ => vec![path],
    };
    let wrapped = all.iter().any(|reading| quoted(reading));
    (
        all.into_iter().filter(|reading| !quoted(reading)).collect(),
        wrapped,
    )
}

/// Whether `path` opens and closes with the same quote mark.
fn quoted(path: &str) -> bool {
    path.len() >= 2
        && ['"', '\'']
            .into_iter()
            .any(|mark| path.starts_with(mark) && path.ends_with(mark))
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

/// The body's first non-empty line, whole, and `unnamed` for a body with
/// none: the skills page says a missing `description` "uses the first
/// non-empty line of the markdown content", and names no cut of it.
fn fallback_description(body: &str, unnamed: &str) -> String {
    body.lines()
        .map(runtime_trim)
        .find(|line| !line.is_empty())
        .unwrap_or(unnamed)
        .to_string()
}

/// A text's length in UTF-16 code units, never fewer than its characters: a
/// check holding a text to a cap counts it so, and flags a text past the cap
/// however the runtime counts one.
pub(crate) fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `text` trimmed as the runtime's JavaScript `trim` trims it.
pub(crate) fn runtime_trim(text: &str) -> &str {
    text.trim_matches(frontmatter::is_js_space)
}

/// `text` cut to `limit` characters, counted in code points: past it, the
/// characters before an ellipsis, then the ellipsis.
fn cap(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit - 1).collect();
    out.push('\u{2026}');
    out
}

fn present(root: &Path, names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| root.join(name))
        .filter(|path| path.is_file())
        .collect()
}

/// Every `.md` under `.claude/commands/`, each with the name `skillOverrides`
/// knows it by, as the skills page derives a command's name: its directories
/// below that one joined by `:`, then its file name without `.md`.
fn commands(root: &Path) -> Result<Vec<(PathBuf, String)>> {
    let base = root.join(".claude/commands");
    Ok(discover(root, COMMAND_GLOB)?
        .into_iter()
        .map(|path| {
            let name = path
                .strip_prefix(&base)
                .expect("a command is discovered under the commands directory")
                .with_extension("")
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(":");
            (path, name)
        })
        .collect())
}

/// The files one of [`RULE_GLOB`] and [`DEFINITION_GLOBS`] finds at `root`.
fn discover(root: &Path, pattern: &str) -> Result<Vec<PathBuf>> {
    debug_assert!(
        pattern == RULE_GLOB || DEFINITION_GLOBS.contains(&pattern),
        "`departure` copies what the listed globs find, so it would miss {pattern}"
    );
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

    /// [`resolve`] for a user whose home directory is `home`, canonical.
    fn resolve_under(project: &Path, home: Option<&Path>) -> Result<AlwaysLoaded> {
        let checkout = Checkout {
            home: home.map(Path::to_path_buf),
            ..Checkout::here(project)?
        };
        Ok(resolve_with_reads(&checkout, &[])?.0)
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

    // A session started in a package: every level up to the repository's
    // top, nothing from a sibling, and nothing above the top, whose memory
    // files and rules are not the repository's to count.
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

    // A session in `packages/app`: the top's rule waiting on `paths:` loads
    // through the package's CLAUDE.md that imports it, and so does the
    // package's such rule the top's CLAUDE.md imports. Each counts once.
    #[test]
    fn a_scoped_rule_counts_when_any_route_imports_it() {
        let scoped = "---\npaths: [\"src/**\"]\n---\nscoped\n";
        let below = project(&[
            (".claude/rules/scoped.md", scoped),
            ("packages/app/CLAUDE.md", "@../../.claude/rules/scoped.md\n"),
        ]);
        let set = resolve(&below.path().join("packages/app")).unwrap();
        assert_eq!(paths(&set), ["../../.claude/rules/scoped.md", "CLAUDE.md"]);
        assert!(
            set.members
                .iter()
                .any(|m| m.path == "../../.claude/rules/scoped.md" && m.kind == MemberKind::Import)
        );
        let above = project(&[
            ("CLAUDE.md", "@packages/app/.claude/rules/scoped.md\n"),
            ("packages/app/.claude/rules/scoped.md", scoped),
        ]);
        let set = resolve(&above.path().join("packages/app")).unwrap();
        assert_eq!(paths(&set), ["../../CLAUDE.md", ".claude/rules/scoped.md"]);
    }

    // No page leaves a skill waiting on `paths:` out of the listing, or lets a
    // skill's name keep a command of that name out of it.
    #[test]
    fn a_skill_waiting_on_paths_is_listed_beside_a_command_of_its_name() {
        let set = loaded(&[
            (
                ".claude/skills/deploy/SKILL.md",
                "---\npaths: [\"src/**\"]\n---\nwaiting\n",
            ),
            (
                ".claude/commands/deploy.md",
                "---\ndescription: deploy\n---\n",
            ),
        ]);
        assert_eq!(
            paths(&set),
            [
                ".claude/commands/deploy.md",
                ".claude/skills/deploy/SKILL.md"
            ]
        );
    }

    #[test]
    fn a_session_checks_every_directory_above_it_but_the_filesystem_root() {
        let root = Path::new("/");
        assert_eq!(
            session_levels(Path::new("/a/b")),
            [Path::new("/a/b"), Path::new("/a")]
        );
        assert_eq!(session_levels(root), [root]);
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
    fn the_home_directory_s_claude_is_the_user_s_and_is_not_counted() {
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
                "../../.claude/skills/top/SKILL.md",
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

    // Project settings are not inherited from parent directories
    // (large-codebases): the top's select and exclude nothing in a package's
    // session, while the package's reach every level.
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

    // The sub-agents and output-styles pages keep the nearest level's
    // definition of a name; the skills page keeps a nested skill of another's
    // name available, and says of a skill and a command of one name only
    // which one runs.
    #[test]
    fn an_agent_or_style_is_the_nearest_level_s_and_every_skill_and_command_lists() {
        let skill = |d: &str| format!("---\ndescription: {d}\n---\n");
        let agent = |d: &str| format!("---\nname: shared\ndescription: {d}\n---\n");
        let style = |d: &str| format!("---\nname: shared\n---\n{d}\n");
        let files = [
            (".claude/output-styles/shared.md", style("top")),
            (".claude/agents/shared.md", agent("top")),
            (".claude/skills/shared/SKILL.md", skill("top")),
            (".claude/commands/cmd.md", skill("top")),
            (".claude/skills/dup1/SKILL.md", skill("top")),
            ("packages/.claude/commands/cmd.md", skill("mid")),
            (
                "packages/app/.claude/settings.json",
                r#"{"outputStyle": "shared"}"#.into(),
            ),
            ("packages/app/.claude/output-styles/shared.md", style("app")),
            ("packages/app/.claude/agents/shared.md", agent("app")),
            ("packages/app/.claude/skills/shared/SKILL.md", skill("app")),
            ("packages/app/.claude/commands/dup1.md", skill("app")),
            (
                "packages/app/.claude/skills/alias/SKILL.md",
                "---\nname: dup1\ndescription: app\n---\n".into(),
            ),
        ];
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let dir = project(&files);
        let set = resolve(&dir.path().join("packages/app")).unwrap();
        assert_eq!(
            paths(&set),
            [
                "../../.claude/commands/cmd.md",
                "../../.claude/skills/dup1/SKILL.md",
                "../../.claude/skills/shared/SKILL.md",
                "../.claude/commands/cmd.md",
                ".claude/agents/shared.md",
                ".claude/commands/dup1.md",
                ".claude/output-styles/shared.md",
                ".claude/skills/alias/SKILL.md",
                ".claude/skills/shared/SKILL.md",
            ]
        );
    }

    #[test]
    fn skill_overrides_use_the_directory_name() {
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
    fn an_import_into_another_directory_of_the_repository_is_counted() {
        let dir = project(&[
            ("shared/conventions.md", "shared\n"),
            ("packages/app/CLAUDE.md", "@../../shared/conventions.md\n"),
        ]);
        let set = resolve(&dir.path().join("packages/app")).unwrap();
        assert_eq!(paths(&set), ["../../shared/conventions.md", "CLAUDE.md"]);
        assert!(set.unmeasured.is_empty(), "{:?}", set.unmeasured);
    }

    const EXCLUDE_PATHS: &[&str] = &[
        "/r/CLAUDE.md",
        "/r/a/CLAUDE.md",
        "/r/a/b/CLAUDE.md",
        "/r/.claude/rules/x.md",
        "/r/.claude/rules/sub/y.md",
        "/r/.hidden/CLAUDE.md",
        "/r/packages/web/CLAUDE.md",
        "/r/packages/web/.claude/rules/x.md",
        "/r/packages/legacy-a/CLAUDE.md",
        "/r/packages/legacy-a/.claude/rules/x.md",
        "/r/packages/.legacy/CLAUDE.md",
        "/r/My Drive (Work)/CLAUDE.md",
        "/r/a+b@c!/CLAUDE.md",
        "/x/CLAUDE.md",
        "/CLAUDE.md",
    ];
    const EXCLUDE_VERDICTS: &[(&str, &[&str])] = &[
        ("/r/CLAUDE.md", &["/r/CLAUDE.md"]),
        ("**/a/CLAUDE.md", &["/r/a/CLAUDE.md"]),
        (
            "/r/*/CLAUDE.md",
            &[
                "/r/a/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/a+b@c!/CLAUDE.md",
            ],
        ),
        ("/r/.*/CLAUDE.md", &["/r/.hidden/CLAUDE.md"]),
        (
            "/r/**/CLAUDE.md",
            &[
                "/r/CLAUDE.md",
                "/r/a/CLAUDE.md",
                "/r/a/b/CLAUDE.md",
                "/r/.hidden/CLAUDE.md",
                "/r/packages/web/CLAUDE.md",
                "/r/packages/legacy-a/CLAUDE.md",
                "/r/packages/.legacy/CLAUDE.md",
                "/r/My Drive (Work)/CLAUDE.md",
                "/r/a+b@c!/CLAUDE.md",
            ],
        ),
        (
            "**/packages/web/**",
            &[
                "/r/packages/web/CLAUDE.md",
                "/r/packages/web/.claude/rules/x.md",
            ],
        ),
        (
            "**/packages/legacy-*/**",
            &[
                "/r/packages/legacy-a/CLAUDE.md",
                "/r/packages/legacy-a/.claude/rules/x.md",
            ],
        ),
        (
            "**/packages/*/CLAUDE.md",
            &[
                "/r/packages/web/CLAUDE.md",
                "/r/packages/legacy-a/CLAUDE.md",
            ],
        ),
        (
            "/r/.claude/rules/**",
            &["/r/.claude/rules/x.md", "/r/.claude/rules/sub/y.md"],
        ),
        ("/r/.claude/rules/*.md", &["/r/.claude/rules/x.md"]),
        ("/r/*.md", &["/r/CLAUDE.md"]),
        ("/r/CLAUDE*", &["/r/CLAUDE.md"]),
        ("/r/C*D*.md", &["/r/CLAUDE.md"]),
        ("/r/*E.m*d", &["/r/CLAUDE.md"]),
        ("/r/C*AD*E.md", &[]),
        ("/r/CLAUDE*.txt", &[]),
        (
            "/r/My Drive (Work)/CLAUDE.md",
            &["/r/My Drive (Work)/CLAUDE.md"],
        ),
        ("*/CLAUDE.md", &[]),
        ("r/CLAUDE.md", &[]),
        ("CLAUDE.md", &[]),
    ];

    #[test]
    fn an_exclude_reads_literal_paths_stars_and_globstars() {
        for (pattern, expected) in EXCLUDE_VERDICTS {
            assert!(in_dialect(pattern), "`{pattern}` is in the dialect");
            let matched: Vec<&str> = EXCLUDE_PATHS
                .iter()
                .copied()
                .filter(|path| glob_matches(pattern, path))
                .collect();
            assert_eq!(&matched, expected, "`{pattern}`");
        }
    }

    #[test]
    fn a_pattern_outside_the_documented_dialect_is_unread() {
        for unread in [
            "!/r/CLAUDE.md",
            "/r/?/CLAUDE.md",
            "/r/[ab]/CLAUDE.md",
            "/r/a]/CLAUDE.md",
            "/r/{a,b}/CLAUDE.md",
            "/r/a}/CLAUDE.md",
            "/r\\a\\CLAUDE.md",
            "/r/*(a|b)/CLAUDE.md",
            "/r/+(a|b)/CLAUDE.md",
            "/r/@(a|b)/CLAUDE.md",
            "/r/!(a|b)/CLAUDE.md",
        ] {
            assert!(!in_dialect(unread), "`{unread}`");
        }
    }

    // A pattern outside the dialect excludes nothing, not even the path it
    // spells, and every other pattern in the list still applies.
    #[test]
    fn a_pattern_outside_the_dialect_is_named_and_excludes_nothing() {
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
        let literal = format!("{}/.claude/rules/(wip).md", top.display());
        let backslashed = format!("{}\\.claude\\rules\\plain.md", top.display());
        std::fs::write(
            dir.path().join(".claude/settings.json"),
            serde_json::json!({
                "claudeMdExcludes": [&bracket, &extglob, &literal, &backslashed]
            })
            .to_string(),
        )
        .unwrap();
        let set = resolve(dir.path()).unwrap();
        assert_eq!(
            paths(&set),
            [
                ".claude/rules/[unclosed.md",
                ".claude/rules/draft.md",
                ".claude/rules/plain.md",
                "CLAUDE.md"
            ]
        );
        assert_eq!(set.unread_excludes, [bracket, extglob, backslashed]);
    }

    // The memory page strips block-level comments in CLAUDE.md files, and the
    // runtime takes the blank lines after a block it empties with them; a
    // rule's and an import's comments stay.
    #[test]
    fn a_claude_md_loses_its_comment_blocks_and_the_blank_lines_after_them() {
        let set = loaded(&[
            (
                "CLAUDE.md",
                "\nfirst\n\n<!-- note -->\n\nsecond\n\n@docs/imported.md\n",
            ),
            (".claude/CLAUDE.md", "A\r\n\r\n<!-- c -->\r\n\r\nB\r\n"),
            (".claude/rules/r.md", "<!-- note -->\nrule\n"),
            ("docs/imported.md", "<!-- note -->\n"),
        ]);
        assert_eq!(
            chars_of(&set, "CLAUDE.md"),
            "first\n\nsecond\n\n@docs/imported.md".len()
        );
        assert_eq!(chars_of(&set, ".claude/CLAUDE.md"), "A\r\n\r\nB".len());
        assert_eq!(
            chars_of(&set, ".claude/rules/r.md"),
            "<!-- note -->\nrule".len()
        );
        assert_eq!(chars_of(&set, "docs/imported.md"), "<!-- note -->".len());
        let agents = loaded(&[("AGENTS.md", "a\n\n<!-- note -->\n")]);
        assert_eq!(chars_of(&agents, "AGENTS.md"), "a".len());
    }

    /// The shapes a transcript records for each: a rule's body from the line
    /// after its frontmatter's blank line, a nested `CLAUDE.md` without the
    /// comment blocks its file holds, and the file it imports beside it.
    #[test]
    fn injected_is_what_a_window_records_receiving() {
        let dir = project(&[
            (
                ".claude/rules/x.md",
                "---\npaths:\n  - apps/**\n---\n\n# X\n\n<!-- kept -->\nbody\n",
            ),
            (
                "apps/CLAUDE.md",
                "# <!-- name -->\n\n<!-- para -->\n\n## E\n\ntext.\n@terms.md\n@../held.md\n",
            ),
            ("apps/terms.md", "# Terms\n"),
            ("CLAUDE.md", "@held.md\n"),
            ("held.md", "# Held\n"),
        ]);
        let root = dir.path().canonicalize().unwrap();
        let at = |path: &str, kind| (root.join(path), kind);
        assert_eq!(
            injected(
                &root,
                &[at("CLAUDE.md", MemberKind::Memory)],
                &[
                    at(".claude/rules/x.md", MemberKind::Rule),
                    at("apps/CLAUDE.md", MemberKind::Memory),
                ],
            )
            .unwrap(),
            [
                (".claude/rules/x.md", "# X\n\n<!-- kept -->\nbody"),
                (
                    "apps/CLAUDE.md",
                    "# <!-- name -->\n\n## E\n\ntext.\n@terms.md\n@../held.md"
                ),
                ("apps/terms.md", "# Terms"),
            ]
            .map(|(path, text)| (root.join(path), text.to_owned()))
        );
    }

    #[test]
    fn a_member_counts_characters_not_bytes() {
        let set = loaded(&[("CLAUDE.md", "한국어 문장\n")]);
        assert_eq!(set.total_chars, "한국어 문장".chars().count());
    }

    #[test]
    fn frontmatter_and_top_level_comment_blocks_leave_the_text() {
        let body = "a\n\n<!-- gone -->\n\n<!--\nalso gone\n-->\n\n<!-- gone --> kept\n\nb <!-- inline stays -->\n\n- item\n\n  <!-- listed stays -->\n\n> <!-- quoted stays -->\n\n<!-- gone after the list -->\n";
        assert_eq!(read_memory(body, false).text, body);
        let text = read_memory(body, true).text;
        assert!(!text.contains("gone"), "{text:?}");
        assert!(text.contains(" kept"), "{text:?}");
        assert!(text.contains("inline stays"), "{text:?}");
        assert!(text.contains("listed stays"), "{text:?}");
        assert!(text.contains("quoted stays"), "{text:?}");
        let set = loaded(&[("CLAUDE.md", "---\ntitle: x\n---\nbody\n")]);
        assert_eq!(chars_of(&set, "CLAUDE.md"), "body".len());
    }

    #[test]
    fn frontmatter_that_does_not_parse_sets_no_field() {
        let unclosed = "---\nA rule under a thematic break.\n\nbody\n";
        let set = loaded(&[
            ("CLAUDE.md", unclosed),
            (".claude/CLAUDE.md", "---\ntitle: a---\nbody\n"),
            (
                ".claude/rules/alias.md",
                "---\npaths: **/*.ts\n---\nalias\n",
            ),
            (
                ".claude/rules/tabbed.md",
                "---\npaths:\n\t- \"src/**\"\n---\ntabbed\n",
            ),
            (
                ".claude/skills/broken/SKILL.md",
                "---\ndescription: a: b\ndisable-model-invocation: true\n---\nfrom the body\n",
            ),
            (
                ".claude/agents/broken.md",
                "---\nname: broken\ndescription: a: b\n---\nbody\n",
            ),
            (".claude/settings.json", r#"{"outputStyle": "terse"}"#),
            (
                ".claude/output-styles/terse.md",
                "---\nname: Other\nnote: a: b\n---\nstyle\n",
            ),
        ]);
        assert_eq!(chars_of(&set, "CLAUDE.md"), unclosed.trim().len());
        assert_eq!(chars_of(&set, ".claude/CLAUDE.md"), "body".len());
        assert_eq!(
            paths(&set),
            [
                ".claude/CLAUDE.md",
                ".claude/output-styles/terse.md",
                ".claude/rules/alias.md",
                ".claude/rules/tabbed.md",
                ".claude/skills/broken/SKILL.md",
                "CLAUDE.md"
            ]
        );
        assert_eq!(
            chars_of(&set, ".claude/skills/broken/SKILL.md"),
            "from the body".len()
        );
    }

    #[test]
    fn an_agents_md_read_as_instructions_is_skipped_past_the_claude_md_limit() {
        let oversized = "x".repeat(CLAUDE_MD_LIMIT as usize + 1);
        let dir = project(&[
            ("AGENTS.md", &oversized),
            (".claude/AGENTS.md", "@../docs/AGENTS.md\n"),
            ("docs/AGENTS.md", &oversized),
        ]);
        let set = resolve(dir.path()).unwrap();
        assert_eq!(paths(&set), [".claude/AGENTS.md", "docs/AGENTS.md"]);
    }

    // The memory page skips a CLAUDE.md over 4 MiB and names no such skip for
    // an import, a skill or a command; an AGENTS.md read as instructions has
    // its own test above.
    #[test]
    fn the_size_limit_skips_a_claude_md_and_spares_imports_skills_and_commands() {
        let oversized = "x".repeat(CLAUDE_MD_LIMIT as usize + 1);
        let large = format!("---\ndescription: z\n---\n{oversized}");
        let dir = project(&[
            ("CLAUDE.md", "@big.md @docs/CLAUDE.md\n"),
            ("big.md", &oversized),
            ("docs/CLAUDE.md", &oversized),
            (".claude/skills/large/SKILL.md", &large),
            (".claude/commands/large.md", &large),
        ]);
        std::fs::write(dir.path().join(".claude/CLAUDE.md"), b"ok \xff\n").unwrap();
        let set = resolve(dir.path()).unwrap();
        assert_eq!(
            paths(&set),
            [
                ".claude/CLAUDE.md",
                ".claude/commands/large.md",
                ".claude/skills/large/SKILL.md",
                "CLAUDE.md",
                "big.md"
            ]
        );
        assert_eq!(
            chars_of(&set, ".claude/CLAUDE.md"),
            "ok \u{fffd}".chars().count()
        );
    }

    #[test]
    fn a_run_of_at_signs_is_kept_once_with_only_the_tokens_a_path_can_hold() {
        let mut out = Vec::new();
        scan_imports(&"@".repeat(3 * PATH_MAX_BYTES), &mut out);
        let [written] = out.as_slice() else {
            panic!("one run, one Written: {}", out.len());
        };
        assert_eq!(written.text.len(), PATH_MAX_BYTES + 1);
        let lengths: Vec<usize> = written.tokens().map(|(_, token)| token.len()).collect();
        assert_eq!(lengths.first(), Some(&PATH_MAX_BYTES));
        assert_eq!(lengths.last(), Some(&0));
        assert_eq!(lengths.len(), PATH_MAX_BYTES + 1);
    }

    #[test]
    fn an_import_is_any_token_after_an_at_outside_code_spans_and_fences() {
        let set = loaded(&[
            (
                "CLAUDE.md",
                "@docs/start.md\n\nsee @docs/space.md here\n\n# @docs/heading.md\n\n\
                 See @docs/dot.md. later\n\n`@docs/span.md`\n\n```\n@docs/fence.md\n```\n\n    \
                 @docs/indented.md\n\nmail a@docs/mail.md\n\n(@docs/paren.md)\n\n\
                 <!-- @docs/comment.md -->\n\nsee @docs/sp\\ ace.md here\n\n@docs/missing.md\n\n\
                 @docs\n\nline one\n@docs/wrapped.md\n\n<div> @docs/html.md --></div>\n\n\
                 @+plus.md and @@docs/at.md\n\n@\"docs/quoted.md\" and @'docs/quoted.md'\n\n\
                 @'named.md' and @\"named.md\". and @'q@inner.md'\n\n\
                 @\"draft#@frag.md#section\" and @\"a.md\"#x@docs/after.md\n\n\
                 @\"a@b.md\"#x@docs/c.md\n\n\
                 @docs/anchor.md#intro\n",
            ),
            ("'named.md'", "x"),
            ("\"named.md\"", "x"),
            ("inner.md'", "x"),
            ("frag.md", "x"),
            ("\"draft", "x"),
            ("docs/after.md", "x"),
            ("b.md\"", "x"),
            ("docs/c.md", "x"),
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
            ("+plus.md", "x"),
            ("docs/at.md", "x"),
            ("docs/quoted.md", "x"),
            ("docs/anchor.md", "x"),
        ]);
        assert_eq!(
            paths(&set),
            [
                "+plus.md",
                "CLAUDE.md",
                "docs/after.md",
                "docs/anchor.md",
                "docs/at.md",
                "docs/c.md",
                "docs/comment.md",
                "docs/dot.md",
                "docs/heading.md",
                "docs/html.md",
                "docs/indented.md",
                "docs/mail.md",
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
            ("d/empty.md", "\n\n"),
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
            (
                "docs/ts-only.md",
                "---\npaths: \"**/*.ts\"\n---\nimported\n",
            ),
            ("CLAUDE.md", "@docs/memory-import.md\n"),
            (
                "docs/memory-import.md",
                "---\npaths: \"src/**\"\n---\nloads from CLAUDE.md\n",
            ),
        ]);
        // A rule loads where its `paths:` scopes nothing, and every file an
        // import reaches loads whatever its own `paths:` says, the imports of
        // a rule that waits included.
        assert_eq!(
            paths(&set),
            [
                ".claude/rules/plain.md",
                ".claude/rules/star.md",
                ".claude/rules/sub/nested.md",
                "CLAUDE.md",
                "docs/memory-import.md",
                "docs/r.md",
                "docs/ts-only.md",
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
                "@docs/rel.md\n\n@docs/star.md\n\n@docs/literal.md\n",
            ),
            ("docs/rel.md", "x"),
            ("docs/star.md", "x"),
            ("docs/literal.md", "x"),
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
                format!("{}/docs/literal.md", absolute.display()),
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
                &format!("---\ndescription: {}\n---\nbody\n", "😀".repeat(2000)),
            ),
            (
                ".claude/skills/angled/SKILL.md",
                "---\ndescription: a <b> c\nwhen_to_use: \"x > y\"\n---\n",
            ),
            (".claude/commands/long-line.md", &"y".repeat(150)),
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
            "# Heading text".len()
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
        assert_eq!(
            chars_of(&set, ".claude/skills/emoji/SKILL.md"),
            LISTING_ENTRY_CAP
        );
        assert_eq!(
            chars_of(&set, ".claude/skills/angled/SKILL.md"),
            "a &lt;b&gt; c - x &gt; y".len()
        );
        assert_eq!(chars_of(&set, ".claude/commands/long-line.md"), 150);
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
        assert_eq!(chars_of(&set, ".claude/skills/conditional/SKILL.md"), 1);
        for absent in [
            ".claude/skills/hidden/SKILL.md",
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
        // Cut first and escaped after, which counts no less than the reverse.
        let angled = loaded(&[
            (
                ".claude/settings.json",
                r#"{"skillListingMaxDescChars": 5}"#,
            ),
            (
                ".claude/skills/s/SKILL.md",
                "---\ndescription: <<<<<<\n---\n",
            ),
        ]);
        assert_eq!(
            chars_of(&angled, ".claude/skills/s/SKILL.md"),
            "&lt;&lt;&lt;&lt;\u{2026}".chars().count()
        );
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
                    "uio": "user-invocable-only", "sub:run": "off", "kept": "on",
                    "packed:off": "off"}}"#,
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
                ".claude/commands/packed/off.md",
                "---\ndescription: off\n---\n",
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
                ".claude/commands/packed/extra.md",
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
    fn a_description_from_the_body_is_its_whole_first_line() {
        assert_eq!(
            fallback_description("\n\n## Title\nnext", "Skill"),
            "## Title"
        );
        assert_eq!(fallback_description("", "Skill"), "Skill");
        let long = "y".repeat(150);
        assert_eq!(fallback_description(&long, "Skill"), long);
    }

    #[test]
    fn a_listing_entry_is_cut_in_characters_then_escaped() {
        assert_eq!(cap(&"😀".repeat(5), 5), "😀".repeat(5));
        assert_eq!(
            cap(&"😀".repeat(6), 5),
            format!("{}\u{2026}", "😀".repeat(4))
        );
        assert_eq!(escaped("a <b> c"), "a &lt;b&gt; c");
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
        for neither in ["f: [true]", "f: maybe", "f: 2", "f: 1.0", "g: true"] {
            assert_eq!(read(neither), None, "{neither}");
        }
    }

    #[test]
    fn the_budget_holds_at_its_limit_and_names_the_largest_member_past_it() {
        let dir = project(&[("CLAUDE.md", "12345\n"), (".claude/CLAUDE.md", "1\n")]);
        let set = resolve(dir.path()).unwrap();
        assert_eq!(set.total_chars, 6);
        assert!(over_budget(&set, 6, dir.path(), None).unwrap().is_none());
        let finding = over_budget(&set, 5, dir.path(), None).unwrap().unwrap();
        assert_eq!(finding.slug, "always-loaded-over-budget");
        assert_eq!(finding.location.path, dir.path().join("CLAUDE.md"));
    }

    #[test]
    fn a_punctuated_import_is_an_advisory_naming_a_spelling_both_readings_take_alike() {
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
        let finding = over_budget(&set, 5, &app, None).unwrap().unwrap();
        assert_eq!(finding.location.path, dir.path().join("CLAUDE.md"));
    }
}
