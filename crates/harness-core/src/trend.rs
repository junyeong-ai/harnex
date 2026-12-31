//! # trend — how large a project's files stand and how many review passes its
//! changes take, week by week
//!
//! What a harness gathers shows in no single change: each adds a rule, a test
//! or a document that reads as worth having, and each review one more pass.
//! [`measure`] reads every week from the history of `[trend] branch` in one
//! run, so two weeks are always counted alike and nothing is kept between runs.
//!
//! A landing is a commit on that branch's line of first parents, with the
//! commits its other parents bring. It belongs to the week it was committed in,
//! which starts on Monday, UTC.
//!
//! ## What this module refuses to do
//!
//! - Never count lines added and removed. A week that takes out as much as it
//!   puts in has gathered nothing, and the size a week ends at says so.
//! - Never score a week or say why it grew: one deletion or one long branch can
//!   make a week, and only its commits tell.
//! - Never read the clock. The last week is the one the branch's newest commit
//!   lies in, so one history gives one answer, and that week may still be
//!   running.
//! - Never leave a week out. One in which nothing landed says so, since a gap
//!   and a quiet week would read alike.
//! - Never read a missing count as zero. A landing that records no pass is
//!   counted apart, since a change nobody reviewed and one whose review was not
//!   recorded leave the same history.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use serde::Serialize;

use crate::config::{TrendConfig, TrendGroupDecl};
use crate::error::{Error, Result};
use crate::git::{self, Commit, Failure};
use crate::glob_root::AS_WALKED;

type Read<T> = std::result::Result<T, Failure>;

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Trend {
    pub branch: String,
    /// The commit `branch` named, where the last week ends.
    pub commit: String,
    /// Oldest first, each week from the first of them or of the history on.
    pub weeks: Vec<Week>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Week {
    /// The Monday it starts on.
    #[schemars(with = "String")]
    pub from: Date,
    /// In the whole repository, where the project is one part of it.
    pub landings: u64,
    /// Each `[[trend.groups]]`, as the last landing up to the week's end left it.
    pub groups: Vec<GroupSize>,
    /// Absent where no `[trend] review_trailer` is declared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviews: Option<Reviews>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct GroupSize {
    pub name: String,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Debug, Default, Serialize, schemars::JsonSchema)]
pub struct Reviews {
    /// A number of passes, and how many of the week's landings took that many.
    pub passes: BTreeMap<u32, u64>,
    /// The landings that record no number, which are in none of `passes`.
    pub unrecorded: u64,
    /// The landing that took the most.
    pub longest: Option<LongestReview>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct LongestReview {
    pub commit: String,
    pub passes: u32,
}

/// The weeks, and what in them could not be read as declared.
#[derive(Debug)]
pub struct Measured {
    pub trend: Trend,
    /// Each glob that took no file in any week, with its group's name.
    pub idle_globs: Vec<(String, String)>,
    /// The commits whose review trailer is not a number.
    pub unread_trailers: Vec<String>,
}

/// The last `weeks` weeks of the project at `root`.
pub fn measure(root: &Path, config: &TrendConfig, weeks: u16) -> Result<Measured> {
    read(root, config, weeks).map_err(|Failure(message)| Error::TrendGitFailure { message })
}

fn read(root: &Path, config: &TrendConfig, weeks: u16) -> Read<Measured> {
    let line = git::commits(root, &["--first-parent", &config.branch], false)?;
    let tip = line
        .first()
        .ok_or_else(|| Failure(format!("`{}` holds no commit", config.branch)))?;
    let week_of = weeks_of(&line)?;
    let (last, first) = (week_of[0], week_of[week_of.len() - 1]);
    let since = last
        .saturating_sub(Span::new().weeks(weeks.saturating_sub(1)))
        .max(first);

    let mut groups = Groups::new(&config.groups);
    let mut rows: BTreeMap<Date, Week> = BTreeMap::new();
    let mut from = since;
    while from <= last {
        // Newest first, so the first landing met is the last up to the week.
        let standing = week_of.iter().position(|week| *week <= from);
        rows.insert(
            from,
            Week {
                from,
                landings: 0,
                groups: match standing {
                    Some(place) => groups.sizes(root, &line[place].id)?,
                    None => Vec::new(),
                },
                reviews: config.review_trailer.as_ref().map(|_| Reviews::default()),
            },
        );
        from = from.saturating_add(Span::new().weeks(1));
    }

    let oldest = week_of.iter().rposition(|week| *week >= since).unwrap_or(0);
    let (passes, unread_trailers) = match &config.review_trailer {
        Some(trailer) => passes(root, &line[..=oldest], trailer)?,
        None => Default::default(),
    };
    for (commit, week) in line.iter().zip(&week_of) {
        let Some(row) = rows.get_mut(week) else {
            continue;
        };
        row.landings += 1;
        let Some(reviews) = &mut row.reviews else {
            continue;
        };
        let Some(&passes) = passes.get(commit.id.as_str()) else {
            reviews.unrecorded += 1;
            continue;
        };
        *reviews.passes.entry(passes).or_default() += 1;
        if reviews.longest.as_ref().is_none_or(|l| l.passes < passes) {
            reviews.longest = Some(LongestReview {
                commit: commit.id.clone(),
                passes,
            });
        }
    }

    Ok(Measured {
        trend: Trend {
            branch: config.branch.clone(),
            commit: tip.id.clone(),
            weeks: rows.into_values().collect(),
        },
        idle_globs: groups.idle(),
        unread_trailers,
    })
}

/// The week each landing of `line`, newest first, belongs to, none earlier than
/// that of the landing before it. The clocks they were committed on can
/// disagree, so the longest run of landings in date order is taken at its word,
/// and one outside it came in the week of the landing before it. Where the
/// newest landings are too few to outweigh a clock running ahead, the last week
/// is that clock's, and its date says so.
fn weeks_of(line: &[Commit]) -> Read<Vec<Date>> {
    let dated = line
        .iter()
        .rev()
        .map(|commit| monday(commit.at))
        .collect::<Read<Vec<Date>>>()?;
    // `ends[n]` closes the run of n + 1 landings that ends earliest.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = Vec::new();
    for (place, week) in dated.iter().enumerate() {
        let longer = ends.partition_point(|&end| dated[end] <= *week);
        before.push(longer.checked_sub(1).map(|run| ends[run]));
        ends.splice(longer..ends.len().min(longer + 1), [place]);
    }
    let run = std::iter::successors(ends.last().copied(), |&place| before[place]);
    let mut weeks = vec![None; dated.len()];
    for place in run {
        weeks[place] = Some(dated[place]);
    }
    let first = weeks.iter().flatten().next().copied();
    let mut week = first.ok_or_else(|| Failure("no landing to date".into()))?;
    let mut weeks: Vec<Date> = weeks
        .into_iter()
        .map(|taken| {
            week = taken.unwrap_or(week);
            week
        })
        .collect();
    weeks.reverse();
    Ok(weeks)
}

/// The Monday of the week `seconds` since the epoch lies in.
fn monday(seconds: i64) -> Read<Date> {
    let day = Timestamp::from_second(seconds)
        .map_err(|e| Failure(format!("commit time {seconds}: {e}")))?
        .to_zoned_datetime(TimeZone::UTC)
        .date();
    Ok(day.saturating_sub(Span::new().days(day.weekday().to_monday_zero_offset())))
}

/// The declared groups, and which of their globs have taken a file.
struct Groups<'a> {
    declared: &'a [TrendGroupDecl],
    globs: Vec<Vec<(glob::Pattern, bool)>>,
}

impl<'a> Groups<'a> {
    fn new(declared: &'a [TrendGroupDecl]) -> Self {
        let compiled = |glob: &String| {
            let pattern = glob::Pattern::new(glob).expect("held by Config::validate");
            (pattern, false)
        };
        Self {
            declared,
            globs: declared
                .iter()
                .map(|group| group.globs.iter().map(compiled).collect())
                .collect(),
        }
    }

    /// How large each group stands in the tree of `commit`.
    fn sizes(&mut self, root: &Path, commit: &str) -> Read<Vec<GroupSize>> {
        let mut sizes: Vec<GroupSize> = self
            .declared
            .iter()
            .map(|group| GroupSize {
                name: group.name.clone(),
                files: 0,
                bytes: 0,
            })
            .collect();
        if sizes.is_empty() {
            return Ok(sizes);
        }
        for (path, bytes) in git::sizes(root, commit)? {
            for (size, globs) in sizes.iter_mut().zip(&mut self.globs) {
                let mut takes = false;
                for (glob, took) in globs {
                    if glob.matches_with(&path, AS_WALKED) {
                        *took = true;
                        takes = true;
                    }
                }
                if takes {
                    size.files += 1;
                    size.bytes += bytes;
                    break;
                }
            }
        }
        Ok(sizes)
    }

    fn idle(&self) -> Vec<(String, String)> {
        self.declared
            .iter()
            .zip(&self.globs)
            .flat_map(|(group, globs)| {
                globs
                    .iter()
                    .filter(|(_, took)| !took)
                    .map(|(glob, _)| (group.name.clone(), glob.as_str().to_owned()))
            })
            .collect()
    }
}

/// How many review passes each of `landings`, newest first, took, by its id,
/// and each commit whose `trailer` is not a number. A landing that records none
/// is in neither.
fn passes<'a>(
    root: &Path,
    landings: &'a [Commit],
    trailer: &str,
) -> Read<(HashMap<&'a str, u32>, Vec<String>)> {
    let (Some(newest), Some(oldest)) = (landings.first(), landings.last()) else {
        return Ok(Default::default());
    };
    let before = oldest.parents.first().map(|parent| format!("^{parent}"));
    let selected: Vec<&str> = std::iter::once(newest.id.as_str())
        .chain(before.as_deref())
        .collect();
    let brought = git::commits(root, &selected, true)?;
    let mut unread = Vec::new();
    let mut recorded: HashMap<&str, (&Commit, Option<u32>)> = HashMap::new();
    for commit in &brought {
        let numbers: Vec<Option<u32>> = commit
            .message
            .lines()
            .filter_map(|line| line.split_once(':'))
            .filter(|(key, _)| key.trim().eq_ignore_ascii_case(trailer))
            .map(|(_, value)| value.trim().parse().ok())
            .collect();
        if numbers.contains(&None) {
            unread.push(commit.id.clone());
        }
        recorded.insert(&commit.id, (commit, numbers.into_iter().flatten().max()));
    }

    // Oldest first, so a commit two landings reach belongs to the one that
    // brought it, and a landing merged back into a branch stays its own.
    let mut taken: HashSet<&str> = landings.iter().map(|landing| landing.id.as_str()).collect();
    let mut passes = HashMap::new();
    for landing in landings.iter().rev() {
        let mut most = recorded
            .get(landing.id.as_str())
            .and_then(|(_, most)| *most);
        let mut pending: Vec<&str> = landing.parents.iter().skip(1).map(String::as_str).collect();
        while let Some(id) = pending.pop() {
            let Some(&(commit, passes)) = recorded.get(id) else {
                continue;
            };
            if taken.insert(&commit.id) {
                most = most.max(passes);
                pending.extend(commit.parents.iter().map(String::as_str));
            }
        }
        if let Some(most) = most {
            passes.insert(landing.id.as_str(), most);
        }
    }
    Ok((passes, unread))
}
