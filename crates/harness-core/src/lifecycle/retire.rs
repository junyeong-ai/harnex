//! Retirement sweep — walk every kind × consumer detector × glob, classify
//! each file under the retirement signals.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::Serialize;

use crate::config::{Config, ConsumerDetectorDecl, KindDecl};
use crate::envelope::SkippedRule;
use crate::error::{Error, Result};
use crate::lifecycle::consumer::{ConsumerAsk, ConsumerDetector};
use crate::lifecycle::retirement::{
    RetirementClassifier, RetirementOutcome, last_changes, slug_of,
};

/// Aggregate output of a sweep.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct SweepOutcome {
    /// One verdict per scanned file, sorted by (severity, kind, slug).
    pub verdicts: Vec<RetirementOutcome>,
    /// Kinds that were actually walked.
    pub kinds_processed: Vec<String>,
    /// Kinds that were skipped, with the reason: foundation (and how many
    /// paths it carved out), no consumer detector, a detector that could not
    /// read its corpus, a glob that could not be read, or one match that
    /// could not be — a link whose target is gone.
    pub kinds_skipped: Vec<SkippedRule>,
    /// Total files classified.
    pub files_classified: usize,
}

pub struct RetirementSweeper<'a> {
    config: &'a Config,
    working_dir: &'a Path,
}

impl<'a> RetirementSweeper<'a> {
    pub fn new(config: &'a Config, working_dir: &'a Path) -> Result<Self> {
        if config.lifecycle.is_none() {
            return Err(Error::ConfigInvalid {
                message: "no [lifecycle] section in harness.toml".into(),
                location: None,
            });
        }
        Ok(Self {
            config,
            working_dir,
        })
    }

    pub fn run(&self) -> Result<SweepOutcome> {
        let lc = self.config.lifecycle.as_ref().unwrap();
        let classifier =
            RetirementClassifier::new(lc, self.config.retirement.as_ref(), Timestamp::now());

        let mut processed = Vec::new();
        let mut skipped = Vec::new();

        // Pass 1: resolve every classifiable artifact and its kind's consumer
        // pattern. History and consumers are each read once for the whole
        // set (see below), so classification waits for pass 2.
        struct Unit<'u> {
            kind: &'u str,
            detector_decl: &'u ConsumerDetectorDecl,
            entries: Vec<(PathBuf, String)>,
        }
        // A path a foundation kind names is foundation for every kind: the
        // declaration is what keeps a load-bearing artifact out of the sweep,
        // and a broader glob that also matches it must not put it back.
        let mut foundation: HashSet<PathBuf> = HashSet::new();
        for kind_decl in self.config.kinds.iter().filter(|k| k.foundation) {
            let Some(matches) = self.subjects(kind_decl, &mut skipped) else {
                continue;
            };
            // The skip says how much the declaration protected: a glob that
            // names nothing carves nothing out, and the file it was written
            // for is swept under whatever other kind matches it.
            let reason = match matches.len() {
                0 => {
                    "foundation kind: its glob names no path, so nothing is carved out".to_string()
                }
                n => format!("foundation kind (excluded from retirement): {n} path(s) carved out"),
            };
            skipped.push(SkippedRule {
                slug: kind_decl.name.clone(),
                reason,
            });
            foundation.extend(matches);
        }

        // The files the project owns are one set for every kind, listed once,
        // the first time a kind needs them.
        let mut detector: Option<std::result::Result<ConsumerDetector, String>> = None;
        let mut units: Vec<Unit<'_>> = Vec::new();
        for kind_decl in &self.config.kinds {
            if kind_decl.foundation {
                continue;
            }
            let Some(detector_decl) = lc
                .consumer_detectors
                .iter()
                .find(|d| d.kind == kind_decl.name)
            else {
                skipped.push(SkippedRule {
                    slug: kind_decl.name.clone(),
                    reason: "no [[lifecycle.consumer_detectors]] for this kind".into(),
                });
                continue;
            };
            if detector.is_none() {
                detector = Some(match ConsumerDetector::new(self.working_dir) {
                    Ok(detector) => Ok(detector),
                    Err(Error::LifecycleGitFailure { message }) => Err(message),
                    Err(e) => return Err(e),
                });
            }
            // A corpus that cannot be listed measures no consumers, and each
            // kind says so. The explicit ask, `classify`, fails on the same
            // error.
            if let Some(Err(message)) = &detector {
                skipped.push(SkippedRule {
                    slug: kind_decl.name.clone(),
                    reason: format!("consumers unmeasured: {message}"),
                });
                continue;
            }
            let Some(mut matches) = self.subjects(kind_decl, &mut skipped) else {
                continue;
            };
            matches.retain(|path| !foundation.contains(path));
            let entries = readable(kind_decl, matches, &mut skipped);
            units.push(Unit {
                kind: &kind_decl.name,
                detector_decl,
                entries,
            });
            processed.push(kind_decl.name.clone());
        }

        // One history walk, for when each artifact last changed.
        let paths: Vec<PathBuf> = units
            .iter()
            .flat_map(|u| u.entries.iter().map(|(path, _)| path.clone()))
            .collect();
        let mut changes = last_changes(self.working_dir, &paths)?.into_iter();
        // And one read of the project's files, for what cites each of them.
        let asks: Vec<ConsumerAsk<'_>> = units
            .iter()
            .flat_map(|u| {
                u.entries.iter().map(|(_, slug)| ConsumerAsk {
                    decl: u.detector_decl,
                    slug,
                })
            })
            .collect();
        let mut consumers = match &detector {
            Some(Ok(detector)) => detector.find(&asks)?,
            // No kind was swept, so nothing was asked.
            Some(Err(_)) | None => Vec::new(),
        }
        .into_iter();

        // Pass 2: classify each artifact by what the two reads said of it.
        let mut verdicts = Vec::new();
        let mut files_classified = 0;
        for unit in &units {
            for (((path, _), changed), cited_by) in unit
                .entries
                .iter()
                .zip(changes.by_ref())
                .zip(consumers.by_ref())
            {
                let verdict = classifier.classify(unit.kind, path, cited_by.len(), changed)?;
                verdicts.push(verdict);
                files_classified += 1;
            }
        }

        // Sort: actionable items first within each severity band.
        // (1) exempt asc — non-exempt (`false`) precedes exempt (`true`)
        //     so triage focus lands on actionable verdicts.
        // (2) severity asc — most severe first.
        // (3) kind / slug — deterministic tiebreaker.
        verdicts.sort_by(|a, b| {
            a.exempt
                .cmp(&b.exempt)
                .then_with(|| a.severity.rank().cmp(&b.severity.rank()))
                .then_with(|| a.kind.cmp(&b.kind))
                .then_with(|| a.slug.cmp(&b.slug))
        });
        processed.sort();
        skipped.sort_by(|a, b| a.slug.cmp(&b.slug));

        Ok(SweepOutcome {
            verdicts,
            kinds_processed: processed,
            kinds_skipped: skipped,
            files_classified,
        })
    }

    /// Every path a kind's glob names, or `None` when the glob itself could
    /// not be read — reported as a skip either way, so a kind that matched
    /// nothing is told apart from one the sweep could not see. A path is named
    /// whether or not it can be read: a link whose target is gone is still
    /// one a foundation kind carves out.
    fn subjects(
        &self,
        kind_decl: &KindDecl,
        skipped: &mut Vec<SkippedRule>,
    ) -> Option<Vec<PathBuf>> {
        // The project's own path is a literal, not a pattern — see
        // `glob_root`. Unescaped, a `[` in an ancestor directory empties
        // every kind's match list and retirement reads it as "nothing here".
        let Ok(pat_str) = crate::glob_root::rooted(self.working_dir, &kind_decl.glob) else {
            skipped.push(SkippedRule {
                slug: kind_decl.name.clone(),
                reason: "kind glob path is not valid UTF-8".into(),
            });
            return None;
        };
        let glob_iter = match glob::glob(&pat_str) {
            Ok(it) => it,
            Err(e) => {
                skipped.push(SkippedRule {
                    slug: kind_decl.name.clone(),
                    reason: format!("glob '{}' invalid: {e}", kind_decl.glob),
                });
                return None;
            }
        };
        let mut matches = Vec::new();
        for entry in glob_iter {
            match entry {
                Ok(path) => matches.push(path),
                Err(e) => unreadable(kind_decl, e.path(), &e.error().to_string(), skipped),
            }
        }
        Some(matches)
    }
}

/// The matches a kind can classify, each with its slug. One that cannot be
/// read — a link whose target is gone among them — is neither dropped, which
/// would treat a present artifact as absent, nor the end of the sweep, which
/// would leave every other unjudged: it is declared a skip.
fn readable(
    kind_decl: &KindDecl,
    matches: Vec<PathBuf>,
    skipped: &mut Vec<SkippedRule>,
) -> Vec<(PathBuf, String)> {
    let mut entries = Vec::new();
    for path in matches {
        match std::fs::metadata(&path) {
            Ok(_) => {
                let slug = slug_of(&path);
                entries.push((path, slug));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && path.is_symlink() => {
                unreadable(
                    kind_decl,
                    &path,
                    "a link to a path that does not exist",
                    skipped,
                );
            }
            Err(e) => unreadable(kind_decl, &path, &e.to_string(), skipped),
        }
    }
    entries
}

fn unreadable(kind_decl: &KindDecl, path: &Path, error: &str, skipped: &mut Vec<SkippedRule>) {
    skipped.push(SkippedRule {
        slug: kind_decl.name.clone(),
        reason: format!(
            "kind '{}' match unreadable ({}): {error}",
            kind_decl.name,
            path.display()
        ),
    });
}
