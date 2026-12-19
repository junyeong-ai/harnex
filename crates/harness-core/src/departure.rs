//! # departure — the instructions a project held where its work left a ref
//!
//! `[validate] budget_base` grades a budget by what has grown since `HEAD` left
//! a ref, so each budget measures the past with the reader that measures the
//! present. [`Departure::of`] writes the files that reader opens, as the tree of
//! the commit they share holds them, into a temporary directory, and
//! [`Departure::measured`] hands it over as a [`Checkout`] standing in the
//! repository's place.
//!
//! Which files those are is found in the tree as a session finds them on disk,
//! through every link and submodule it passes: each level's memory files, rules
//! and definitions, the project's settings, the memory files of the directories
//! asked about, and whatever a memory file or a rule imports, whatever its name.
//! A submodule holds what its commit does where this clone has it checked out,
//! and nothing elsewhere, as the checkout does.
//!
//! ## What this module refuses to do
//!
//! - Never read what no reader opens. A project over its budget pays for this
//!   on every check, beside however many assets its tree holds, and a partial
//!   clone lacks blobs that decide nothing.
//! - Never take a file's bytes from a checkout or through one's filters: an
//!   attribute committed since would put today's size in the past.
//! - Never write through a link. A tree's paths and links are its authors', so
//!   every directory and file is written before the first link is, and nothing
//!   after the last.
//! - Never answer for a past it cannot measure. The configuration named a ref
//!   to answer from, and growth read as none, or a budget passed over, would
//!   let through what the budget exists to refuse.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};

use crate::always_loaded::{self, Checkout};
use crate::error::{Error, Result};
use crate::git::{self, Blobs, Failure, Held, Spelling};
use crate::path_guard;

/// What git answers of a past commit.
type Read<T> = std::result::Result<T, Failure>;

/// The instructions of a past commit, written out to be read.
pub(crate) struct Departure<'a> {
    /// Removes the files when dropped.
    _temporary: tempfile::TempDir,
    /// Where they stand, canonical.
    copy: PathBuf,
    checkout: Checkout,
    reference: &'a str,
}

impl<'a> Departure<'a> {
    /// The instructions the project at `project` held where `HEAD` left
    /// `reference`, those a read of a file in each of `directories`, relative
    /// to the project, loads among them.
    pub(crate) fn of(
        project: &Path,
        reference: &'a str,
        directories: &HashSet<&Path>,
    ) -> Result<Self> {
        let unanswered = |Failure(message)| Error::CheckGitFailure { message };
        let project = Checkout::here(project)?.project;
        let io = |e: std::io::Error| unanswered(Failure(format!("a temporary directory: {e}")));
        let temporary = tempfile::tempdir().map_err(io)?;
        let copy = temporary.path().canonicalize().map_err(io)?;
        let mut tree = Tree::of(&project, reference).map_err(unanswered)?;
        let project = tree.project(&project).map_err(unanswered)?;
        tree.read_instructions(&project, directories)
            .and_then(|()| tree.write(&copy, &project))
            .map_err(unanswered)?;
        let project = always_loaded::moved(&project, &tree.top, &copy);
        Ok(Self {
            checkout: Checkout::copied(project, &copy, &tree.top),
            _temporary: temporary,
            copy,
            reference,
        })
    }

    /// What `measure` reads of them, or why the run has no past to hold a
    /// budget to, each path named as the project spells it.
    pub(crate) fn measured<T>(&self, measure: impl FnOnce(&Checkout) -> Result<T>) -> Result<T> {
        measure(&self.checkout).map_err(|e| {
            let copy = format!("{}/", self.copy.display());
            let at = match e.location() {
                Some(at) => format!("{}: ", at.path.as_path().display()),
                None => String::new(),
            };
            let reason = format!("{at}{e}").replace(&copy, "");
            let reference = self.reference;
            Error::CheckGitFailure {
                message: format!(
                    "the instructions held where `HEAD` left `{reference}` cannot be measured, so \
                     neither can what has grown since: {reason}. Correct it on `{reference}` \
                     first, or name the commit that corrects it in `[validate] budget_base`"
                ),
            }
        })
    }
}

/// What a commit's tree holds at a path.
enum Node {
    Directory(BTreeMap<OsString, Node>),
    File(Blob),
    Link(Blob),
    /// A repository of its own, not yet opened, at the commit named.
    Submodule(String),
}

/// A blob by its name in one of [`Tree::repositories`].
#[derive(Clone)]
struct Blob {
    repository: usize,
    object: String,
}

/// Where a path leads, as a path of the repository.
enum Led {
    File(PathBuf),
    Directory(PathBuf),
    /// Out of the repository, where the tree says nothing.
    Outside,
    Nothing,
}

/// The tree of a past commit, and what of it has been read. Every path is
/// absolute, as the repository's own checkout would hold it, so a link or an
/// import that names the repository by its absolute path leads into the tree.
struct Tree {
    /// The repository's top, canonical.
    top: PathBuf,
    root: Node,
    /// How the checkout's file system matches a name to one the tree holds.
    spelling: Spelling,
    repositories: Vec<Blobs>,
    /// The files read, with their bytes.
    files: BTreeMap<PathBuf, Vec<u8>>,
    /// The directories a glob searched or a link's target climbs out of.
    directories: BTreeSet<PathBuf>,
    /// The links that lead to either, or out of the repository.
    links: BTreeSet<PathBuf>,
    /// Where each link read points, as committed.
    targets: HashMap<PathBuf, PathBuf>,
    /// Each memory file read, with the shallowest import hop it was reached at.
    memory: HashMap<PathBuf, usize>,
}

impl Tree {
    /// The tree where `HEAD` left `reference`, for the repository holding
    /// `project`, a canonical path.
    fn of(project: &Path, reference: &str) -> Read<Self> {
        let commit = git::departure(project, reference)?;
        let below = git::prefix(project)?.components().count();
        let top = project.ancestors().nth(below);
        let top = top.expect("a project lies below its repository's top");
        Ok(Self {
            top: top.to_path_buf(),
            root: directory(0, git::tree(top, &commit)?)?,
            spelling: Spelling::of(top)?,
            repositories: vec![Blobs::of(top)?],
            files: BTreeMap::new(),
            directories: BTreeSet::new(),
            links: BTreeSet::new(),
            targets: HashMap::new(),
            memory: HashMap::new(),
        })
    }

    /// Where the tree holds the directory `project`: itself, unless a link
    /// stood on its path. One the tree does not hold is empty.
    fn project(&mut self, project: &Path) -> Read<PathBuf> {
        Ok(match self.follow(project)?.0 {
            Led::Directory(at) => at,
            _ => project.to_path_buf(),
        })
    }

    /// Read every file a reader of `project`'s instructions opens.
    fn read_instructions(&mut self, project: &Path, directories: &HashSet<&Path>) -> Read<()> {
        let top = self.top.clone();
        let levels: Vec<&Path> = project
            .ancestors()
            .take_while(|level| level.starts_with(&top))
            .collect();
        for level in &levels {
            for rule in self.discover(level, always_loaded::RULE_GLOB)? {
                self.read_memory(&rule, 0)?;
            }
            for glob in always_loaded::DEFINITION_GLOBS {
                for definition in self.discover(level, glob)? {
                    self.read(&definition)?;
                }
            }
        }
        self.read(&project.join(always_loaded::SETTINGS_FILE))?;
        let directories = directories.iter().map(|below| project.join(below));
        for directory in levels
            .iter()
            .map(|level| level.to_path_buf())
            .chain(directories)
        {
            for name in always_loaded::CLAUDE_MEMORY_NAMES
                .iter()
                .chain(always_loaded::AGENTS_MEMORY_NAMES)
            {
                self.read_memory(&directory.join(name), 0)?;
            }
        }
        Ok(())
    }

    /// Read the memory file at `path` and each file its imports reach, `hops`
    /// imports into a chain.
    fn read_memory(&mut self, path: &Path, hops: usize) -> Read<()> {
        let Some(file) = self.read(path)? else {
            return Ok(());
        };
        if self.memory.get(&file).is_some_and(|&read| read <= hops) {
            return Ok(());
        }
        self.memory.insert(file.clone(), hops);
        if hops == always_loaded::MAX_IMPORT_HOPS {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&self.files[&file]).into_owned();
        let from = file.parent().unwrap_or(&self.top).to_path_buf();
        for import in always_loaded::imported_paths(&text) {
            if let Some(path) = always_loaded::normalize(&from.join(import)) {
                self.read_memory(&path, hops + 1)?;
            }
        }
        Ok(())
    }

    /// Read the file `path` leads to, or `None` where it leads to none.
    fn read(&mut self, path: &Path) -> Read<Option<PathBuf>> {
        let (led, passed) = self.follow(path)?;
        let file = match led {
            Led::File(file) => file,
            Led::Outside => {
                self.links.extend(passed);
                return Ok(None);
            }
            Led::Directory(_) | Led::Nothing => return Ok(None),
        };
        self.links.extend(passed);
        if !self.files.contains_key(&file)
            && let Some(Node::File(blob)) = self.node(&file)
        {
            let bytes = self.bytes(&file, blob.clone())?;
            self.files.insert(file.clone(), bytes);
        }
        Ok(Some(file))
    }

    /// The files `glob`, written below `level`, finds.
    fn discover(&mut self, level: &Path, glob: &str) -> Read<BTreeSet<PathBuf>> {
        let steps: Vec<&str> = glob.split('/').collect();
        let mut found = BTreeSet::new();
        // Links may lead back to a directory above them: one read at the same
        // step of the glob finds nothing new.
        let mut seen = HashSet::new();
        let mut pending = vec![(0, level.to_path_buf())];
        while let Some((step, at)) = pending.pop() {
            if !seen.insert((step, at.clone())) {
                continue;
            }
            let glob = steps[step];
            let held = match self.node(&at) {
                Some(Node::Directory(held)) => held,
                _ => continue,
            };
            let pattern = glob::Pattern::new(glob).expect("the readers' globs parse");
            // A name written out is looked up, as the file system spells it.
            let names: Vec<OsString> = match glob.contains('*') {
                true => held
                    .keys()
                    .filter(|name| name.to_str().is_some_and(|name| pattern.matches(name)))
                    .cloned()
                    .collect(),
                false => vec![glob.into()],
            };
            let next = match glob {
                "**" => {
                    pending.push((step + 1, at.clone()));
                    step
                }
                _ => step + 1,
            };
            for name in names {
                let (led, passed) = self.follow(&at.join(name))?;
                match led {
                    Led::File(file) if next == steps.len() => {
                        found.insert(file);
                    }
                    Led::Directory(below) if next < steps.len() => {
                        self.directories.insert(below.clone());
                        pending.push((next, below));
                    }
                    Led::Outside => {}
                    _ => continue,
                }
                self.links.extend(passed);
            }
        }
        Ok(found)
    }

    /// Where `path` leads, a component at a time as the system resolves it,
    /// each link's target taking the link's place, and the links passed.
    fn follow(&mut self, path: &Path) -> Read<(Led, Vec<PathBuf>)> {
        // A path that ends in a separator leads to a directory alone, which a
        // last step that stays where it is holds it to.
        let steps = |path: &Path| -> Vec<PathBuf> {
            let directory = path.as_os_str().as_bytes().ends_with(b"/");
            directory
                .then(|| PathBuf::from("."))
                .into_iter()
                .chain(
                    path.components()
                        .rev()
                        .map(|step| PathBuf::from(step.as_os_str())),
                )
                .collect()
        };
        let mut rest = steps(path);
        let mut at = PathBuf::new();
        let mut passed = Vec::new();
        while let Some(step) = rest.pop() {
            match step.components().next() {
                Some(Component::CurDir) => {}
                Some(Component::ParentDir) => {
                    // The copy's own resolution climbs out of it too.
                    if at.starts_with(&self.top) {
                        self.directories.insert(at.clone());
                    }
                    at.pop();
                }
                _ => at.push(self.spelled(&at, step)),
            }
            if !at.starts_with(&self.top) {
                continue;
            }
            if let Some(Node::Submodule(commit)) = self.node(&at) {
                let commit = commit.clone();
                self.open(&at, &commit)?;
            }
            match self.node(&at) {
                Some(Node::Directory(_)) => {}
                Some(Node::File(_)) if rest.is_empty() => return Ok((Led::File(at), passed)),
                Some(Node::Link(blob)) if passed.len() < git::MAX_LINKS => {
                    let blob = blob.clone();
                    rest.extend(steps(&self.target(&at, blob)?));
                    passed.push(at.clone());
                    at.pop();
                }
                _ => return Ok((Led::Nothing, passed)),
            }
        }
        let led = match at.starts_with(&self.top) {
            true => Led::Directory(at),
            false => Led::Outside,
        };
        Ok((led, passed))
    }

    /// `name` as the tree spells it in `directory`, where it holds one the
    /// checkout's file system reads as the same.
    fn spelled(&self, directory: &Path, name: PathBuf) -> PathBuf {
        let Some(Node::Directory(held)) = self.node(directory) else {
            return name;
        };
        if held.contains_key(name.as_os_str()) {
            return name;
        }
        let alike = |name: &OsStr| self.spelling.alike_on_disk(name.to_str()?);
        let Some(key) = alike(name.as_os_str()) else {
            return name;
        };
        held.keys()
            .find(|held| alike(held).as_ref() == Some(&key))
            .map_or(name, PathBuf::from)
    }

    /// Where the link at `link` points, as committed.
    fn target(&mut self, link: &Path, blob: Blob) -> Read<PathBuf> {
        if let Some(target) = self.targets.get(link) {
            return Ok(target.clone());
        }
        let target = PathBuf::from(OsString::from_vec(self.bytes(link, blob)?));
        self.targets.insert(link.to_path_buf(), target.clone());
        Ok(target)
    }

    fn bytes(&mut self, path: &Path, blob: Blob) -> Read<Vec<u8>> {
        self.repositories[blob.repository]
            .read(&blob.object)
            .map_err(|Failure(message)| {
                let path = path.strip_prefix(&self.top).unwrap_or(path).display();
                Failure(format!("`{path}` as a past commit held it: {message}"))
            })
    }

    /// Put what the submodule at `path` holds at `commit` in its place.
    fn open(&mut self, path: &Path, commit: &str) -> Read<()> {
        let below = path.strip_prefix(&self.top).expect("a path of the tree");
        let mut held = Node::Directory(BTreeMap::new());
        if always_loaded::is_checkout_top(path) {
            let entries = git::tree(path, commit).map_err(|Failure(message)| {
                Failure(format!("the submodule `{}`: {message}", below.display()))
            })?;
            held = directory(self.repositories.len(), entries)?;
            self.repositories.push(Blobs::of(path)?);
        }
        let place = below
            .components()
            .try_fold(&mut self.root, |node, step| match node {
                Node::Directory(held) => held.get_mut(step.as_os_str()),
                _ => None,
            });
        *place.expect("the submodule was found there") = held;
        Ok(())
    }

    fn node(&self, path: &Path) -> Option<&Node> {
        path.strip_prefix(&self.top).ok()?.components().try_fold(
            &self.root,
            |node, step| match node {
                Node::Directory(held) => held.get(step.as_os_str()),
                _ => None,
            },
        )
    }

    /// Write what was read to `copy`, a repository's top of its own holding
    /// `project`, whether or not the tree held it.
    fn write(&self, copy: &Path, project: &Path) -> Read<()> {
        let place = |path: &Path| always_loaded::moved(path, &self.top, copy);
        let failed = |path: &Path| {
            let path = path.display().to_string();
            move |e: std::io::Error| Failure(format!("{path}: {e}"))
        };
        let create =
            |directory: &Path| std::fs::create_dir_all(directory).map_err(failed(directory));
        create(&copy.join(".git"))?;
        create(&place(project))?;
        for directory in &self.directories {
            create(&place(directory))?;
        }
        for (file, bytes) in &self.files {
            path_guard::write_atomic(&place(file), bytes).map_err(|e| Failure(e.to_string()))?;
        }
        for link in &self.links {
            create(&place(link.parent().unwrap_or(&self.top)))?;
        }
        for link in &self.links {
            let target = place(&points_at(link, &self.targets[link]));
            let link = place(link);
            std::os::unix::fs::symlink(target, &link).map_err(failed(&link))?;
        }
        Ok(())
    }
}

/// The absolute path the link at `link` points at with `target`. The directory
/// a tree holds a link in is no link itself, so the steps `target` climbs
/// before it names anything climb as they are written.
fn points_at(link: &Path, target: &Path) -> PathBuf {
    let mut at = link.to_path_buf();
    at.pop();
    let mut steps = target.components().peekable();
    while steps.next_if_eq(&Component::ParentDir).is_some() {
        at.pop();
    }
    at.extend(steps);
    at
}

/// `entries` of the repository at `repository` as the directory holding them.
fn directory(repository: usize, entries: Vec<(PathBuf, Held)>) -> Read<Node> {
    let mut root = BTreeMap::new();
    for (path, held) in entries {
        let blob = |object| Blob { repository, object };
        let node = match held {
            Held::File(object) => Node::File(blob(object)),
            Held::Link(object) => Node::Link(blob(object)),
            Held::Submodule(commit) => Node::Submodule(commit),
        };
        // No commit git makes holds one, nor a file and a directory of one name.
        let refused = || {
            Failure(format!(
                "a past commit holds `{}`, which git would not check out",
                path.display()
            ))
        };
        let (Some(name), Some(parent)) = (path.file_name(), path.parent()) else {
            return Err(refused());
        };
        let mut directory = &mut root;
        for step in parent.components() {
            let Component::Normal(step) = step else {
                return Err(refused());
            };
            let below = directory
                .entry(step.to_owned())
                .or_insert_with(|| Node::Directory(BTreeMap::new()));
            let Node::Directory(below) = below else {
                return Err(refused());
            };
            directory = below;
        }
        if directory.insert(name.to_owned(), node).is_some() {
            return Err(refused());
        }
    }
    Ok(Node::Directory(root))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::context::{self, ReadNames};

    fn put(root: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            path_guard::write_atomic(&root.join(path), text.as_bytes()).unwrap();
        }
    }

    fn git(root: &Path, args: &[&str]) {
        let output = git::command(root)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["-c", "protocol.file.allow=always"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
    }

    fn commit(root: &Path) {
        git(root, &["add", "--all"]);
        git(root, &["commit", "-qm", "base"]);
    }

    /// A budget is graded by the difference of two readings, so whatever a
    /// reader passes through on disk has to read alike from the commit: each
    /// kind of member and each way to one, from the repository's top and from
    /// a project below it.
    #[test]
    fn an_untouched_project_reads_the_same_where_it_left_a_ref() {
        let shared = tempfile::tempdir().unwrap();
        put(
            shared.path(),
            &[
                ("rule.md", "from a submodule\n@more.txt\n"),
                ("more.txt", "more\n"),
            ],
        );
        git(shared.path(), &["init", "-q"]);
        commit(shared.path());

        let temporary = tempfile::tempdir().unwrap();
        let beside = temporary.path().canonicalize().unwrap();
        put(
            &beside,
            &[("outside/SKILL.md", "---\ndescription: outside\n---\n")],
        );
        let root = &beside.join("repository");
        let import_by_path = format!("@{}\n", root.join("docs/absolute.txt").display());
        let exclude_by_path = serde_json::json!({
            "claudeMdExcludes": [root.join("ai/rules/excluded.md")],
            "outputStyle": "terse",
        })
        .to_string();
        put(
            root,
            &[
                (
                    ".cursorrules",
                    "top\n@package.json\n@linked/notes.txt\n@docs/one.txt\n@docs/missing.txt\n@docs/other-case.txt\n",
                ),
                ("package.json", "{}\n"),
                ("docs/notes.txt", "notes\n"),
                ("docs/one.txt", "1\n@two.txt\n"),
                ("docs/two.txt", "2\n@three.txt\n"),
                ("docs/three.txt", "3\n@four.txt\n"),
                ("docs/four.txt", "4\n@five.txt\n"),
                ("docs/five.txt", "past the last hop\n"),
                ("docs/\u{f6}ffnung.txt", "in another case\n"),
                ("docs/climbed.txt", "past a directory nothing reads\n"),
                ("docs/unread.txt", "named as a directory\n"),
                ("passed/unread.bin", ""),
                ("docs/absolute.txt", "named from the root of the disk\n"),
                ("ai/settings.json", &exclude_by_path),
                ("ai/rules/all.md", &import_by_path),
                ("ai/rules/excluded.md", "excluded\n"),
                ("ai/rules/real.md", "---\npaths: ['real/**']\n---\nreal\n"),
                ("ai/skills/a/SKILL.md", "---\ndescription: a skill\n---\n"),
                ("ai/skills/a/reference.md", "read on demand\n"),
                ("ai/skills/lower/skill.md", "---\ndescription: lower\n---\n"),
                ("ai/rules/assets/logo.svg", "<svg/>\n"),
                ("ai/commands/x/y.md", "---\ndescription: a command\n---\n"),
                (
                    "ai/agents/b.md",
                    "---\nname: b\ndescription: an agent\n---\n",
                ),
                ("ai/output-styles/s.md", "---\nname: terse\n---\nstyle\n"),
                ("elsewhere/linked.md", "a linked rule\n"),
                (
                    "elsewhere/skill/SKILL.md",
                    "---\ndescription: linked\n---\n",
                ),
                ("real/CLAUDE.md", "beside the real file\n"),
                ("real/impl.ts", ""),
                ("apps/web/CLAUDE.md", "web\n@../../docs/two.txt\n"),
                (
                    "apps/web/.claude/rules/src.md",
                    "---\npaths: ['src/**']\n---\nsrc\n",
                ),
                (
                    "apps/web/.claude/commands.d/z.txt",
                    "what no definition is\n",
                ),
                ("apps/web/src/CLAUDE.md", "src\n"),
                ("apps/web/src/a.ts", ""),
            ],
        );
        for (link, target) in [
            ("CLAUDE.md", ".cursorrules"),
            (".claude", "ai"),
            ("linked", "docs"),
            ("alias.ts", "real/impl.ts"),
            ("ai/rules/linked.md", "../../elsewhere/linked.md"),
            ("ai/rules/drawings", "assets"),
            ("ai/rules/notes", "../../docs/notes.txt"),
            ("ai/rules/climbs.md", "../../passed/../docs/climbed.txt"),
            ("apps/web/.claude/CLAUDE.md", "../../../docs/unread.txt/"),
            ("docs/other-case.txt", "\u{d6}ffnung.txt"),
            ("ai/skills/linked", "../../elsewhere/skill"),
            ("ai/skills/dangling", "nowhere"),
            ("ai/skills/outside", "../../../outside"),
            ("apps/web/.claude/commands", "commands.d"),
            ("apps/web/.claude/commands.d/loop", "."),
        ] {
            symlink(target, root.join(link)).unwrap();
        }
        symlink(
            root.join("docs/notes.txt"),
            root.join("ai/rules/by-path.md"),
        )
        .unwrap();
        git(root, &["init", "-q", "-b", "trunk"]);
        let shared = shared.path().to_str().unwrap();
        git(
            root,
            &["submodule", "--quiet", "add", shared, "ai/rules/shared"],
        );
        commit(root);

        // A name in another case is a member where the file system finds it.
        let found = |name: &str| usize::from(root.join(name).exists());
        let folded = found("ai/skills/lower/SKILL.md") + found("docs/other-case.txt");
        for (project, files, members) in [
            (
                ".",
                ["alias.ts", "real/impl.ts", "docs/one.txt"],
                18 + folded,
            ),
            (
                "apps/web",
                ["src/a.ts", "CLAUDE.md", "src/CLAUDE.md"],
                20 + folded,
            ),
        ] {
            let project = root.join(project);
            let here = Checkout::here(&project).unwrap();
            let names = ReadNames::of(&here, &files.map(str::to_owned));
            let reading = |checkout: &Checkout| {
                let loads = context::read_loads(checkout, &names)?;
                let (loaded, added) =
                    always_loaded::resolve_with_reads(checkout, &loads.instructions)?;
                assert_eq!(loaded.members.len(), members, "{:#?}", loaded.members);
                Ok(format!("{loaded:#?}\n{added:#?}\n{:?}", loads.loads))
            };
            let then = Departure::of(&project, "trunk", &names.directories()).unwrap();
            assert_eq!(then.measured(reading).unwrap(), reading(&here).unwrap());
        }
    }

    #[test]
    fn a_tree_is_written_below_its_copy_whatever_its_links_name() {
        let outside = tempfile::tempdir().unwrap();
        let copy = tempfile::tempdir().unwrap();
        git(copy.path(), &["init", "-q"]);
        let top = PathBuf::from("/repository");
        let link = |name: &str| top.join(name);
        // Two names one file system holds as one pass for a link and a
        // directory of one name.
        let tree = Tree {
            root: Node::Directory(BTreeMap::new()),
            spelling: Spelling::of(copy.path()).ok().unwrap(),
            repositories: Vec::new(),
            directories: BTreeSet::new(),
            files: BTreeMap::from([(link("a/CLAUDE.md"), b"file".to_vec())]),
            links: BTreeSet::from([link("a"), link("b"), link("b/c")]),
            targets: HashMap::from([
                (link("a"), outside.path().to_path_buf()),
                (link("b"), outside.path().to_path_buf()),
                (link("b/c"), "a".into()),
            ]),
            memory: HashMap::new(),
            top: top.clone(),
        };
        assert!(tree.write(copy.path(), &top).is_err());
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_path_no_checkout_holds_is_refused() {
        let file = |path: &str| (PathBuf::from(path), Held::File(String::new()));
        assert!(directory(0, vec![file("a/b"), file("a/c"), file("d")]).is_ok());
        for paths in [
            ["../a", "b"],
            ["a/../../b", "c"],
            ["/a", "b"],
            ["a", "a/b"],
            ["a/b", "a"],
        ] {
            assert!(directory(0, paths.map(file).into()).is_err(), "{paths:?}");
        }
    }
}
