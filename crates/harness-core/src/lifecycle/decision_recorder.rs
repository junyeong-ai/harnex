//! Two single-responsibility surfaces for the promotion lifecycle:
//!
//! - [`LedgerReader`] — read-only. Reads both ledgers once into
//!   `(tag, normalized_text)` groups and answers two questions over that one
//!   reading. [`survey`](LedgerReader::survey) is the groups that crossed
//!   both `min_instances` and `min_days` and that their standing decision
//!   does not close, with the corpus they were drawn from
//!   ([`CandidateSurvey`]). [`live`](LedgerReader::live) is every group by
//!   tag — open ones whole, closed ones by wording and decision — for the
//!   reader who judges what the thresholds cannot ([`LiveObservations`]).
//!
//! - [`LifecycleDecisionRecorder`] — write-only, besides the reads that admit
//!   a decision and count the sightings it was made over. The four verbs
//!   `promote` / `reject` / `defer` / `demote` append to the decision ledger,
//!   and only for a wording the observation ledger holds. Two state guards
//!   read the decision standing over the same `(tag, normalized_text)`:
//!   `demote` refuses unless it is `Approved`, and `defer` refuses once it is
//!   a verdict.

use std::collections::HashMap;

use jiff::{SignedDuration, Timestamp};
use serde::Serialize;

use crate::config::LifecycleConfig;
use crate::error::{Error, Result};
use crate::lifecycle::decision::{self, DecisionLedger, DecisionRecord, PromotionDecision};
use crate::lifecycle::normalize;
use crate::lifecycle::observation::{Observation, ObservationLedger};

/// One standing wording under a tag: the observations that share a
/// `(tag, normalized_text)`, with how often, over what span, and from where
/// they were recorded.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ObservationGroup {
    pub tag: String,
    pub normalized_text: String,
    pub instance_count: u32,
    pub span_days: i64,
    pub first_seen: Timestamp,
    pub last_seen: Timestamp,
    /// Distinct sources, sorted.
    pub sources: Vec<String>,
}

/// The candidates, and the corpus they were drawn from.
///
/// A bare list cannot say which of two opposite things an empty result is: a
/// ledger nothing has been written to, or a corpus whose observations have not
/// recurred. The curate pass reads the first as a loop whose emit half never
/// fired and the second as a finished pass, so the counts are what makes the
/// zero readable at all.
///
/// Every observation falls in exactly one group, and every group is either
/// already resolved or was measured against the thresholds — so
/// `groups_considered + groups_resolved` is the whole ledger's distinct
/// groups, and `candidates` is the part of `groups_considered` that crossed.
///
/// The survey reads two ledgers and reports both, because `groups_resolved`
/// alone cannot say whether no pass has ever closed anything or the decision
/// ledger was not found: a relocated `decision_dir` silently resurfaces every
/// candidate the operator already rejected.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CandidateSurvey {
    /// Groups past both thresholds, most instances first.
    pub candidates: Vec<ObservationGroup>,
    /// Observations the ledger held.
    pub observations_read: usize,
    /// Decisions the ledger held, of every kind.
    pub decisions_read: usize,
    /// Distinct `(tag, normalized_text)` groups the thresholds ran against.
    pub groups_considered: usize,
    /// Groups their standing decision had already closed, excluded before
    /// the thresholds ran.
    pub groups_resolved: usize,
}

/// Every wording the ledger holds, by tag: open ones whole, closed ones by
/// wording and decision.
///
/// The thresholds count recurrence per exact wording, so the same claim
/// recorded in two wordings is two groups under the bar — a recurrence the
/// survey cannot see, and what this layout exists to show. A tag's breadth is
/// what the promotion rubric counts, so tags come widest first, and the groups
/// under one are the wordings a new observation should reuse.
///
/// Read as the survey is: `observations_read` says whether the ledger was
/// written at all, `decisions_read` whether the ledger that closes groups was
/// found.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LiveObservations {
    /// Every tag the ledger holds: by distinct sources over its live groups
    /// descending, then tag.
    pub tags: Vec<TagObservations>,
    /// Observations the ledger held.
    pub observations_read: usize,
    /// Decisions the ledger held, of every kind.
    pub decisions_read: usize,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct TagObservations {
    pub tag: String,
    /// Distinct sources across the tag's open groups, sorted: the independent
    /// contexts the tag has been observed from.
    pub sources: Vec<String>,
    /// Open groups, most instances first.
    pub groups: Vec<ObservationGroup>,
    /// Wordings under this tag their standing decision closes, by wording. A
    /// sighting recorded under one a verdict closed joins its group and
    /// surfaces nowhere, and one under a deferred one reopens it with the new
    /// evidence counted — so this is what a new observation is checked against
    /// before it is recorded.
    pub resolved: Vec<ResolvedGroup>,
}

/// A closed wording, the decision standing over it, and where it was observed
/// from — a deferred wording still counts toward a cluster, and the rubric
/// judges a cluster by its independent sources.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ResolvedGroup {
    pub normalized_text: String,
    pub decision: PromotionDecision,
    /// Distinct sources, sorted.
    pub sources: Vec<String>,
}

/// One reading of both ledgers; the survey and the live layout are its two
/// projections, so their counts close against each other.
struct Reading {
    observations_read: usize,
    decisions_read: usize,
    /// Every group its standing decision, if any, leaves open.
    live: Vec<ObservationGroup>,
    /// Every group one has, with its tag.
    resolved: Vec<(String, ResolvedGroup)>,
}

/// Read-only view of the two ledgers. A `(tag, normalized_text)` pair its
/// standing decision closes is never a candidate and never open.
pub struct LedgerReader<'a> {
    config: &'a LifecycleConfig,
    observations: &'a ObservationLedger,
    decisions: &'a DecisionLedger,
}

impl<'a> LedgerReader<'a> {
    pub fn new(
        config: &'a LifecycleConfig,
        observations: &'a ObservationLedger,
        decisions: &'a DecisionLedger,
    ) -> Self {
        Self {
            config,
            observations,
            decisions,
        }
    }

    /// Survey the ledger: every `(tag, normalized_text)` group that crossed
    /// BOTH thresholds AND that its standing decision does not close, beside
    /// the corpus the answer was computed over.
    pub fn survey(&self) -> Result<CandidateSurvey> {
        let reading = self.read()?;
        let groups_considered = reading.live.len();
        let min_days = i64::from(self.config.promotion_min_days);
        let mut candidates: Vec<ObservationGroup> = reading
            .live
            .into_iter()
            .filter(|group| {
                group.instance_count >= self.config.promotion_min_instances
                    && group.span_days >= min_days
            })
            .collect();
        // Groups arrive in hash order, so the tiebreak is what makes one
        // ledger answer one way: an envelope that reorders between two runs
        // over unchanged input is not a deterministic output (Article I).
        candidates.sort_by(|a, b| {
            b.instance_count
                .cmp(&a.instance_count)
                .then_with(|| a.tag.cmp(&b.tag))
                .then_with(|| a.normalized_text.cmp(&b.normalized_text))
        });
        Ok(CandidateSurvey {
            candidates,
            observations_read: reading.observations_read,
            decisions_read: reading.decisions_read,
            groups_considered,
            groups_resolved: reading.resolved.len(),
        })
    }

    /// Every group the ledger holds, laid out by tag: open ones whole, closed
    /// ones by wording and decision. A tag with nothing open is still listed,
    /// because its closed wordings are what a new sighting under it is
    /// checked against.
    pub fn live(&self) -> Result<LiveObservations> {
        let reading = self.read()?;
        let mut by_tag: HashMap<String, TagObservations> = HashMap::new();
        for group in reading.live {
            let tag = tag_entry(&mut by_tag, &group.tag);
            tag.sources.extend(group.sources.iter().cloned());
            tag.groups.push(group);
        }
        for (tag, group) in reading.resolved {
            tag_entry(&mut by_tag, &tag).resolved.push(group);
        }
        // Tags and groups arrive in hash order; each sort below is a total
        // order, which is what makes one ledger answer one way (Article I).
        let mut tags: Vec<TagObservations> = by_tag
            .into_values()
            .map(|mut tag| {
                tag.sources.sort();
                tag.sources.dedup();
                tag.groups.sort_by(|a, b| {
                    b.instance_count
                        .cmp(&a.instance_count)
                        .then_with(|| a.normalized_text.cmp(&b.normalized_text))
                });
                tag.resolved
                    .sort_by(|a, b| a.normalized_text.cmp(&b.normalized_text));
                tag
            })
            .collect();
        tags.sort_by(|a, b| {
            b.sources
                .len()
                .cmp(&a.sources.len())
                .then_with(|| a.tag.cmp(&b.tag))
        });
        Ok(LiveObservations {
            tags,
            observations_read: reading.observations_read,
            decisions_read: reading.decisions_read,
        })
    }

    fn read(&self) -> Result<Reading> {
        let observations = self.observations.load_all()?;
        let prior_decisions = self.decisions.load_all()?;
        let decisions_read = prior_decisions.len();
        let standing = decision::standing(prior_decisions);

        let observations_read = observations.len();
        let mut groups: HashMap<(String, String), Vec<Observation>> = HashMap::new();
        for o in observations {
            groups
                .entry((o.tag.clone(), normalize(&o.text)))
                .or_default()
                .push(o);
        }

        let mut live = Vec::new();
        let mut resolved = Vec::new();
        for (key, items) in groups {
            let instance_count = items.len() as u32;
            let mut first = items[0].timestamp;
            let mut last = items[0].timestamp;
            for item in items.iter().skip(1) {
                if item.timestamp < first {
                    first = item.timestamp;
                }
                if item.timestamp > last {
                    last = item.timestamp;
                }
            }
            let mut sources: Vec<String> = items.into_iter().map(|o| o.source).collect();
            sources.sort();
            sources.dedup();
            if let Some(decision) = standing.get(&key)
                && decision.closes(instance_count)
            {
                resolved.push((
                    key.0,
                    ResolvedGroup {
                        normalized_text: key.1,
                        decision: decision.decision,
                        sources,
                    },
                ));
                continue;
            }
            let (tag, normalized_text) = key;
            live.push(ObservationGroup {
                tag,
                normalized_text,
                instance_count,
                span_days: last.duration_since(first).as_secs() / 86400,
                first_seen: first,
                last_seen: last,
                sources,
            });
        }
        Ok(Reading {
            observations_read,
            decisions_read,
            live,
            resolved,
        })
    }
}

fn tag_entry<'m>(
    by_tag: &'m mut HashMap<String, TagObservations>,
    tag: &str,
) -> &'m mut TagObservations {
    by_tag
        .entry(tag.to_string())
        .or_insert_with(|| TagObservations {
            tag: tag.to_string(),
            sources: Vec::new(),
            groups: Vec::new(),
            resolved: Vec::new(),
        })
}

/// Append human-authored decisions to the ledger, each with the number of
/// times its wording had been observed. Every verb refuses empty
/// `decision_text` (AI never invents promotion text) and a wording no
/// observation holds under its tag — a decision closes only the group its
/// wording names, so one under a paraphrase would close nothing while its
/// candidate kept surfacing — and checks both before the state the ledger
/// holds: `demote` retracts only a standing approval, and `defer` holds only a
/// wording no verdict settled.
pub struct LifecycleDecisionRecorder<'a> {
    observations: &'a ObservationLedger,
    decisions: &'a DecisionLedger,
}

impl<'a> LifecycleDecisionRecorder<'a> {
    pub fn new(observations: &'a ObservationLedger, decisions: &'a DecisionLedger) -> Self {
        Self {
            observations,
            decisions,
        }
    }

    /// Record an `Approved` decision — pattern promoted to a rule.
    pub fn promote(&self, tag: &str, text: &str, decision_text: &str) -> Result<DecisionRecord> {
        self.record(PromotionDecision::Approved, tag, text, decision_text)
    }

    /// Record a `Rejected` decision — pattern declined from rule status.
    pub fn reject(&self, tag: &str, text: &str, decision_text: &str) -> Result<DecisionRecord> {
        self.record(PromotionDecision::Rejected, tag, text, decision_text)
    }

    /// Record a `Deferred` decision — pattern held until it is observed again.
    /// Refuses a wording a verdict settled: a deferral holds only an undecided
    /// one, and a verdict is changed by recording another.
    pub fn defer(&self, tag: &str, text: &str, decision_text: &str) -> Result<DecisionRecord> {
        self.record(PromotionDecision::Deferred, tag, text, decision_text)
    }

    /// Record a `Demoted` decision — previously approved pattern retracted.
    /// Refuses unless the decision standing over `(tag, normalized_text)` is
    /// `Approved`, so a second demote needs a re-approval (rehabilitation)
    /// between them.
    pub fn demote(&self, tag: &str, text: &str, decision_text: &str) -> Result<DecisionRecord> {
        self.record(PromotionDecision::Demoted, tag, text, decision_text)
    }

    fn record(
        &self,
        decision: PromotionDecision,
        tag: &str,
        text: &str,
        decision_text: &str,
    ) -> Result<DecisionRecord> {
        if decision_text.trim().is_empty() {
            return Err(Error::LifecycleDecisionTextEmpty);
        }
        // The tag is refused before either ledger is read, so an empty one is
        // named as such rather than as whatever state it fails to find.
        let file = self.decisions.file_for(tag)?;
        let normalized_text = normalize(text);
        // Grouped as `read` groups, so what is admitted here is what the
        // survey closes.
        let observations = self.observations.load_all()?;
        let instance_count = observations
            .iter()
            .filter(|o| o.tag == tag && normalize(&o.text) == normalized_text)
            .count() as u32;
        if instance_count == 0 {
            return Err(Error::LifecycleDecisionUnobserved {
                tag: tag.to_string(),
                normalized_text,
                observations_read: observations.len(),
            });
        }
        let key = (tag.to_string(), normalized_text);
        let standing = decision::standing(self.decisions.load_all()?).remove(&key);
        let (tag, normalized_text) = key;
        match (decision, standing.as_ref().map(|d| d.decision)) {
            (PromotionDecision::Demoted, standing)
                if standing != Some(PromotionDecision::Approved) =>
            {
                return Err(Error::LifecycleDemoteWithoutApproval {
                    tag,
                    normalized_text,
                });
            }
            (PromotionDecision::Deferred, Some(verdict)) if verdict.is_verdict() => {
                return Err(Error::LifecycleDeferAfterVerdict {
                    tag,
                    normalized_text,
                    verdict,
                });
            }
            _ => {}
        }
        // Dated after the decision it follows, so it stands even where this
        // machine's clock is behind the one that recorded that decision. One
        // dated at the last representable instant leaves no later one to take.
        let now = Timestamp::now();
        let timestamp = match standing {
            None => now,
            Some(held) => held
                .timestamp
                .checked_add(SignedDuration::from_nanos(1))
                .map_err(|_| Error::LifecycleObservationCorrupt {
                    path: file,
                    message: format!(
                        "the decision standing over ({tag}, {normalized_text}) is dated {}, and \
                         no later instant is left to date one after it",
                        held.timestamp
                    ),
                })?
                .max(now),
        };
        let record = DecisionRecord {
            tag,
            normalized_text,
            decision,
            decision_text: decision_text.to_string(),
            timestamp,
            instance_count: Some(instance_count),
        };
        self.decisions.append(&record)?;
        Ok(record)
    }
}
