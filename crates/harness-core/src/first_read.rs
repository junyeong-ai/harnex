//! # first_read — what a session holds once it reads one of the project's files
//!
//! A read of a file brings in the path-scoped rules whose `paths:` cover it
//! and the memory files of each directory above it, on top of what every
//! session holds from launch. [`over_budget`] measures that load for each of
//! the project's files and holds it to `[validate.rules]
//! max_first_read_chars`: the always-loaded set as `always_loaded` counts it,
//! plus each instruction `context` names for the file beyond it, counted as a
//! member of that set is — with every file its imports reach, each file once.
//!
//! Files over the budget share their remedies — cutting a contributor lowers
//! every read that loads it — so the finding stands for all of them: how many
//! files are over, the heaviest, and the contributors ranked by the
//! characters each adds across the reads over the budget, each brought in by
//! a read named with how many project files load it, which is how a broad
//! glob shows. One budget covers such a glob without a second threshold,
//! because it raises every file it reaches. A finding per file, or per set of
//! instructions files share, would repeat the same few contributors once per
//! file or set, and a repository whose broad rules meet narrow ones has
//! hundreds of distinct sets.
//!
//! ## What this module refuses to do
//!
//! - Never counts what one developer's own files decide — a
//!   `CLAUDE.local.md`, a CLAUDE file above the repository — since a gate
//!   that read them would answer differently on each machine; `context`'s
//!   every-clone reading names the instructions.
//! - Never measures a file the project does not own: the files are the ones
//!   its caller lists from git.
//! - Never counts tokens, for the reason `always_loaded` gives.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::always_loaded::{self, AlwaysLoaded, Member};
use crate::context::{self, ReadLoads};
use crate::envelope::{Finding, Location, Severity};
use crate::error::{Error, Result};
use crate::git;

/// How many contributors a finding names, largest first.
const NAMED_CONTRIBUTORS: usize = 5;

/// What a first read of each of a project's files puts in a session.
struct Reads {
    loads: ReadLoads,
    /// What every session holds from launch.
    loaded: AlwaysLoaded,
    /// What each instruction of `loads` adds to it, its imports included.
    added: Vec<Vec<Member>>,
    /// The characters each file's read brings in beyond `loaded`.
    brought: Vec<usize>,
}

impl Reads {
    fn of(project: &Path, files: &[String]) -> Result<Self> {
        let loads = context::read_loads(project, files)?;
        let (loaded, added) = always_loaded::resolve_with_reads(project, &loads.instructions)?;
        // Files whose reads load the same instructions load the same
        // characters: each set is summed once. A file two of a set's
        // instructions import is in the session once.
        let mut by_set: HashMap<&[usize], usize> = HashMap::new();
        let brought = loads
            .loads
            .iter()
            .map(|set| {
                *by_set.entry(set.as_slice()).or_insert_with(|| {
                    let mut counted = HashSet::new();
                    set.iter()
                        .flat_map(|&instruction| &added[instruction])
                        .filter(|member| counted.insert(member.path.as_str()))
                        .map(|member| member.chars)
                        .sum()
                })
            })
            .collect();
        Ok(Self {
            loads,
            loaded,
            added,
            brought,
        })
    }

    fn total(&self, file: usize) -> usize {
        self.loaded.total_chars + self.brought[file]
    }
}

/// The finding, if a first read of any of `files` loads more than
/// `max_chars`, located at the file whose read loads most. `files` are the
/// project's, relative to `project`, written with `/`, each one the `paths:`
/// readings answer for.
///
/// With `base`, the `[validate] budget_base` ref, it gates only on the files
/// whose read has grown past what it loaded when `HEAD` left that ref. The
/// instructions held then are judged over the files there are now, so a file
/// added or moved under an old rule is no growth, and a rule that reaches it
/// anew is.
pub(crate) fn over_budget(
    project: &Path,
    files: &[String],
    max_chars: usize,
    base: Option<&str>,
) -> Result<Option<Finding>> {
    let reads = Reads::of(project, files)?;
    let mut over: Vec<usize> = (0..files.len())
        .filter(|&file| reads.total(file) > max_chars)
        .collect();
    if over.is_empty() {
        return Ok(None);
    }
    let (severity, against) = match base {
        None => (Severity::Major, String::new()),
        Some(base) => {
            let others: Vec<String> = reads
                .loaded
                .members
                .iter()
                .chain(reads.added.iter().flatten())
                .map(|member| member.path.clone())
                .collect();
            let then = git::instructions_at_departure(project, base, &others)
                .map_err(|git::Failure(message)| Error::CheckGitFailure { message })?;
            let held = Reads::of(&then.project, files)?;
            let grown: Vec<usize> = over
                .iter()
                .copied()
                .filter(|&file| reads.total(file) > held.total(file))
                .collect();
            if grown.is_empty() {
                let against = format!(", though none more than at `{base}`");
                (Severity::Minor, against)
            } else {
                over = grown;
                (Severity::Major, format!(", and more than at `{base}`"))
            }
        }
    };
    let root = project.canonicalize().map_err(|source| Error::IoFailure {
        path: project.to_path_buf(),
        source,
    })?;
    let heaviest = over
        .iter()
        .copied()
        .reduce(
            |most, file| match reads.brought[file] > reads.brought[most] {
                true => file,
                false => most,
            },
        )
        .expect("some file is over");
    let loads = &reads.loads;
    let mut loaded_in_over = vec![0usize; loads.instructions.len()];
    for &file in &over {
        for &instruction in &loads.loads[file] {
            loaded_in_over[instruction] += 1;
        }
    }
    let mut reach = vec![0usize; loads.instructions.len()];
    for &instruction in loads.loads.iter().flatten() {
        reach[instruction] += 1;
    }
    let held_by_all = reads.loaded.total_chars;
    // Each contributor by the characters it adds across the reads over the
    // budget, the always-loaded set in every one of them. An instruction every
    // session already holds, or one with no text, adds none.
    let mut contributors: Vec<(usize, String)> = (0..loads.instructions.len())
        .filter_map(|instruction| {
            let chars: usize = reads.added[instruction].iter().map(|m| m.chars).sum();
            let path = &loads.instructions[instruction].0;
            let named = format!(
                "`{}` {chars}, in {} of them, reaching {}",
                path.strip_prefix(&root).unwrap_or(path).display(),
                loaded_in_over[instruction],
                share(reach[instruction], files.len())
            );
            let adds = chars * loaded_in_over[instruction];
            (adds > 0).then_some((adds, named))
        })
        .collect();
    if held_by_all > 0 {
        contributors.push((
            held_by_all * over.len(),
            format!(
                "the always-loaded set {held_by_all}, in every one (`harnex validate \
                 always-loaded` lists it)"
            ),
        ));
    }
    contributors.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let largest: Vec<&str> = contributors
        .iter()
        .take(NAMED_CONTRIBUTORS)
        .map(|(_, named)| named.as_str())
        .collect();
    Ok(Some(Finding {
        slug: "first-read-over-budget".into(),
        severity,
        location: Location::file(project.join(&files[heaviest])),
        message: format!(
            "a first read of {} of {} project files puts more than \
             max_first_read_chars={max_chars} characters in the session{against}, up to {} for \
             `{}`: {held_by_all} from every session and {} the read brings in",
            over.len(),
            files.len(),
            reads.total(heaviest),
            files[heaviest],
            reads.brought[heaviest],
        ),
        hint: Some(format!(
            "largest contributors to the reads over it: {}. Narrow the `paths:` of a rule that \
             reaches most files to the files it governs, split a large rule or memory file so a \
             read brings in only what applies, or cut what loads in every session. Move or \
             delete whole statements: one shortened to fit costs every reader its meaning",
            largest.join("; ")
        )),
    }))
}

/// `reached` of `total` project files, with its share in whole percent.
fn share(reached: usize, total: usize) -> String {
    let percent = (reached * 100 + total / 2) / total;
    format!("{reached} of {total} project files ({percent}%)")
}
