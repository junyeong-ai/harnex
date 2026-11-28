//! Append-only decision ledger.
//!
//! When the operator (a human, never the model) acts on a promotion
//! candidate, the toolkit records the decision here, and `survey` excludes
//! every wording its standing decision closes, so the candidate set converges
//! instead of regenerating noise. A verdict settles a wording; `Deferred`
//! holds an undecided one until it has been observed more often than when it
//! was deferred, so it waits for evidence rather than settling the question.

use std::collections::HashMap;
use std::path::PathBuf;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::path_guard;
use crate::wire_enum::wire_enum;

wire_enum! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
    #[serde(rename_all = "kebab-case")]
    pub enum PromotionDecision {
        /// Pattern promoted to a rule. A verdict.
        Approved => "approved",
        /// Pattern declined. A verdict.
        Rejected => "rejected",
        /// Not decided yet: holds the wording until it is observed again.
        Deferred => "deferred",
        /// Previously approved, now retracted. A verdict.
        Demoted => "demoted",
    }
}

impl PromotionDecision {
    /// Whether this decision is a verdict, which settles its wording whatever
    /// is observed later. `Deferred` waits for evidence instead.
    pub fn is_verdict(self) -> bool {
        match self {
            Self::Approved | Self::Rejected | Self::Demoted => true,
            Self::Deferred => false,
        }
    }
}

#[cfg(test)]
mod decision_tests {
    use super::PromotionDecision;

    #[test]
    fn promotion_decision_spells_itself_the_same_way_twice() {
        // The CLI value_parser reads `as_str`; the ledger serializes through
        // serde.
        for variant in PromotionDecision::ALL {
            assert_eq!(
                serde_json::to_string(variant).unwrap(),
                format!("{:?}", variant.as_str()),
                "`rename_all` and the wire string are two spellings of one name"
            );
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecisionRecord {
    pub tag: String,
    pub normalized_text: String,
    pub decision: PromotionDecision,
    /// Human-authored rationale. Must be non-empty.
    pub decision_text: String,
    /// When it was recorded, and never earlier than the decision it follows:
    /// the recorder dates a decision after the one standing over its wording,
    /// so a clock behind that one cannot keep it from standing.
    pub timestamp: Timestamp,
    /// How many times the wording had been observed when this was recorded:
    /// the evidence the decision was made over. Absent on a record a version
    /// that kept no count wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_count: Option<u32>,
}

impl DecisionRecord {
    /// Whether this decision, standing over a wording observed
    /// `instance_count` times, closes it. A verdict closes it outright. A
    /// deferral holds it until it has been observed more often than when the
    /// deferral was recorded — a count rather than a clock, so a sighting a
    /// merge brings in reopens it whatever its timestamp.
    pub(super) fn closes(&self, instance_count: u32) -> bool {
        self.decision.is_verdict()
            || self
                .instance_count
                .is_some_and(|seen| instance_count <= seen)
    }

    /// The order two decisions of one kind stand in, greatest standing: the
    /// latest, and of two sharing a timestamp the one made over more
    /// sightings, then by decision and text — content alone, so a tie two
    /// branches recorded is decided the same way whichever was merged last.
    fn standing_order(&self) -> (Timestamp, Option<u32>, &str, &str) {
        (
            self.timestamp,
            self.instance_count,
            self.decision.as_str(),
            &self.decision_text,
        )
    }
}

/// The decision standing over each `(tag, normalized_text)`. A verdict stands
/// over any deferral; among verdicts, or among deferrals where no verdict was
/// recorded, the one first in [`DecisionRecord::standing_order`] stands. That
/// order is the records' content rather than their lines, so neither the
/// direction a merge took nor the file a record sits in decides it. A deferral with no count is
/// not a standing decision: the versions that wrote one read it as
/// informational. What the survey closes and what the recorder admits are
/// both read from it.
pub(super) fn standing(records: Vec<DecisionRecord>) -> HashMap<(String, String), DecisionRecord> {
    let mut standing: HashMap<(String, String), DecisionRecord> = HashMap::new();
    for record in records {
        if !record.decision.is_verdict() && record.instance_count.is_none() {
            continue;
        }
        let key = (record.tag.clone(), record.normalized_text.clone());
        let stands = match standing.get(&key) {
            None => true,
            Some(held) => match (held.decision.is_verdict(), record.decision.is_verdict()) {
                (true, false) => false,
                (false, true) => true,
                _ => record.standing_order() >= held.standing_order(),
            },
        };
        if stands {
            standing.insert(key, record);
        }
    }
    standing
}

pub struct DecisionLedger {
    dir: PathBuf,
}

impl DecisionLedger {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The file a tag's decisions are appended to.
    pub(super) fn file_for(&self, tag: &str) -> Result<PathBuf> {
        Ok(self
            .dir
            .join(format!("{}.jsonl", super::tag_filename_stem(tag)?)))
    }

    /// Append one record. A key written unnormalized is refused here as the
    /// load refuses it: what the ledger accepts is what it reads back.
    pub fn append(&self, record: &DecisionRecord) -> Result<()> {
        let path = self.file_for(&record.tag)?;
        if super::normalize(&record.normalized_text) != record.normalized_text {
            return Err(Error::LifecycleObservationCorrupt {
                path,
                message: format!(
                    "a decision to append: normalized_text {:?} is not normalized",
                    record.normalized_text
                ),
            });
        }
        let line = serde_json::to_string(record).map_err(|e| Error::IoFailure {
            path: path.clone(),
            source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
        })?;
        path_guard::append_line(&path, line.as_bytes())?;
        Ok(())
    }

    pub fn load_all(&self) -> Result<Vec<DecisionRecord>> {
        // Every failure to read surfaces rather than shortening the result: a
        // ledger read short loses decisions from what stands over each wording,
        // resurfacing already-resolved candidates and corrupting the demote
        // precondition, and one that could not be read at all is not one
        // holding no decisions.
        if !super::ledger_dir_present(&self.dir)? {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        let entries = std::fs::read_dir(&self.dir).map_err(|e| Error::IoFailure {
            path: self.dir.clone(),
            source: e,
        })?;
        let mut paths: Vec<PathBuf> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| Error::IoFailure {
                path: self.dir.clone(),
                source: e,
            })?;
            let p = entry.path();
            if super::is_ledger_file(&p) {
                paths.push(p);
            }
        }
        paths.sort();
        for path in paths {
            let content = std::fs::read_to_string(&path).map_err(|e| Error::IoFailure {
                path: path.clone(),
                source: e,
            })?;
            for (idx, line) in content.lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                let corrupt = |message: String| Error::LifecycleObservationCorrupt {
                    path: path.clone(),
                    message: format!("decision line {}: {message}", idx + 1),
                };
                let record = serde_json::from_str::<DecisionRecord>(line)
                    .map_err(|e| corrupt(e.to_string()))?;
                // The survey keys a group by the normalized text, so a key
                // written any other way names no group and closes nothing.
                if super::normalize(&record.normalized_text) != record.normalized_text {
                    return Err(corrupt(format!(
                        "normalized_text {:?} is not normalized",
                        record.normalized_text
                    )));
                }
                out.push(record);
            }
        }
        Ok(out)
    }
}
