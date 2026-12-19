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

use crate::always_loaded;
use crate::context;
use crate::envelope::{Finding, Location, Severity};
use crate::error::{Error, Result};

/// How many contributors a finding names, largest first.
const NAMED_CONTRIBUTORS: usize = 5;

/// The finding, if a first read of any of `files` loads more than
/// `max_chars`, located at the file whose read loads most. `files` are the
/// project's, relative to `project`, written with `/`, each one the `paths:`
/// readings answer for.
pub(crate) fn over_budget(
    project: &Path,
    files: &[String],
    max_chars: usize,
) -> Result<Option<Finding>> {
    let loads = context::read_loads(project, files)?;
    let (loaded, added) = always_loaded::resolve_with_reads(project, &loads.instructions)?;
    let root = project.canonicalize().map_err(|source| Error::IoFailure {
        path: project.to_path_buf(),
        source,
    })?;
    // Files whose reads load the same instructions load the same characters:
    // each set is summed once. A file two of a set's instructions import is
    // in the session once.
    let mut brought_by_set: HashMap<&[usize], usize> = HashMap::new();
    let mut over = 0;
    let mut heaviest: Option<(usize, usize)> = None;
    let mut loaded_in_over = vec![0usize; loads.instructions.len()];
    let mut reach = vec![0usize; loads.instructions.len()];
    for (file, set) in loads.loads.iter().enumerate() {
        for &instruction in set {
            reach[instruction] += 1;
        }
        let brought = *brought_by_set.entry(set.as_slice()).or_insert_with(|| {
            let mut counted = HashSet::new();
            set.iter()
                .flat_map(|&instruction| &added[instruction])
                .filter(|member| counted.insert(member.path.as_str()))
                .map(|member| member.chars)
                .sum()
        });
        if loaded.total_chars + brought <= max_chars {
            continue;
        }
        over += 1;
        for &instruction in set {
            loaded_in_over[instruction] += 1;
        }
        if heaviest.is_none_or(|(_, most)| brought > most) {
            heaviest = Some((file, brought));
        }
    }
    let Some((file, brought)) = heaviest else {
        return Ok(None);
    };
    // Each contributor by the characters it adds across the reads over the
    // budget, the always-loaded set in every one of them. An instruction every
    // session already holds, or one with no text, adds none.
    let mut contributors: Vec<(usize, String)> = (0..loads.instructions.len())
        .filter_map(|instruction| {
            let chars: usize = added[instruction].iter().map(|member| member.chars).sum();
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
    if loaded.total_chars > 0 {
        contributors.push((
            loaded.total_chars * over,
            format!(
                "the always-loaded set {}, in every one (`harnex validate always-loaded` lists \
                 it)",
                loaded.total_chars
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
        severity: Severity::Major,
        location: Location::file(project.join(&files[file])),
        message: format!(
            "a first read of {over} of {} project files puts more than \
             max_first_read_chars={max_chars} characters in the session, up to {} for `{}`: {} \
             from every session and {brought} the read brings in",
            files.len(),
            loaded.total_chars + brought,
            files[file],
            loaded.total_chars,
        ),
        hint: Some(format!(
            "largest contributors to the reads over it: {}. Narrow the `paths:` of a rule that \
             reaches most files to the files it governs, split a large rule or memory file so a \
             read brings in only what applies, or cut what loads in every session",
            largest.join("; ")
        )),
    }))
}

/// `reached` of `total` project files, with its share in whole percent.
fn share(reached: usize, total: usize) -> String {
    let percent = (reached * 100 + total / 2) / total;
    format!("{reached} of {total} project files ({percent}%)")
}
