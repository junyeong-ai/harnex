//! Drift guard for the claim grammar the shipped documentation teaches.
//!
//! Three documents tell an author how to mark a claim, and [`parse_claims`] is
//! what decides where a marker resolves. A form shown in one and dropped by
//! the other produces the worst outcome this gate has: the author writes the
//! citation the documentation asked for, `harnex check` reports clean, and
//! nothing was ever resolved.
//!
//! Both directions, because each catches a different mistake — an example the
//! parser no longer reads, and an anchor the parser gained that a document
//! does not teach. The denominator is `AnchorKind::ALL`, which the macro
//! generates: an anchor added to `Anchor` forces an arm in `Anchor::kind`,
//! which forces a variant here, and no step in that chain is a list anyone
//! keeps by hand.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

mod common;

use harness_core::evidence::{self, AnchorKind, parse_claims};
use harness_core::validate::{
    AgentValidator, OutputStyleValidator, RuleValidator, SkillValidator, SurfaceValidator,
};

/// The documents that teach the claim grammar, each the whole of
/// `AnchorKind::ALL`.
///
/// Three sites spell the grammar, each whole, and each is read before writing a
/// claim: `harness.toml` beside the section that turns the check on,
/// `rule-template.md` in the skeleton every generated rule starts from, and
/// README as the oracle's public surface. Nothing else respells it: the
/// plugin's `extend rule` procedure names the concept and points at the
/// template, and the parser's own module points at the enumerations beside it.
const GRAMMAR: &[&str] = &[
    "README.md",
    "plugins/harnex/templates/common/harness.toml",
    "plugins/harnex/templates/common/rule-template.md",
];

fn repo_file(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{relative} unreadable at {}: {e}", path.display()))
}

/// The anchors a document demonstrates, read the way the gate reads one.
///
/// A marker at a time, because these examples sit inside fences, HTML
/// comments and TOML comments — where the parser is right to ignore them,
/// and where this guard still has to know whether the form on the page is a
/// form it accepts. The leading whitespace goes with the container: kept, an
/// example indented under a bullet is an indented code block on its own, and
/// the guard would be measuring the layout rather than the grammar.
fn anchors_taught(text: &str) -> Vec<(String, AnchorKind)> {
    text.lines()
        .filter(|line| line.contains("[file:"))
        .flat_map(|line| parse_claims(line.trim_start()))
        .map(|claim| (claim.path, claim.anchor.kind()))
        .collect()
}

#[test]
fn every_documented_form_is_one_the_parser_reads() {
    for document in GRAMMAR {
        let text = repo_file(document);
        let mut shown = 0;
        for line in text.lines().filter(|l| l.contains("[file:")) {
            shown += 1;
            assert!(
                !anchors_taught(line.trim_start()).is_empty(),
                "{document} shows a marker the parser resolves to nothing, so the form on \
                 the page is one the gate would drop in a rule: {line}"
            );
        }
        assert!(
            shown > 0,
            "{document} stopped showing the claim grammar at all"
        );
    }
}

#[test]
fn every_document_teaches_every_anchor_the_parser_reads() {
    // An anchor the parser reads and a document does not teach is a
    // capability an author reading that document cannot discover — and one
    // whose absence from a rule looks exactly like a rule that needed no
    // citation.
    let known: BTreeSet<AnchorKind> = AnchorKind::ALL.iter().copied().collect();
    for document in GRAMMAR {
        let taught: BTreeSet<AnchorKind> = anchors_taught(&repo_file(document))
            .iter()
            .map(|(_, kind)| *kind)
            .collect();
        assert_eq!(
            taught, known,
            "{document} teaches {taught:?} and the parser reads {known:?}"
        );
    }
}

#[test]
fn readmes_examples_resolve_through_the_gate_they_describe() {
    // README's examples name paths in this repository, so the grammar is not
    // only parsed but demonstrated — and the demonstration is run through
    // `evidence::verify_text` rather than re-decided here. A second resolver in
    // the guard is how a documented anchor stops resolving in the gate while
    // the guard stays green (constitution IX).
    //
    // The other two documents ship to projects that do not exist yet, so
    // their examples are illustrative and only their parse is checked above.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let readme = repo_file("README.md");
    let shown: Vec<&str> = readme
        .lines()
        .filter(|line| line.contains("[file:"))
        .collect();
    let anchors = AnchorKind::ALL.len();
    assert_eq!(
        shown.len(),
        anchors,
        "the parser reads {anchors} anchors and README shows {} examples — one each is \
         what makes every taught form a demonstrated one",
        shown.len()
    );
    for line in shown {
        let findings = evidence::verify_text(line.trim_start(), Path::new("README.md"), &root);
        assert!(
            findings.is_empty(),
            "README teaches an example the gate rejects: {line}\n{findings:#?}"
        );
    }
}

#[test]
fn every_tracked_file_carrying_the_marker_is_accounted_for() {
    // The trigger is the corpus, not a list. A document that starts spelling
    // the grammar — teaching it, or making a claim — is caught here the moment
    // it is tracked, and its author either routes it to the gate that reads
    // it, adds it to `GRAMMAR`, or names it above with a reason. A
    // hand-written whitelist can only catch what it already knows about.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tracked: Vec<String> = common::tracked(&root, ".")
        .iter()
        .map(|path| {
            path.strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();

    let carrying: Vec<&str> = tracked
        .iter()
        .map(String::as_str)
        .filter(|path| {
            std::fs::read(root.join(path))
                .map(|bytes| bytes.windows(6).any(|w| w == b"[file:"))
                .unwrap_or(false)
        })
        .collect();
    assert!(
        carrying.len() > 5,
        "the marker was found almost nowhere: {carrying:?}"
    );

    // The globs `check`'s evidence arm discovers with, read as discovery reads
    // them: a file beside a skill's `SKILL.md` is not one of them.
    let shape_validated = |path: &str| {
        <RuleValidator as SurfaceValidator>::covers(path)
            || <SkillValidator as SurfaceValidator>::covers(path)
            || <AgentValidator as SurfaceValidator>::covers(path)
            || <OutputStyleValidator as SurfaceValidator>::covers(path)
    };
    let accounted = |path: &str| {
        // Resolved by `harnex check` over this repository, which CI runs: every
        // memory file the repository owns, at any depth, and each surface the
        // gate validates for shape.
        Path::new(path).file_name().is_some_and(|name| name == "CLAUDE.md")
            || shape_validated(path)
            // Resolved by `plugin_claims_resolve`, against the plugin root.
            || (path.starts_with("plugins/harnex/")
                && path.ends_with(".md")
                && !path.starts_with("plugins/harnex/templates/"))
            // Resolved by `pattern_claims_resolve`, in the layout it installs to.
            || (path.starts_with("plugins/harnex/templates/patterns/") && path.ends_with(".md"))
            // Resolved by `plugin_scaffold_validates`, in the scaffolded project.
            || (path.starts_with("plugins/harnex/templates/common/skills/")
                && path.ends_with("/SKILL.md"))
            // Parsed by this guard.
            || GRAMMAR.contains(&path)
            // Source and tests: the marker is code.
            || (path.starts_with("crates/") && path.ends_with(".rs"))
    };
    let stray: Vec<&str> = carrying
        .iter()
        .copied()
        .filter(|path| !accounted(path))
        .collect();
    assert!(
        stray.is_empty(),
        "these tracked files carry the claim marker and nothing checks them — route each to \
         the gate that reads it, or add it to `GRAMMAR`:\n  {}",
        stray.join("\n  ")
    );
}
