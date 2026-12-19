//! # spec — when each closed vocabulary was last measured against the docs
//!
//! Every `KNOWN_*` set in this crate mirrors a surface of the Claude Code
//! spec, and the tests that guard them compare each set to the plugin's
//! reference doc — a closed loop, because both sides are ours. Nothing in the
//! repository compares either side to the upstream documentation, so the two
//! drift together and the suite stays green while doing it. That is the
//! failure harnex exists to prevent, and it has landed twice: a hook event
//! and four skill keys shipped absent, each turning a correct harness into a
//! finding.
//!
//! A stamp closes the loop without a network call. Each surface records the
//! date it was verified and a digest of exactly what was verified. The digest
//! is what makes the date honest: `spec_stamps_match_live_vocabularies` fails
//! the build when a set changes and its digest does not, so a stamp cannot
//! quietly describe a vocabulary it no longer covers; moving the date with
//! the digest is the author's act. Staleness is then a date
//! comparison — it reports that an answer is old, never that it is wrong,
//! which is the only claim available offline.
//!
//! ## What this module refuses to do
//!
//! - Never fetch. Article I keeps the network out of command time; a
//!   scheduled job may fetch and open a pull request, and a stamp records the
//!   date of what that job last landed.
//! - Never parse a rendered doc to re-derive a set. Extraction from prose has
//!   a false-positive floor, and a wrong auto-update is worse than a stale
//!   one that says so.
//! - Never report staleness at command time. It is a property of this
//!   binary, not of the project a command was pointed at, and no one reading
//!   an envelope can re-read a page. The comparison runs where a re-read can
//!   still happen — before a release, in
//!   `tests::every_stamp_is_inside_the_window_today`, which an ordinary test
//!   run ignores so that no suite fails on a calendar with no code change
//!   behind it.

use jiff::Unit;
use jiff::civil::Date;

use crate::policy::rule;
use crate::validate::{agents, output_styles, settings, skills};

/// Age past which a stamp holds a release back until its page is re-read.
/// Generous on purpose: a window that closed monthly would turn the re-read
/// into a chore done to clear the gate rather than a reading.
pub const MAX_AGE_DAYS: i64 = 90;

/// One Claude Code documentation surface and everything harnex carries from it.
#[derive(Debug, Clone, Copy)]
pub struct SpecSurface {
    /// Stable identifier, named by the release gate's failure.
    pub name: &'static str,
    /// Documentation page the surface was read from.
    pub doc: &'static str,
    /// Every closed set harnex mirrors from the page, labelled, as the owning
    /// module declares them beside its constants. Empty for a page that lists
    /// nothing harnex mirrors, whose date then speaks for its prose alone.
    ///
    /// That a *new* constant reaches its module's `SPEC_SETS` is
    /// discipline-held. Two mechanisms could bind it and neither is worth its
    /// price. A scan of this crate's own source is forbidden outright by
    /// `keep-soften-cut` — a pattern match over source has a false-positive
    /// floor, and `DANGEROUS_ALLOW_BASES` is a live instance of what it would
    /// misread. Deriving each constant from its `SPEC_SETS` row instead works
    /// and costs nothing at runtime, but it puts every vocabulary one hop from
    /// its values — and the activity these constants exist for is a person
    /// comparing them line by line against a documentation page. Taxing the
    /// reading to defend the registration is the wrong trade, the more so
    /// because an author can still write a bare constant and bypass it.
    ///
    /// So the declaration buys visibility, not enforcement: an omission shows
    /// up in one place per module instead of only by reading every check.
    pub vocabulary: &'static [(&'static str, &'static [&'static str])],
    /// ISO date this surface was last read whole — every fact harnex carries
    /// from it, the mirrored sets and the prose bullets in `spec-facts.md`
    /// alike. The digest can only vouch for what it hashes, so this date is
    /// the sole thing that speaks for the prose, and advancing it after
    /// re-deriving the sets alone states a re-reading that did not happen.
    ///
    /// Where a bullet says what the runtime *does* rather than what the page
    /// lists, the page is the weaker witness: `harnex session facts` reads
    /// transcripts of the runtime doing it. A claim that Stop discards
    /// `additionalContext` survived a re-measure of this surface while the
    /// transcripts already on disk held both of that event's channels
    /// delivering.
    pub measured: &'static str,
    /// Digest of the vocabulary as measured. Held equal to the live constants
    /// by a test, so editing a set without re-measuring fails the build.
    pub digest: u64,
}

impl SpecSurface {
    pub const ALL: &'static [Self] = &[
        Self {
            name: "hooks",
            doc: "/en/hooks",
            vocabulary: settings::HOOK_SPEC_SETS,
            measured: "2026-12-19",
            digest: 0x8715_2abb_b6a3_26af,
        },
        Self {
            name: "skills",
            doc: "/en/skills",
            vocabulary: skills::SPEC_SETS,
            measured: "2026-10-17",
            digest: 0x7eef_4d1d_783a_4980,
        },
        Self {
            name: "sub-agents",
            doc: "/en/sub-agents",
            vocabulary: agents::SPEC_SETS,
            measured: "2026-12-10",
            digest: 0xf1ba7f17d41acf68,
        },
        Self {
            name: "output-styles",
            doc: "/en/output-styles",
            vocabulary: output_styles::SPEC_SETS,
            measured: "2026-12-10",
            digest: 0x87fa_1462_4b13_6476,
        },
        Self {
            name: "settings",
            doc: "/en/settings",
            vocabulary: &[],
            measured: "2026-12-10",
            digest: 0xcbf2_9ce4_8422_2325,
        },
        Self {
            name: "settings-reference",
            doc: "/en/settings-reference",
            vocabulary: settings::SPEC_SETS,
            measured: "2026-12-10",
            digest: 0x2c6c_7570_e8d5_f9b7,
        },
        Self {
            name: "permissions",
            doc: "/en/permissions",
            vocabulary: rule::SPEC_SETS,
            measured: "2026-12-10",
            digest: 0x18f8_5df8_6f02_6eba,
        },
        Self {
            name: "memory",
            doc: "/en/memory",
            vocabulary: &[],
            measured: "2026-12-10",
            digest: 0xcbf2_9ce4_8422_2325,
        },
        Self {
            name: "sandboxing",
            doc: "/en/sandbox-reference",
            vocabulary: crate::guard::floor::sandbox::SPEC_SETS,
            measured: "2026-12-19",
            digest: 0x4899_a8f2_6821_2f18,
        },
    ];

    /// Digest of the live vocabulary, for comparison against [`Self::digest`].
    pub fn live_digest(&self) -> u64 {
        digest(self.vocabulary)
    }

    /// Whole days between the measurement and `today`. Negative when the
    /// stamp is dated ahead of the clock.
    ///
    /// The largest unit is stated rather than inherited: a span that balanced
    /// into months would report only its day component, and the check would
    /// then read a year-old stamp as days old.
    pub fn age_days(&self, today: Date) -> Option<i64> {
        let measured = Date::strptime("%Y-%m-%d", self.measured).ok()?;
        measured
            .until((Unit::Day, today))
            .ok()
            .map(|s| i64::from(s.get_days()))
    }
}

/// FNV-1a over every labelled set.
///
/// Hand-rolled because the digest is committed to source: `DefaultHasher` is
/// explicitly unstable across releases, so a toolchain bump would rewrite
/// every stamp and the guard would read as drift.
///
/// The label is hashed with its values so a set boundary is visible: chaining
/// the values alone would let a value move from one set to another — a real
/// spec change — without moving the digest. A separator keeps `["ab", "c"]`
/// and `["a", "bc"]` distinct.
pub fn digest(sets: &[(&str, &[&str])]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    const UNIT: u8 = 0x1f;
    const GROUP: u8 = 0x1d;
    let mut hash = OFFSET;
    let mut feed = |bytes: &[u8], sep: u8| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(PRIME);
        }
        hash ^= u64::from(sep);
        hash = hash.wrapping_mul(PRIME);
    };
    for (label, values) in sets {
        feed(label.as_bytes(), GROUP);
        for value in *values {
            feed(value.as_bytes(), UNIT);
        }
    }
    hash
}

#[cfg(test)]
mod tests {
    use jiff::tz::TimeZone;

    use super::*;

    /// The earliest measurement across all surfaces.
    ///
    /// Every assertion below is about the aggregate, so it has to be anchored
    /// on a date where the aggregate claim holds by construction. The oldest
    /// stamp is that date: every other surface was read later and so cannot be
    /// further past the window than this one. Anchoring on a *named* surface
    /// instead couples the test to a spread the stamps are meant to have —
    /// surfaces are re-measured one at a time, so re-reading only the hooks
    /// page would fail these tests for a staleness they do not test.
    fn oldest_measurement() -> Date {
        SpecSurface::ALL
            .iter()
            .filter_map(|s| Date::strptime("%Y-%m-%d", s.measured).ok())
            .min()
            .expect("at least one surface is measured")
    }

    /// Every surface whose stamp is past [`MAX_AGE_DAYS`] on `today`. A date
    /// that does not parse is past it: a gate cannot vouch for a stamp it
    /// cannot read.
    fn past_window(today: Date) -> Vec<&'static SpecSurface> {
        SpecSurface::ALL
            .iter()
            .filter(|surface| surface.age_days(today).is_none_or(|age| age > MAX_AGE_DAYS))
            .collect()
    }

    /// The release gate. Ignored by an ordinary run, which must never fail on
    /// a calendar with no code change behind it; the release chain
    /// (`.claude/skills/release/SKILL.md`) and the release workflow's
    /// `spec-stamps` job run it by name before anything ships.
    #[test]
    #[ignore = "release gate: fails by the date alone, so only a release runs it"]
    fn every_stamp_is_inside_the_window_today() {
        let today = jiff::Timestamp::now()
            .to_zoned_datetime(TimeZone::UTC)
            .date();
        let stale: Vec<String> = past_window(today)
            .iter()
            .map(|s| format!("'{}' ({}, read {})", s.name, s.doc, s.measured))
            .collect();
        assert!(
            stale.is_empty(),
            "past the {MAX_AGE_DAYS}-day window on {today}: {}. Re-read each page whole by \
             .claude/rules/spec.md's steps, then move its `measured`",
            stale.join(", ")
        );
    }

    #[test]
    fn no_stamp_is_past_the_window_on_the_day_of_measurement() {
        assert!(past_window(oldest_measurement()).is_empty());
    }

    #[test]
    fn no_stamp_is_past_the_window_on_the_boundary_day() {
        let today = oldest_measurement()
            .checked_add(jiff::Span::new().days(MAX_AGE_DAYS))
            .unwrap();
        assert!(
            past_window(today).is_empty(),
            "the boundary day is still inside the window"
        );
    }

    #[test]
    fn every_stamp_is_past_the_window_the_day_after_it() {
        let today = SpecSurface::ALL
            .iter()
            .filter_map(|s| Date::strptime("%Y-%m-%d", s.measured).ok())
            .max()
            .unwrap()
            .checked_add(jiff::Span::new().days(MAX_AGE_DAYS + 1))
            .unwrap();
        assert_eq!(past_window(today).len(), SpecSurface::ALL.len());
    }

    #[test]
    fn a_stamp_dated_ahead_of_the_clock_is_inside_the_window() {
        let today = oldest_measurement()
            .checked_sub(jiff::Span::new().days(10))
            .unwrap();
        assert!(past_window(today).is_empty());
    }

    #[test]
    fn digest_separates_values_that_concatenate_alike() {
        assert_ne!(
            digest(&[("s", &["ab", "c"])]),
            digest(&[("s", &["a", "bc"])])
        );
    }

    #[test]
    fn digest_is_order_sensitive() {
        assert_ne!(digest(&[("s", &["a", "b"])]), digest(&[("s", &["b", "a"])]));
    }

    #[test]
    fn digest_sees_a_value_moving_across_a_set_boundary() {
        // Chaining the values alone would hide this: both spellings flatten to
        // the same sequence, yet one is a real spec change.
        assert_ne!(
            digest(&[("one", &["a", "b", "x"]), ("two", &["m"])]),
            digest(&[("one", &["a", "b"]), ("two", &["x", "m"])])
        );
    }

    #[test]
    fn digest_sees_a_set_being_renamed() {
        assert_ne!(digest(&[("one", &["a"])]), digest(&[("uno", &["a"])]));
    }

    #[test]
    fn no_stamped_set_is_empty() {
        for surface in SpecSurface::ALL {
            for (label, values) in surface.vocabulary {
                assert!(
                    !values.is_empty(),
                    "surface '{}' stamps an empty set '{label}'",
                    surface.name
                );
            }
        }
    }

    #[test]
    fn every_measured_date_parses() {
        let today = Date::constant(2026, 8, 17);
        for surface in SpecSurface::ALL {
            assert!(
                surface.age_days(today).is_some(),
                "surface '{}' has an unparseable `measured` date '{}'",
                surface.name,
                surface.measured
            );
            let read = Date::strptime("%Y-%m-%d", surface.measured).unwrap();
            assert_eq!(read.to_string(), surface.measured, "{}", surface.name);
        }
    }

    #[test]
    fn age_counts_whole_days_across_month_and_year_boundaries() {
        let surface = SpecSurface::ALL[0];
        let measured = Date::strptime("%Y-%m-%d", surface.measured).unwrap();
        // A span balanced into months would report a day component near zero
        // here; the check must see the whole elapsed distance.
        for days in [45_i64, 200, 400, 1000] {
            let today = measured.checked_add(jiff::Span::new().days(days)).unwrap();
            assert_eq!(
                surface.age_days(today),
                Some(days),
                "age across {days} days must count days, not a balanced span"
            );
        }
    }

    #[test]
    fn age_counts_whole_days_from_the_measurement() {
        let surface = SpecSurface::ALL[0];
        let measured = Date::strptime("%Y-%m-%d", surface.measured).unwrap();
        assert_eq!(surface.age_days(measured), Some(0));
        assert_eq!(
            surface.age_days(measured.tomorrow().unwrap()),
            Some(1),
            "one day after the measurement is one day old"
        );
    }
}
