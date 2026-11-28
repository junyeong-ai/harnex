//! Drift guard: the harnex plugin ships permission templates as committed
//! JSON so it never needs the `harnex` binary at scaffold time, but those
//! files are a *projection* of the built-in profiles — `profiles.rs` is the
//! single source of truth. This test fails if a template diverges from the
//! profile it is generated from.
//!
//! Regenerate a drifted template with:
//!   harnex policy permissions generate   # with [policy.permissions] profiles=["<profile>"]
//! then copy the `deny` (baseline) or `allow` (dev profile) array into the
//! matching template file.

use std::collections::BTreeSet;
use std::path::PathBuf;

use harness_core::policy::{PermissionProfile, ProfileRules};

fn template(rel: &str) -> BTreeSet<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/harnex/templates")
        .join(rel);
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read template {}: {e}", path.display()));
    let rules: Vec<String> = serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("parse template {}: {e}", path.display()));
    rules.into_iter().collect()
}

fn rule_set(rules: &[&'static str]) -> BTreeSet<String> {
    rules.iter().map(|s| s.to_string()).collect()
}

/// `(profile, template path)` for every `<lang>-dev` profile, derived from
/// the registry. A language added to `PermissionProfile::ALL` joins every
/// check below without an edit here — the pairing is what a hand-listed set
/// silently omits.
fn dev_profile_templates() -> Vec<(PermissionProfile, String)> {
    PermissionProfile::ALL
        .iter()
        .filter_map(|profile| {
            profile
                .as_str()
                .strip_suffix("-dev")
                .map(|lang| (*profile, format!("{lang}/permissions.allow.json")))
        })
        .collect()
}

/// Which of a profile's lists a template projects.
type RuleList = fn(&ProfileRules) -> &[&'static str];

/// The two language-agnostic templates, the profile each projects, and which
/// of its lists. Both land on the foundation tier, so a stack with no
/// language profile still receives a deny floor and an allow floor.
const FOUNDATION_TEMPLATES: &[(&str, PermissionProfile, RuleList)] = &[
    (
        "common/permissions.deny.json",
        PermissionProfile::Baseline,
        |r| &r.deny,
    ),
    (
        "common/permissions.allow.json",
        PermissionProfile::Workspace,
        |r| &r.allow,
    ),
];

#[test]
fn foundation_templates_match_their_profiles() {
    for (rel, profile, list) in FOUNDATION_TEMPLATES {
        assert_eq!(
            template(rel),
            rule_set(list(&profile.rules())),
            "{rel} drifted from the `{}` profile",
            profile.as_str()
        );
    }
}

#[test]
fn the_foundation_and_language_allow_sets_are_disjoint() {
    // Both tiers merge into `permissions.allow`, and the union is a sorted
    // set — a rule listed on both sides would collapse silently and leave two
    // owners for one grant.
    let floor = template("common/permissions.allow.json");
    for (_, rel) in dev_profile_templates() {
        let lang = template(&rel);
        let overlap: Vec<&String> = lang.intersection(&floor).collect();
        assert!(
            overlap.is_empty(),
            "{rel} repeats workspace floor rules {overlap:?}; the floor is foundation-tier"
        );
    }
}

#[test]
fn lang_allow_templates_match_dev_profiles() {
    for (profile, rel) in dev_profile_templates() {
        assert_eq!(
            template(&rel),
            rule_set(&profile.rules().allow),
            "{rel} drifted from the `{}` profile allow set",
            profile.as_str()
        );
    }
}

#[test]
fn no_profile_or_template_carries_duplicate_rules() {
    // Set comparison alone would hide a rule listed twice on one side. Assert
    // exact-mirror integrity: neither profiles nor templates carry duplicates.
    fn assert_unique<T: Ord>(label: &str, rules: &[T]) {
        let unique: BTreeSet<&T> = rules.iter().collect();
        assert_eq!(
            unique.len(),
            rules.len(),
            "{label} contains duplicate rules"
        );
    }
    for profile in PermissionProfile::ALL {
        let (rules, name) = (profile.rules(), profile.as_str());
        assert_unique(&format!("profile '{name}' deny"), &rules.deny);
        assert_unique(&format!("profile '{name}' allow"), &rules.allow);
        assert_unique(&format!("profile '{name}' ask"), &rules.ask);
    }
    let mut templates: Vec<String> = FOUNDATION_TEMPLATES
        .iter()
        .map(|(rel, ..)| (*rel).to_string())
        .collect();
    templates.extend(dev_profile_templates().into_iter().map(|(_, rel)| rel));
    for rel in templates {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../plugins/harnex/templates")
            .join(&rel);
        let raw = std::fs::read_to_string(&path).unwrap();
        let rules: Vec<String> = serde_json::from_str(&raw).unwrap();
        assert_unique(&format!("template {rel}"), &rules);
    }
}

#[test]
fn all_profile_bash_rules_use_canonical_space_wildcard() {
    // Lock the space-then-`*` spelling across every profile. The colon form
    // `cmd:*` is an equivalent trailing wildcard, so allowing both spellings
    // invites semantic duplicates (`destroy *` + `destroy:*`) that an exact
    // set comparison cannot see. Forbidding `:*)` at the source removes the
    // class without the false positives a normalized-base dedup would hit
    // (e.g. `rm -rf /` vs `rm -rf /*`).
    for profile in PermissionProfile::ALL {
        let rules = profile.rules();
        for rule in rules.deny.iter().chain(&rules.allow).chain(&rules.ask) {
            assert!(
                !rule.contains(":*)"),
                "profile '{}' rule '{rule}' uses colon-style wildcard; use ` *`",
                profile.as_str()
            );
        }
    }
}

#[test]
fn every_dev_profile_has_a_committed_allow_template() {
    // Guards the reverse gap: a new `*-dev` profile must ship a template so
    // the plugin can scaffold it without the binary.
    for (profile, rel) in dev_profile_templates() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../plugins/harnex/templates")
            .join(&rel);
        assert!(
            path.exists(),
            "dev profile '{}' has no plugin template at {rel}",
            profile.as_str()
        );
    }
}
