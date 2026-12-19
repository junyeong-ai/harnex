//! # context — the instructions that govern explicit file targets
//!
//! [`resolve`] names the files to read, and [`texts`] and [`text::read`] give
//! their text for a reader no runtime hands it to.
//!
//! A target is answered by the repository holding the file it resolves to:
//! the innermost of the call's [`Project`] and the checkouts around that file
//! ([`owner_of`]). The project reads relative targets and shortens the paths
//! printed under it. One file therefore names the same instructions whichever
//! directory asks, except under a `harness.toml` that is not a repository's
//! top, whose directory answers for its files only to a call made beneath it.
//!
//! A rule is named when any [`path_globs::Reading`] of its `paths:` covers a
//! target. The memory page does not say whether a trailing `/**` reaches
//! the matcher or whether case is folded, and a rule named that does not load
//! costs a reader less than one left out that does.
//!
//! [`resolve`] and [`texts`] answer for this machine's sessions, a developer's
//! own `CLAUDE.local.md` included. [`read_loads`] answers what a read of each
//! of a repository's files loads beyond launch for every clone of it, which is
//! what a gate holds to a budget.
//!
//! ## What this module refuses to do
//!
//! - Never interpret prose, user settings, permissions or workflow state: what
//!   governs a file is its path, the rules' `paths:` and the directories above
//!   it.
//! - Never name documents that merely concern a target. Which record or guide
//!   describes a file is the project's own document index to answer.
//! - Never take a target out of a command or a patch. The caller names files.

pub mod text;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::always_loaded::{self, Checkout, MemberKind};
use crate::config::{self, Config};
use crate::error::{Error, ErrorCode, Result, with_causes};
use crate::validate::{frontmatter, path_globs, rules};

pub use text::Instruction;

#[derive(Debug, Serialize)]
pub struct Resolution {
    pub targets: Vec<String>,
    pub required_instructions: Vec<String>,
}

/// The directory a call reads relative targets from and prints paths under.
#[derive(Debug, PartialEq, Eq)]
pub enum Project {
    At(PathBuf),
    /// No `harness.toml` above the working directory and no repository around
    /// it: a call with a relative target or none is refused `CONFIG_NOT_FOUND`.
    Missing {
        working_dir: PathBuf,
    },
}

impl Project {
    /// The directory of the `harness.toml` found upward from `working_dir`,
    /// loaded and validated, and else the top of the repository
    /// `working_dir` lies in.
    pub fn find(working_dir: &Path) -> Result<Self> {
        if let Some(path) = config::find_config_file(working_dir) {
            Config::load_from(&path)?;
            return Ok(Self::At(
                path.parent().expect("a file's directory").to_path_buf(),
            ));
        }
        Ok(match always_loaded::checkout_top(working_dir) {
            Some(top) => Self::At(top.to_path_buf()),
            None => Self::Missing {
                working_dir: working_dir.to_path_buf(),
            },
        })
    }
}

/// One target, below the repository that holds it.
struct Query {
    /// The canonical top of that repository.
    owner: PathBuf,
    /// The target under `owner` as it was named.
    logical: String,
    /// The target under `owner` as it resolves through links.
    real: String,
}

fn invalid(path: &Path, message: impl Into<String>) -> Error {
    Error::ConfigInvalid {
        message: message.into(),
        location: Some(crate::envelope::Location::file(path.to_path_buf())),
    }
}

fn io(path: &Path, source: std::io::Error) -> Error {
    Error::IoFailure {
        path: path.to_path_buf(),
        source,
    }
}

fn optional_metadata(path: &Path) -> Result<Option<std::fs::Metadata>> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io(path, e)),
    }
}

/// `path` resolved through every link in the part of it that exists.
fn canonical(path: &Path) -> Result<PathBuf> {
    let mut existing = path;
    while optional_metadata(existing)?.is_none() {
        existing = existing
            .parent()
            .ok_or_else(|| invalid(path, "no existing ancestor"))?;
    }
    let mut real = existing.canonicalize().map_err(|e| io(existing, e))?;
    real.extend(
        path.strip_prefix(existing)
            .expect("ancestor of input")
            .components(),
    );
    Ok(real)
}

fn contained(root: &Path, path: &Path) -> Result<PathBuf> {
    let real = canonical(path)?;
    if !real.starts_with(root) {
        return Err(invalid(
            path,
            "context paths must resolve inside the repository",
        ));
    }
    Ok(real)
}

/// The repository holding `real`, a canonical path, and `real` below it: the
/// innermost directory above it that is the project or a checkout's top.
fn owner_of(root: Option<&Path>, real: &Path) -> Option<(PathBuf, PathBuf)> {
    let owner = real
        .ancestors()
        .skip(1)
        .find(|dir| Some(*dir) == root || always_loaded::is_checkout_top(dir))?;
    let below = real.strip_prefix(owner).expect("ancestor of target");
    Some((owner.to_path_buf(), below.to_path_buf()))
}

/// Whether `real`, a canonical path, lies in the repository whose top is
/// `owner` rather than in one nested inside it or outside it.
fn in_repository(owner: &Path, real: &Path) -> bool {
    real.ancestors()
        .find(|dir| *dir == owner || always_loaded::is_checkout_top(dir))
        == Some(owner)
}

/// `named` below `owner` as it was spelled, when every directory it passes
/// through stays in the owner's repository: rules may scope a link's own name.
/// The owner is spelled by the outermost directory resolving to it, so a link
/// to the owner's top keeps the steps named before it.
fn named_below(named: &Path, owner: &Path) -> Result<Option<PathBuf>> {
    let mut passed = Vec::new();
    let mut top = None;
    for dir in named.ancestors().skip(1) {
        if optional_metadata(dir)?.is_none() {
            continue;
        }
        let real = dir.canonicalize().map_err(|e| io(dir, e))?;
        if real == owner {
            top = Some((dir, passed.len()));
        }
        passed.push(real);
    }
    let Some((top, inside)) = top else {
        return Ok(None);
    };
    let stays = passed[..inside]
        .iter()
        .all(|real| in_repository(owner, real));
    Ok(stays.then(|| {
        named
            .strip_prefix(top)
            .expect("ancestor of target")
            .to_path_buf()
    }))
}

fn query(root: Option<&Path>, input: &str) -> Result<Query> {
    let refuse = |message: &str| Error::ContextTargetInvalid {
        location: crate::envelope::Location::file(input),
        message: message.to_owned(),
    };
    let path = Path::new(input);
    if input.is_empty() || input.contains(['\\', '\0']) {
        return Err(refuse("expected a file path"));
    }
    if path.components().any(|c| c == Component::ParentDir) {
        return Err(refuse("context targets must not contain `..`"));
    }
    let normalized: PathBuf = path
        .components()
        .filter(|c| *c != Component::CurDir)
        .collect();
    let named = if path.is_absolute() {
        normalized
    } else if normalized.as_os_str().is_empty() {
        return Err(refuse(
            "expected a file target, not the project root; name the files under it",
        ));
    } else {
        root.expect("a relative target has a project")
            .join(normalized)
    };
    match std::fs::metadata(&named) {
        Ok(meta) if meta.is_dir() => {
            return Err(refuse(
                "context targets must be files; name the files under this directory",
            ));
        }
        Ok(meta) if !meta.is_file() => return Err(refuse("context targets must be files")),
        Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => {
            return Err(refuse("a path continuing below a file names no file"));
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(&named, e)),
        _ => {}
    }
    let real = canonical(&named).map_err(|e| match e {
        Error::IoFailure { source, .. } if source.kind() == std::io::ErrorKind::NotFound => {
            refuse("a link on this path points at nothing")
        }
        e => e,
    })?;
    let (owner, real) = owner_of(root, &real).ok_or_else(|| {
        refuse("no repository holds this target, so no repository instructions govern it")
    })?;
    let logical = named_below(&named, &owner)?.unwrap_or_else(|| real.clone());
    let [logical, real] = [&logical, &real].map(|below| {
        below
            .to_str()
            .ok_or_else(|| refuse("context targets must be UTF-8"))
            .map(str::to_owned)
    });
    let (logical, real) = (logical?, real?);
    if ![input, &real].into_iter().all(path_globs::is_answerable) {
        return Err(refuse(
            "context targets must not hold or resolve to a line terminator, which Claude Code's \
             `paths:` matcher does not match a leading `**/` or a trailing `/**` across",
        ));
    }
    Ok(Query {
        owner,
        logical,
        real,
    })
}

/// One instruction file an answer names.
struct Named {
    /// Canonical.
    path: PathBuf,
    kind: MemberKind,
    /// Whether every session holds it from launch, rather than a read of a
    /// target bringing it in.
    at_launch: bool,
    /// How many leading directories of a target what brings it in spells out:
    /// the more there are, the less else it governs.
    depth: usize,
}

/// The instruction file at `relative`, where there is one, appended to
/// `output` at its first occurrence.
fn memory(
    root: &Path,
    relative: &Path,
    kind: MemberKind,
    at_launch: bool,
    depth: usize,
    output: &mut Vec<Named>,
) -> Result<()> {
    let path = root.join(relative);
    let real = contained(root, &path)?;
    if let Some(meta) = optional_metadata(&real)? {
        if !meta.is_file() {
            return Err(invalid(&path, "instruction path must be a file"));
        }
        if !output.iter().any(|named| named.path == real) {
            output.push(Named {
                path: real,
                kind,
                at_launch,
                depth,
            });
        }
    }
    Ok(())
}

/// `path` as the caller reads it: relative to the project when it lies under
/// it, absolute anywhere else.
fn shown(root: Option<&Path>, path: &Path) -> Result<String> {
    root.and_then(|root| path.strip_prefix(root).ok())
        .unwrap_or(path)
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| invalid(path, "instruction path is not UTF-8"))
}

/// Each target by the repository holding it.
type Owners = BTreeMap<PathBuf, Vec<Query>>;

/// The project's canonical directory, where there is one, and `inputs` by the
/// repository holding each. A `harness.toml` at another owner's top is
/// validated here; the project's own was validated by [`Project::find`].
fn owners(project: &Project, inputs: &[String]) -> Result<(Option<PathBuf>, Owners)> {
    let needs_project =
        inputs.is_empty() || inputs.iter().any(|input| Path::new(input).is_relative());
    let root = match project {
        Project::At(root) => Some(root.canonicalize().map_err(|e| io(root, e))?),
        Project::Missing { working_dir } if needs_project => {
            return Err(Error::ConfigNotFound {
                path: working_dir.join(config::CONFIG_FILE_NAME),
            });
        }
        Project::Missing { .. } => None,
    };
    let mut owners = Owners::new();
    for input in inputs {
        let query = query(root.as_deref(), input)?;
        owners.entry(query.owner.clone()).or_default().push(query);
    }
    for owner in owners.keys().filter(|owner| Some(*owner) != root.as_ref()) {
        let config = owner.join(config::CONFIG_FILE_NAME);
        if optional_metadata(&config)?.is_some() {
            Config::load_from(&config)?;
        }
    }
    Ok((root, owners))
}

/// The instructions each target names, read by the repository holding it,
/// and the project's always-loaded foundation when no target is named.
pub fn resolve(project: &Project, inputs: &[String]) -> Result<Resolution> {
    let answer = Answer::of(project, inputs)?;
    Ok(Resolution {
        required_instructions: answer
            .named
            .iter()
            .flat_map(|(_, named)| named)
            .map(|named| shown(answer.root.as_deref(), &named.path))
            .collect::<Result<_>>()?,
        targets: answer.targets,
    })
}

/// The text behind what [`resolve`] names, as the runtime puts it into a
/// window: with targets, what a read of them adds to what a session holds from
/// launch, and with none, that foundation itself. A file an instruction
/// imports loads with it, so it is here beside it, where [`resolve`] names
/// only the importer. What a read adds comes narrowest first: a message carries
/// only so much, and what governs the most files has the most reads to come
/// with.
pub fn texts(project: &Project, inputs: &[String]) -> Result<Vec<Instruction>> {
    Answer::of(project, inputs)?.texts()
}

/// Those of `targets`, absolute paths, that [`texts`] answers for. It refuses
/// one that is no file or that no repository holds.
pub fn held(project: &Project, targets: Vec<String>) -> Result<Vec<String>> {
    let mut held = Vec::new();
    for target in targets {
        match owners(project, std::slice::from_ref(&target)) {
            Ok(_) => held.push(target),
            Err(e) if e.code() == ErrorCode::ContextTargetInvalid => {}
            Err(e) => return Err(e),
        }
    }
    Ok(held)
}

/// What the repositories holding a call's targets ask a reader to read.
struct Answer {
    /// The project's canonical directory, where there is one.
    root: Option<PathBuf>,
    targets: Vec<String>,
    named: Vec<(PathBuf, Vec<Named>)>,
}

impl Answer {
    fn of(project: &Project, inputs: &[String]) -> Result<Self> {
        let (root, mut owners) = owners(project, inputs)?;
        if let (Some(root), true) = (&root, inputs.is_empty()) {
            owners.insert(root.clone(), Vec::new());
        }
        let mut targets = BTreeSet::new();
        let mut named = Vec::new();
        for (owner, queries) in owners {
            for query in &queries {
                targets.insert(shown(root.as_deref(), &owner.join(&query.logical))?);
            }
            let instructions = instructions(&owner, &queries)?;
            named.push((owner, instructions));
        }
        Ok(Self {
            root,
            targets: targets.into_iter().collect(),
            named,
        })
    }

    fn texts(&self) -> Result<Vec<Instruction>> {
        let mut texts = Vec::new();
        for (owner, named) in &self.named {
            let [launch, reads] = [true, false].map(|at_launch| -> Vec<(PathBuf, MemberKind)> {
                let mut named: Vec<&Named> = named
                    .iter()
                    .filter(|named| named.at_launch == at_launch)
                    .collect();
                named.sort_by_key(|named| Reverse(named.depth));
                named
                    .into_iter()
                    .map(|named| (named.path.clone(), named.kind))
                    .collect()
            });
            let loaded = match self.targets.is_empty() {
                true => always_loaded::injected(owner, &[], &launch)?,
                false => always_loaded::injected(owner, &launch, &reads)?,
            };
            texts.extend(
                loaded
                    .into_iter()
                    .map(|(path, text)| Instruction { path, text }),
            );
        }
        Ok(texts)
    }
}

/// What the repository at `root` asks a reader of `queries` to read: what
/// every session holds from launch, and what a read of them adds.
fn instructions(root: &Path, queries: &[Query]) -> Result<Vec<Named>> {
    let mut output = Vec::new();
    let scope: BTreeSet<&String> = queries
        .iter()
        .flat_map(|query| [&query.logical, &query.real])
        .collect();
    let sessions = Sessions::ThisMachine;
    let reads_agents_md =
        always_loaded::machine_reads_agents_md(root, always_loaded::home().as_deref());
    let mut launch = always_loaded::SESSION_CLAUDE_NAMES.to_vec();
    if reads_agents_md {
        launch.extend(always_loaded::AGENTS_MEMORY_NAMES);
    }
    for name in launch {
        memory(
            root,
            Path::new(name),
            MemberKind::Memory,
            true,
            0,
            &mut output,
        )?;
    }
    for rule in rules(root)? {
        let depth = match &rule.scope {
            None => Some(0),
            Some(scopes) => scope
                .iter()
                .flat_map(|target| scopes.iter().map(move |paths| (paths, target)))
                .filter(|(paths, target)| paths.matches(target))
                .map(|(paths, target)| paths.depth(target))
                .max(),
        };
        if let Some(depth) = depth {
            memory(
                root,
                &rule.path,
                MemberKind::Rule,
                rule.scope.is_none(),
                depth,
                &mut output,
            )?;
        }
    }
    let mut directories = BTreeSet::new();
    for target in scope {
        for parent in Path::new(target).ancestors().skip(1) {
            if !parent.as_os_str().is_empty() {
                let real = contained(root, &root.join(parent))?;
                directories.insert(
                    real.strip_prefix(root)
                        .expect("contained ancestor")
                        .to_path_buf(),
                );
            }
        }
    }
    for directory in directories {
        nested_memory(root, &directory, sessions, reads_agents_md, &mut output)?;
    }
    Ok(output)
}

/// Whose sessions an answer holds for.
#[derive(Debug, Clone, Copy)]
enum Sessions {
    /// This machine's: its developer's own `CLAUDE.local.md` loads, and keeps
    /// `AGENTS.md` out of its sessions as a committed `CLAUDE.md` would, and
    /// so does a CLAUDE file above the repository, the filesystem root's
    /// excepted.
    ThisMachine,
    /// Every clone's, as a gate answers: only what the repository commits
    /// decides, as `always_loaded` reads it.
    EveryClone,
}

impl Sessions {
    /// The memory files a directory below the repository's top loads with a
    /// file under it.
    fn nested_names(self) -> &'static [&'static str] {
        match self {
            Self::ThisMachine => &["CLAUDE.md", "CLAUDE.local.md"],
            Self::EveryClone => &["CLAUDE.md"],
        }
    }

    /// The CLAUDE files that keep their directory's `AGENTS.md` out.
    fn claude_names(self) -> &'static [&'static str] {
        match self {
            Self::ThisMachine => always_loaded::SESSION_CLAUDE_NAMES,
            Self::EveryClone => always_loaded::CLAUDE_MEMORY_NAMES,
        }
    }
}

/// The memory files `directory`, below the repository's top at `root`, loads
/// with a file under it as `sessions` read them, appended to `output`.
fn nested_memory(
    root: &Path,
    directory: &Path,
    sessions: Sessions,
    reads_agents_md: bool,
    output: &mut Vec<Named>,
) -> Result<()> {
    let mut read = |name: &str| {
        let path = directory.join(name);
        let depth = directory.components().count();
        memory(root, &path, MemberKind::Memory, false, depth, output)
    };
    for name in sessions.nested_names() {
        read(name)?;
    }
    // A directory's `AGENTS.md` loads with a file under it unless the
    // directory holds a CLAUDE file of its own.
    let claude_here = sessions
        .claude_names()
        .iter()
        .any(|name| root.join(directory).join(name).is_file());
    if reads_agents_md && !claude_here {
        for name in always_loaded::AGENTS_MEMORY_NAMES {
            read(name)?;
        }
    }
    Ok(())
}

/// A rule under `.claude/rules/`, read once.
struct Rule {
    /// Where discovery found it, below the repository's top.
    path: PathBuf,
    /// The scopes that together cover what any [`path_globs::Reading`] of its
    /// `paths:` covers, or `None` for a rule whose `paths:` scopes nothing,
    /// which loads at launch.
    scope: Option<Vec<path_globs::PathScope>>,
}

/// Every rule the repository at `root` holds, in path order, or the failure
/// of the first whose scope cannot be read as the runtime reads it.
fn rules(root: &Path) -> Result<Vec<Rule>> {
    let mut rule_paths = Vec::new();
    let directory = root.join(rules::RULE_DIRECTORY);
    let rule_directory = contained(root, &directory)?;
    if let Some(meta) = optional_metadata(&rule_directory)? {
        if !meta.is_dir() {
            return Err(invalid(&directory, "rules directory must be a directory"));
        }
        for entry in walkdir::WalkDir::new(&directory).follow_links(true) {
            let entry = entry.map_err(|e| {
                invalid(
                    &directory,
                    format!("rule discovery failed: {}", with_causes(&e)),
                )
            })?;
            contained(root, entry.path())?;
            if entry.file_type().is_file() && entry.file_name().as_encoded_bytes().ends_with(b".md")
            {
                rule_paths.push(entry.into_path());
            }
        }
    }
    rule_paths.sort();
    rule_paths
        .into_iter()
        .map(|path| {
            contained(root, &path)?;
            let text = std::fs::read_to_string(&path).map_err(|e| io(&path, e))?;
            let parsed = frontmatter::parse(&text, &path)?
                .map(|fm| {
                    yaml_serde::from_str::<rules::RuleFrontmatter>(&fm.yaml_text).map_err(|e| {
                        Error::ValidateFrontmatterMalformed {
                            path: path.clone(),
                            message: e.to_string(),
                        }
                    })
                })
                .transpose()?;
            let value = parsed.as_ref().and_then(|fm| fm.paths.as_ref());
            let mut scope = None;
            if let Some(value) = value {
                if !path_globs::is_glob_shaped(value) {
                    return Err(invalid(
                        &path,
                        "paths must be a glob string or a list of strings",
                    ));
                }
                let declared = path_globs::DeclaredPaths::read(value).map_err(|defects| {
                    invalid(&path, format!("invalid paths glob {}", defects[0]))
                })?;
                scope = path_globs::declares_scope(Some(value)).then(|| declared.covering_scopes());
            }
            Ok(Rule {
                path: path.strip_prefix(root).expect("rooted rule").to_path_buf(),
                scope,
            })
        })
        .collect()
}

/// What a read of each of a repository's files loads beyond what every
/// session holds from launch, as every clone of it loads them.
pub(crate) struct ReadLoads {
    /// Each instruction some read loads, canonical, with the kind of memory
    /// file the runtime reads it as.
    pub(crate) instructions: Vec<(PathBuf, MemberKind)>,
    /// For each file, in the order given, the indices into `instructions` of
    /// what its read loads, ascending.
    pub(crate) loads: Vec<Vec<usize>>,
}

/// Every name a read of each of a project's files goes by: the one it is
/// listed under and, where that passes a link within the repository, the one
/// of the file it leads to.
pub(crate) struct ReadNames {
    names: Vec<String>,
    /// The file each name reads, as an index into those given.
    named: Vec<usize>,
    files: usize,
}

impl ReadNames {
    /// For `files`, relative to `checkout`'s project, written with `/`, each
    /// one the readings answer for ([`path_globs::is_answerable`]).
    pub(crate) fn of(checkout: &Checkout, files: &[String]) -> Self {
        let root = &checkout.project;
        let mut names = files.to_vec();
        let mut named: Vec<usize> = (0..files.len()).collect();
        // Where each directory leads, resolved once for all it holds.
        let mut directories: HashMap<&Path, Option<PathBuf>> = HashMap::new();
        for (file, listed) in files.iter().enumerate() {
            let listed_path = Path::new(listed);
            let path = root.join(listed);
            let directory = listed_path.parent().unwrap_or(Path::new(""));
            let linked = directories
                .entry(directory)
                .or_insert_with(|| {
                    let written = root.join(directory);
                    written.canonicalize().ok().filter(|real| *real != written)
                })
                .is_some();
            if !linked && !path.is_symlink() {
                continue;
            }
            let Ok(real) = path.canonicalize() else {
                continue;
            };
            let resolved = real
                .strip_prefix(root)
                .ok()
                .and_then(Path::to_str)
                .filter(|resolved| {
                    resolved != listed && path_globs::is_answerable(resolved) && real.is_file()
                });
            if let Some(resolved) = resolved {
                names.push(resolved.to_owned());
                named.push(file);
            }
        }
        Self {
            names,
            named,
            files: files.len(),
        }
    }

    /// Every directory below the project that holds one, whose memory files a
    /// read of it loads.
    pub(crate) fn directories(&self) -> HashSet<&Path> {
        self.names
            .iter()
            .flat_map(|name| directories_of(name))
            .collect()
    }
}

/// The directories below the project that `name` lies in, nearest first.
fn directories_of(name: &str) -> impl Iterator<Item = &Path> {
    Path::new(name)
        .ancestors()
        .skip(1)
        .filter(|directory| !directory.as_os_str().is_empty())
}

/// [`ReadLoads`] for the files `names` names under `checkout`'s project: every
/// rule whose `paths:` any reading lets cover one of a file's names, and the
/// memory files each directory above one loads with it, as [`resolve`] names
/// them, without what one developer's own files decide. The rules are read
/// once, each scope judged over every file at once, and each directory's
/// memory files found once.
pub(crate) fn read_loads(checkout: &Checkout, names: &ReadNames) -> Result<ReadLoads> {
    let root = &checkout.project;
    let ReadNames {
        names,
        named,
        files,
    } = names;
    let mut instructions = Vec::new();
    let mut indices: HashMap<PathBuf, usize> = HashMap::new();
    let mut index = |path: PathBuf, kind: MemberKind| {
        *indices.entry(path.clone()).or_insert_with(|| {
            instructions.push((path, kind));
            instructions.len() - 1
        })
    };
    let mut loads = vec![BTreeSet::new(); *files];
    let corpus = path_globs::ProjectFiles::new(names);
    for rule in rules(root)? {
        let Some(scopes) = rule.scope else {
            continue;
        };
        let mut covered = vec![false; names.len()];
        for scope in &scopes {
            for (name, hit) in scope.covers_each_file(&corpus).into_iter().enumerate() {
                covered[name] |= hit;
            }
        }
        if !covered.contains(&true) {
            continue;
        }
        let mut found = Vec::new();
        memory(root, &rule.path, MemberKind::Rule, false, 0, &mut found)?;
        for instruction in found {
            let at = index(instruction.path, instruction.kind);
            for name in (0..names.len()).filter(|&name| covered[name]) {
                loads[named[name]].insert(at);
            }
        }
    }
    let sessions = Sessions::EveryClone;
    let reads_agents_md = checkout.reads_agents_md();
    let mut by_directory: HashMap<&Path, Vec<usize>> = HashMap::new();
    for (name, path) in names.iter().enumerate() {
        for directory in directories_of(path) {
            if !by_directory.contains_key(directory) {
                let mut found = Vec::new();
                // A past checkout may hold a file where a directory is now.
                let holds_files = match std::fs::metadata(root.join(directory)) {
                    Ok(meta) => meta.is_dir(),
                    Err(e) => e.kind() != std::io::ErrorKind::NotADirectory,
                };
                if holds_files {
                    nested_memory(root, directory, sessions, reads_agents_md, &mut found)?;
                }
                let found = found
                    .into_iter()
                    .map(|named| index(named.path, named.kind))
                    .collect();
                by_directory.insert(directory, found);
            }
            loads[named[name]].extend(&by_directory[directory]);
        }
    }
    Ok(ReadLoads {
        instructions,
        loads: loads
            .into_iter()
            .map(|load| load.into_iter().collect())
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;

    fn at(root: &Path) -> Project {
        Project::At(root.to_path_buf())
    }

    fn put(root: &Path, path: &str, text: &str) {
        crate::path_guard::write_atomic(&root.join(path), text.as_bytes()).unwrap();
    }

    fn fixture() -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        for path in [
            "CLAUDE.md",
            ".claude/CLAUDE.md",
            "apps/CLAUDE.md",
            "apps/web/CLAUDE.md",
        ] {
            put(temp.path(), path, "# Memory\n");
        }
        put(
            temp.path(),
            "apps/web/AGENTS.md",
            "# Independent native instructions\n",
        );
        put(temp.path(), ".claude/rules/always.md", "# Always\n");
        put(
            temp.path(),
            ".claude/rules/web/style.md",
            "---\npaths: ['apps/web/**/*.{ts,tsx}']\n---\n",
        );
        put(
            temp.path(),
            ".claude/rules/docs.md",
            "---\npaths: ['*.md']\n---\n",
        );
        temp
    }

    /// A repository holding a linked worktree, a submodule and a template
    /// with its own `harness.toml`, beside a sibling repository.
    fn repositories() -> (tempfile::TempDir, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        for (path, text) in [
            ("main/CLAUDE.md", "# Main\n"),
            ("main/apps/CLAUDE.md", "# Apps\n"),
            (
                "main/.claude/rules/apps.md",
                "---\npaths: ['apps/**']\n---\n",
            ),
            (
                "main/.claude/rules/vendor.md",
                "---\npaths: ['vendor/**']\n---\n",
            ),
            (
                "main/.claude/worktrees/wt/.git",
                "gitdir: ../../../.git/worktrees/wt\n",
            ),
            ("main/.claude/worktrees/wt/CLAUDE.md", "# Main\n"),
            ("main/.claude/worktrees/wt/apps/CLAUDE.md", "# Apps\n"),
            (
                "main/.claude/worktrees/wt/.claude/rules/apps.md",
                "---\npaths: ['apps/**']\n---\n",
            ),
            ("main/vendor/lib/.git", "gitdir: ../../.git/modules/lib\n"),
            ("main/vendor/lib/AGENTS.md", "# Lib\n"),
            ("main/templates/common/harness.toml", &config::pinned("")),
            ("main/templates/common/CLAUDE.md", "# Template\n"),
            ("sibling/AGENTS.md", "# Sibling\n"),
            ("sibling/.claude/rules/all.md", "# All\n"),
        ] {
            put(&root, path, text);
        }
        for repository in ["main", "sibling"] {
            std::fs::create_dir(root.join(repository).join(".git")).unwrap();
        }
        (temp, root)
    }

    #[cfg(unix)]
    #[test]
    fn a_target_is_answered_by_the_repository_holding_it_from_any_project() {
        let (_temp, root) = repositories();
        let wt = "main/.claude/worktrees/wt";
        for (link, to) in [
            ("main/to-wt", wt.to_owned()),
            ("main/to-apps", format!("{wt}/apps")),
            ("main/alias", "main/apps".into()),
            ("spelled", "main".into()),
            ("main/vendor/lib/link.ts", "main/apps/a.ts".into()),
        ] {
            std::os::unix::fs::symlink(root.join(to), root.join(link)).unwrap();
        }
        put(
            &root,
            "main/.claude/rules/alias.md",
            "---\npaths: ['alias/**']\n---\n",
        );
        put(&root, "main/apps/a.ts", "");
        let in_main = vec![
            "main/CLAUDE.md".to_owned(),
            "main/.claude/rules/apps.md".into(),
            "main/apps/CLAUDE.md".into(),
        ];
        let through_alias = vec![
            "main/CLAUDE.md".to_owned(),
            "main/.claude/rules/alias.md".into(),
            "main/.claude/rules/apps.md".into(),
            "main/apps/CLAUDE.md".into(),
        ];
        let in_wt = vec![
            format!("{wt}/CLAUDE.md"),
            format!("{wt}/.claude/rules/apps.md"),
            format!("{wt}/apps/CLAUDE.md"),
        ];
        for (target, expected) in [
            ("main/apps/a.ts".to_owned(), in_main.clone()),
            ("main/alias/a.ts".into(), through_alias.clone()),
            ("spelled/alias/a.ts".into(), through_alias),
            // A name inside the submodule is not `main`'s to scope.
            ("main/vendor/lib/link.ts".into(), in_main),
            (format!("{wt}/apps/a.ts"), in_wt.clone()),
            ("main/to-wt/apps/a.ts".into(), in_wt.clone()),
            ("main/to-apps/a.ts".into(), in_wt),
            // `main`'s CLAUDE.md above keeps the submodule's AGENTS.md out.
            ("main/vendor/lib/src/a.c".into(), vec![]),
            (
                "main/templates/common/rules/a.md".into(),
                vec![
                    "main/CLAUDE.md".into(),
                    "main/templates/common/CLAUDE.md".into(),
                ],
            ),
            (
                "sibling/src/a.rs".into(),
                vec![
                    "sibling/AGENTS.md".into(),
                    "sibling/.claude/rules/all.md".into(),
                ],
            ),
        ] {
            let expected: Vec<PathBuf> = expected.iter().map(|path| root.join(path)).collect();
            let named = root.join(&target).to_str().unwrap().to_owned();
            for project in [
                Project::Missing {
                    working_dir: root.clone(),
                },
                at(&root.join("main")),
                at(&root.join(wt)),
                at(&root.join("sibling")),
            ] {
                let out = resolve(&project, std::slice::from_ref(&named)).unwrap();
                let base = match &project {
                    Project::At(base) => base.as_path(),
                    Project::Missing { .. } => Path::new("/"),
                };
                let read: Vec<PathBuf> = out
                    .required_instructions
                    .iter()
                    .map(|path| base.join(path))
                    .collect();
                assert_eq!(read, expected, "{target} from {project:?}");
            }
        }
    }

    #[test]
    fn paths_under_the_project_are_relative_and_others_absolute() {
        let (_temp, root) = repositories();
        let sibling = |path: &str| root.join("sibling").join(path).to_str().unwrap().to_owned();
        let wt = ".claude/worktrees/wt";
        let out = resolve(
            &at(&root.join("main")),
            &[format!("{wt}/apps/a.ts"), sibling("src/a.rs")],
        )
        .unwrap();
        assert_eq!(
            out.targets,
            [format!("{wt}/apps/a.ts"), sibling("src/a.rs")]
        );
        assert_eq!(
            out.required_instructions,
            [
                format!("{wt}/CLAUDE.md"),
                format!("{wt}/.claude/rules/apps.md"),
                format!("{wt}/apps/CLAUDE.md"),
                sibling("AGENTS.md"),
                sibling(".claude/rules/all.md"),
            ]
        );
    }

    #[test]
    fn resolve_refuses_a_target_no_repository_answers() {
        let (_temp, root) = repositories();
        put(&root, "loose/a.md", "");
        put(
            &root,
            "sibling/harness.toml",
            "[meta]\nharnex_version = \"<0.1\"\n",
        );
        std::fs::create_dir_all(root.join("other/.git")).unwrap();
        std::fs::create_dir_all(root.join("other/harness.toml")).unwrap();
        let main = at(&root.join("main"));
        let missing = Project::Missing {
            working_dir: root.clone(),
        };
        let absolute = |path: &str| root.join(path).to_str().unwrap().to_owned();
        for (project, target, code, says) in [
            (&missing, "a.md".to_owned(), ErrorCode::ConfigNotFound, ""),
            (&missing, ".".into(), ErrorCode::ConfigNotFound, ""),
            (&missing, "a/../b.md".into(), ErrorCode::ConfigNotFound, ""),
            (
                &main,
                absolute("loose/a.md"),
                ErrorCode::ContextTargetInvalid,
                "no repository holds",
            ),
            (
                &main,
                "apps".into(),
                ErrorCode::ContextTargetInvalid,
                "name the files under",
            ),
            (
                &main,
                absolute("sibling/a.rs"),
                ErrorCode::ConfigVersionMismatch,
                "",
            ),
            (
                &main,
                absolute("other/a.rs"),
                ErrorCode::ConfigInvalid,
                "must be a regular file",
            ),
        ] {
            let error = resolve(project, std::slice::from_ref(&target)).unwrap_err();
            assert_eq!(error.code(), code, "{error}");
            assert!(error.to_string().contains(says), "{error}");
            if code == ErrorCode::ContextTargetInvalid {
                let located = error.location().map(|at| at.path.to_str().unwrap());
                assert_eq!(located, Some(target.as_str()), "{error}");
            }
        }
        assert_eq!(
            resolve(&missing, &[]).unwrap_err().code(),
            ErrorCode::ConfigNotFound
        );
    }

    #[test]
    fn the_project_is_the_nearest_harness_toml_and_else_the_repository() {
        let (_temp, root) = repositories();
        for path in ["main/harness.toml", "outside/harness.toml"] {
            put(&root, path, &config::pinned(""));
        }
        put(&root, "outside/deep/a.md", "");
        for (cwd, project) in [
            ("main/apps", "main"),
            ("main/.claude/worktrees/wt/apps", "main"),
            ("main/templates/common", "main/templates/common"),
            ("sibling", "sibling"),
            ("outside/deep", "outside"),
        ] {
            assert_eq!(
                Project::find(&root.join(cwd)).unwrap(),
                at(&root.join(project)),
                "{cwd}"
            );
        }
        assert_eq!(
            Project::find(&root).unwrap(),
            Project::Missing {
                working_dir: root.clone()
            }
        );
        put(
            &root,
            "outside/harness.toml",
            "[meta]\nharnex_version = \"<0.1\"\n",
        );
        let error = Project::find(&root.join("outside/deep")).unwrap_err();
        assert_eq!(error.code(), ErrorCode::ConfigVersionMismatch);
    }

    #[test]
    fn a_project_below_its_repository_s_top_answers_for_its_own_files() {
        let (_temp, root) = repositories();
        let out = resolve(
            &at(&root.join("main/templates/common")),
            &["rules/a.md".into()],
        );
        assert_eq!(out.unwrap().required_instructions, ["CLAUDE.md"]);
    }

    #[test]
    fn resolve_loads_local_memory_only_along_target_ancestors() {
        let temp = fixture();
        for path in [
            "CLAUDE.local.md",
            "apps/CLAUDE.local.md",
            "apps/web/CLAUDE.local.md",
            "other/CLAUDE.local.md",
            "apps/.claude/CLAUDE.md",
        ] {
            put(temp.path(), path, "# Memory\n");
        }
        assert_eq!(
            resolve(&at(temp.path()), &[])
                .unwrap()
                .required_instructions,
            [
                "CLAUDE.md",
                ".claude/CLAUDE.md",
                "CLAUDE.local.md",
                ".claude/rules/always.md"
            ]
        );
        assert_eq!(
            resolve(&at(temp.path()), &["apps/web/new.ts".into()])
                .unwrap()
                .required_instructions,
            [
                "CLAUDE.md",
                ".claude/CLAUDE.md",
                "CLAUDE.local.md",
                ".claude/rules/always.md",
                ".claude/rules/web/style.md",
                "apps/CLAUDE.md",
                "apps/CLAUDE.local.md",
                "apps/web/CLAUDE.md",
                "apps/web/CLAUDE.local.md"
            ]
        );
    }

    #[test]
    fn rule_discovery_agrees_with_validator_for_markdown_files() {
        use crate::validate::SurfaceValidator;
        let temp = tempfile::tempdir().unwrap();
        for path in [
            ".claude/rules/.md",
            ".claude/rules/.hidden.md",
            ".claude/rules/.hidden/nested.md",
            ".claude/rules/nested/rule.md",
            ".claude/rules/not.MD",
            ".claude/rules/notes.txt",
        ] {
            put(temp.path(), path, "# Rule\n");
        }
        let pattern = crate::glob_root::rooted(temp.path(), rules::RuleValidator::GLOB).unwrap();
        let mut expected: Vec<String> = glob::glob(&pattern)
            .unwrap()
            .map(|entry| {
                entry
                    .unwrap()
                    .strip_prefix(temp.path())
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        expected.sort();
        let mut actual = resolve(&at(temp.path()), &[])
            .unwrap()
            .required_instructions;
        // Compare membership: Path orders components, whereas String orders bytes.
        actual.sort();
        assert_eq!(actual, expected);
        assert!(expected.contains(&".claude/rules/.md".into()));
    }

    #[test]
    fn resolve_loads_foundation_without_targets() {
        let temp = fixture();
        let out = resolve(&at(temp.path()), &[]).unwrap();
        assert!(out.targets.is_empty());
        assert_eq!(
            out.required_instructions,
            ["CLAUDE.md", ".claude/CLAUDE.md", ".claude/rules/always.md"]
        );
    }

    #[test]
    fn texts_hold_what_a_read_adds_and_with_no_target_what_a_session_starts_with() {
        let temp = fixture();
        let root = temp.path().canonicalize().unwrap();
        put(
            &root,
            ".claude/rules/web/style.md",
            "---\npaths: ['**/*.ts', 'apps/web/**/*.{ts,tsx}']\n---\n# Style\n",
        );
        put(&root, "apps/web/CLAUDE.md", "# Web\n@AGENTS.md\n");
        put(
            &root,
            ".claude/rules/any.md",
            "---\npaths: ['**/*.ts']\n---\n# Any\n",
        );
        let files = |inputs: &[String]| -> Vec<PathBuf> {
            texts(&at(&root), inputs)
                .unwrap()
                .into_iter()
                .map(|instruction| instruction.path)
                .collect()
        };
        let under = |paths: &[&str]| paths.iter().map(|path| root.join(path)).collect::<Vec<_>>();
        assert_eq!(
            files(&["apps/web/page.ts".into()]),
            under(&[
                ".claude/rules/web/style.md",
                "apps/web/CLAUDE.md",
                "apps/web/AGENTS.md",
                "apps/CLAUDE.md",
                ".claude/rules/any.md",
            ])
        );
        assert_eq!(
            files(&[]),
            under(&["CLAUDE.md", ".claude/CLAUDE.md", ".claude/rules/always.md"])
        );
    }

    #[test]
    fn resolve_includes_ancestors_even_beside_agents_for_future_files() {
        let temp = fixture();
        let out = resolve(
            &at(temp.path()),
            &[
                "./apps/web/new/page.tsx".into(),
                "apps/web/new/page.tsx".into(),
            ],
        )
        .unwrap();
        assert_eq!(out.targets, ["apps/web/new/page.tsx"]);
        assert_eq!(
            out.required_instructions,
            [
                "CLAUDE.md",
                ".claude/CLAUDE.md",
                ".claude/rules/always.md",
                ".claude/rules/web/style.md",
                "apps/CLAUDE.md",
                "apps/web/CLAUDE.md"
            ]
        );
    }

    #[test]
    fn agents_md_is_required_where_this_machine_reads_it() {
        let temp = tempfile::tempdir().unwrap();
        // Each of the three CLAUDE files keeps its own directory's
        // `AGENTS.md` out.
        for path in [
            "AGENTS.md",
            "apps/AGENTS.md",
            "apps/web/CLAUDE.md",
            "apps/web/AGENTS.md",
            "apps/api/.claude/CLAUDE.md",
            "apps/api/AGENTS.md",
            "apps/cli/CLAUDE.local.md",
            "apps/cli/AGENTS.md",
        ] {
            put(temp.path(), path, "# Memory\n");
        }
        let target = [
            "apps/web/page.tsx".to_string(),
            "apps/api/main.rs".to_string(),
            "apps/cli/main.rs".to_string(),
        ];
        let out = resolve(&at(temp.path()), &target).unwrap();
        assert_eq!(
            out.required_instructions,
            [
                "AGENTS.md",
                "apps/AGENTS.md",
                "apps/cli/CLAUDE.local.md",
                "apps/web/CLAUDE.md"
            ]
        );

        put(temp.path(), "CLAUDE.local.md", "# Mine\n");
        let out = resolve(&at(temp.path()), &target).unwrap();
        assert_eq!(
            out.required_instructions,
            [
                "CLAUDE.local.md",
                "apps/cli/CLAUDE.local.md",
                "apps/web/CLAUDE.md"
            ]
        );
    }

    #[test]
    fn a_claude_file_above_the_repository_keeps_agents_md_out_on_this_machine() {
        let temp = tempfile::tempdir().unwrap();
        put(temp.path(), "repo/AGENTS.md", "# Memory\n");
        std::fs::create_dir(temp.path().join("repo/.git")).unwrap();
        let root = temp.path().join("repo");
        let out = resolve(&at(&root), &[]).unwrap();
        assert_eq!(out.required_instructions, ["AGENTS.md"]);

        put(temp.path(), "CLAUDE.md", "# Above\n");
        let out = resolve(&at(&root), &[]).unwrap();
        assert!(out.required_instructions.is_empty(), "{out:?}");
    }

    #[test]
    fn resolve_applies_a_slashless_glob_at_every_depth() {
        let temp = fixture();
        for (file, expected) in [
            ("README.md", true),
            ("apps/README.md", true),
            ("readme.MD", true),
            ("apps/page.tsx", false),
        ] {
            let out = resolve(&at(temp.path()), &[file.into()]).unwrap();
            assert_eq!(
                out.required_instructions
                    .contains(&".claude/rules/docs.md".into()),
                expected,
                "{file}"
            );
        }
    }

    #[test]
    fn resolve_names_a_rule_any_reading_of_its_paths_covers() {
        let temp = fixture();
        put(
            temp.path(),
            ".claude/rules/source.md",
            "---\npaths: ['src/**']\n---\n",
        );
        put(
            temp.path(),
            ".claude/rules/notes.md",
            "---\npaths: ['notes/*.md', '!notes/README.md']\n---\n",
        );
        put(
            temp.path(),
            ".claude/rules/folded.md",
            "---\npaths: ['LIB/*', '!docs/**']\n---\n",
        );
        put(
            temp.path(),
            ".claude/rules/dropped.md",
            "---\npaths: ['src/**', '!SRC/**']\n---\n",
        );
        for (file, rule) in [
            // Only with the trailing `/**` dropped: a `src` directory at any
            // depth.
            ("apps/src/a.ts", ".claude/rules/source.md"),
            // Only as written, case kept: the `!` glob leaves this one in.
            ("notes/readme.md", ".claude/rules/notes.md"),
            // Only case folded with the `/**` kept: dropped, `!docs` takes a
            // file named `docs` out at any depth.
            ("lib/docs", ".claude/rules/folded.md"),
            // Only the `/**` dropped with case kept: folded, `!SRC` would
            // take `src` back out.
            ("apps/src/a.ts", ".claude/rules/dropped.md"),
        ] {
            let out = resolve(&at(temp.path()), &[file.into()]).unwrap();
            assert!(out.required_instructions.contains(&rule.into()), "{file}");
        }
        let out = resolve(&at(temp.path()), &["notes/README.md".into()]).unwrap();
        assert!(
            !out.required_instructions
                .contains(&".claude/rules/notes.md".into()),
            "{out:?}"
        );
    }

    #[test]
    fn resolve_refuses_a_target_holding_a_line_terminator() {
        let temp = fixture();
        for path in [
            "apps/a\nb.ts",
            "apps\r/a.ts",
            "a\u{2028}/b.ts",
            "a\u{2029}.ts",
        ] {
            let error = resolve(&at(temp.path()), &[path.into()]).unwrap_err();
            assert!(
                error.to_string().contains("line terminator"),
                "{path}: {error}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn resolve_refuses_a_target_resolving_to_a_line_terminator() {
        let temp = fixture();
        put(temp.path(), "apps/x\ry/a.ts", "");
        std::os::unix::fs::symlink("apps/x\ry/a.ts", temp.path().join("alias.ts")).unwrap();
        std::os::unix::fs::symlink("apps", temp.path().join("x\ry")).unwrap();
        for target in ["alias.ts", "x\ry/a.ts"] {
            let error = resolve(&at(temp.path()), &[target.into()]).unwrap_err();
            assert!(error.to_string().contains("line terminator"), "{error}");
        }
    }

    #[test]
    fn resolve_rejects_ambiguous_targets() {
        let temp = fixture();
        for path in [
            "",
            ".",
            "..",
            "apps/../README.md",
            "apps",
            "apps\\web",
            "CLAUDE.md/child",
        ] {
            let error = resolve(&at(temp.path()), &[path.into()]).unwrap_err();
            assert_eq!(
                error.code(),
                ErrorCode::ContextTargetInvalid,
                "{path}: {error}"
            );
        }
        let absolute = temp.path().join("CLAUDE.md").to_str().unwrap().to_owned();
        for path in ["CLAUDE.md".to_owned(), absolute] {
            assert_eq!(
                resolve(&at(temp.path()), &[path]).unwrap().targets,
                ["CLAUDE.md"]
            );
        }
    }

    #[test]
    fn resolve_fails_closed_on_every_malformed_rule() {
        let temp = fixture();
        for rule in [
            "---\npaths: [\n---\n",
            "---\npaths: [42]\n---\n",
            "---\npaths: ['[']\n---\n",
            "---\npaths: 'docs/[a,b]*.md'\n---\n",
            "---\npaths: ['ok']\n",
        ] {
            put(temp.path(), ".claude/rules/bad.md", rule);
            assert!(resolve(&at(temp.path()), &[]).is_err(), "{rule}");
        }
    }

    #[test]
    fn resolve_reads_pathless_and_empty_scope_consistently() {
        let temp = fixture();
        for scope in ["null", "[]", "''", "['']"] {
            put(
                temp.path(),
                ".claude/rules/empty.md",
                &format!("---\npaths: {scope}\n---\n"),
            );
            assert!(
                resolve(&at(temp.path()), &[])
                    .unwrap()
                    .required_instructions
                    .contains(&".claude/rules/empty.md".into())
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn resolve_checks_each_symlink_boundary() {
        use std::os::unix::fs::symlink;
        let temp = fixture();
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), temp.path().join("outside")).unwrap();
        symlink("apps/web", temp.path().join("alias")).unwrap();
        assert!(resolve(&at(temp.path()), &["outside/new.ts".into()]).is_err());
        let aliased = resolve(&at(temp.path()), &["alias/new.ts".into()]).unwrap();
        assert!(
            aliased
                .required_instructions
                .contains(&"apps/web/CLAUDE.md".into())
        );
        assert!(
            aliased
                .required_instructions
                .contains(&".claude/rules/web/style.md".into())
        );
        symlink(
            outside.path().join("missing"),
            temp.path().join(".claude/rules/broken.md"),
        )
        .unwrap();
        assert!(resolve(&at(temp.path()), &[]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn resolve_refuses_a_target_through_a_link_pointing_at_nothing() {
        use std::os::unix::fs::symlink;
        let temp = fixture();
        symlink("missing.md", temp.path().join("apps/alias.md")).unwrap();
        symlink("nowhere", temp.path().join("apps/gone")).unwrap();
        for target in ["apps/alias.md", "apps/gone/new.ts"] {
            let error = resolve(&at(temp.path()), &[target.into()]).unwrap_err();
            assert_eq!(error.code(), ErrorCode::ContextTargetInvalid, "{error}");
            assert!(error.to_string().contains("points at nothing"), "{error}");
        }
        std::fs::remove_file(temp.path().join("apps/CLAUDE.md")).unwrap();
        symlink("missing.md", temp.path().join("apps/CLAUDE.md")).unwrap();
        let error = resolve(&at(temp.path()), &["apps/new.ts".into()]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::IoFailure, "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn resolve_rejects_broken_rule_directories() {
        use std::os::unix::fs::symlink;
        for link in [".claude", ".claude/rules", ".claude/rules/shared"] {
            let temp = tempfile::tempdir().unwrap();
            let target = temp.path().join(link);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            symlink("missing", &target).unwrap();
            let error = resolve(&at(temp.path()), &[]).unwrap_err().to_string();
            let cause = std::io::Error::from_raw_os_error(2).to_string();
            assert!(error.contains(&cause), "{link}: {error}");
        }
    }

    #[test]
    fn containment_preserves_non_directory_errors() {
        let temp = tempfile::tempdir().unwrap();
        put(temp.path(), "file", "content");
        let root = temp.path().canonicalize().unwrap();
        assert!(matches!(
            contained(&root, &root.join("file/child")),
            Err(Error::IoFailure { .. })
        ));
    }

    #[test]
    fn resolve_accepts_absent_directives_and_ignores_non_markdown_entries() {
        let temp = tempfile::tempdir().unwrap();
        assert!(
            resolve(&at(temp.path()), &[])
                .unwrap()
                .required_instructions
                .is_empty()
        );
        put(temp.path(), ".claude/rules/notes.txt", "---\npaths: [\n");
        std::fs::create_dir_all(temp.path().join(".claude/rules/empty.md")).unwrap();
        assert!(
            resolve(&at(temp.path()), &[])
                .unwrap()
                .required_instructions
                .is_empty()
        );
    }

    #[test]
    fn resolve_rejects_directive_type_mismatches() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join("CLAUDE.md")).unwrap();
        assert!(resolve(&at(temp.path()), &[]).is_err());
        let temp = tempfile::tempdir().unwrap();
        put(temp.path(), ".claude/rules", "not a directory");
        assert!(resolve(&at(temp.path()), &[]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn resolve_unions_alias_and_real_scopes_without_repeating_memory() {
        use std::os::unix::fs::symlink;
        let temp = fixture();
        symlink("apps/web", temp.path().join("alias")).unwrap();
        put(
            temp.path(),
            ".claude/rules/alias.md",
            "---\npaths: ['alias/**']\n---\n",
        );
        let result = resolve(&at(temp.path()), &["alias/future.ts".into()]).unwrap();
        assert_eq!(result.targets, ["alias/future.ts"]);
        for required in [
            ".claude/rules/alias.md",
            ".claude/rules/web/style.md",
            "apps/CLAUDE.md",
            "apps/web/CLAUDE.md",
        ] {
            assert_eq!(
                result
                    .required_instructions
                    .iter()
                    .filter(|p| p.as_str() == required)
                    .count(),
                1,
                "{required}"
            );
        }
        assert!(
            !result
                .required_instructions
                .contains(&"alias/CLAUDE.md".into())
        );
        assert_eq!(
            result
                .required_instructions
                .iter()
                .filter(|path| path.ends_with("CLAUDE.md"))
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [
                "CLAUDE.md",
                ".claude/CLAUDE.md",
                "apps/CLAUDE.md",
                "apps/web/CLAUDE.md"
            ]
        );

        symlink(".", temp.path().join("self")).unwrap();
        put(
            temp.path(),
            ".claude/rules/self.md",
            "---\npaths: ['self/**']\n---\n",
        );
        let result = resolve(&at(temp.path()), &["self/apps/web/new.ts".into()]).unwrap();
        assert_eq!(result.targets, ["self/apps/web/new.ts"]);
        for required in [".claude/rules/self.md", ".claude/rules/web/style.md"] {
            assert!(
                result.required_instructions.contains(&required.into()),
                "{required}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn resolve_deduplicates_instruction_aliases_across_layers() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        put(temp.path(), ".claude/rules/shared.md", "# Shared\n");
        symlink(".claude/rules/shared.md", temp.path().join("CLAUDE.md")).unwrap();
        symlink("shared.md", temp.path().join(".claude/rules/alias.md")).unwrap();
        assert_eq!(
            resolve(&at(temp.path()), &[])
                .unwrap()
                .required_instructions,
            [".claude/rules/shared.md"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn resolve_rejects_rule_directory_cycles() {
        let temp = fixture();
        std::os::unix::fs::symlink(".", temp.path().join(".claude/rules/loop")).unwrap();
        assert!(resolve(&at(temp.path()), &[]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn resolve_rejects_external_instruction_links_but_reads_internal_links() {
        use std::os::unix::fs::symlink;
        for instruction in [
            "CLAUDE.md",
            ".claude/CLAUDE.md",
            ".claude/rules/shared.md",
            "src/CLAUDE.md",
        ] {
            let temp = tempfile::tempdir().unwrap();
            let outside = tempfile::tempdir().unwrap();
            put(outside.path(), "instruction.md", "# External\n");
            let path = temp.path().join(instruction);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            symlink(outside.path().join("instruction.md"), &path).unwrap();
            assert!(
                resolve(&at(temp.path()), &["src/new.rs".into()]).is_err(),
                "{instruction}"
            );
        }
        let temp = tempfile::tempdir().unwrap();
        put(temp.path(), "shared/instruction.md", "# Shared\n");
        symlink("shared/instruction.md", temp.path().join("CLAUDE.md")).unwrap();
        assert_eq!(
            resolve(&at(temp.path()), &[])
                .unwrap()
                .required_instructions,
            ["shared/instruction.md"]
        );
    }
}
