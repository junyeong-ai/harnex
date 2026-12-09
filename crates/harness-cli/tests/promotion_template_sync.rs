//! The promotion loop's drain is held to the envelopes the released binary emits.
//!
//! The curate pass DRAINS the lifecycle ledgers by reading fields off the
//! survey, the observation listing and the retirement sweep. It is a skill a
//! project runs, not code, and nothing but this test holds it to the CLI
//! surface it reads (constitution IX). Broken, the drain reads the absence of
//! a field the envelope stopped carrying as an answer.
//!
//! So the envelopes are not described here and then approximated — they are
//! produced by the built binary against the config the scaffold ships, and the
//! fields the skill cites are read off them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const CURATE: &str = "templates/common/skills/harness-curate/SKILL.md";
const SCAFFOLD_CONFIG: &str = "templates/common/harness.toml";

/// The fields the curate skill reads by name, each under the shape it reads it
/// off. A field is held to that shape, so one a shape drops is caught even
/// where another still spells the name. Both directions are checked: a field a
/// shape drops while the prose still names it, and one the prose starts naming
/// unwatched.
const DRAIN_READS: &[(&str, &[&str])] = &[
    (
        "the survey",
        &[
            "observations_read",
            "decisions_read",
            "groups_considered",
            "groups_resolved",
        ],
    ),
    ("a candidate", &["instance_count", "sources"]),
    ("the live layout", &["tags"]),
    ("a tag", &["sources", "resolved"]),
    ("a closed wording", &["decision", "sources"]),
    (
        "the retirement sweep",
        &["kinds_processed", "kinds_skipped"],
    ),
];

fn template(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/harnex")
        .join(relative);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{relative} unreadable at {}: {e}", path.display()))
}

/// A project carrying the config the scaffold ships, and nothing observed yet.
fn scaffolded() -> tempfile::TempDir {
    let project = tempfile::tempdir().expect("temp project");
    std::fs::write(
        project.path().join("harness.toml"),
        template(SCAFFOLD_CONFIG),
    )
    .expect("write the scaffold config");
    project
}

/// One envelope of the built binary, run inside `dir`.
fn envelope(dir: &Path, args: &[String]) -> serde_json::Value {
    let spelled = args.join(" ");
    let out = Command::new(env!("CARGO_BIN_EXE_harnex"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("`harnex {spelled}` did not run: {e}"));
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "`harnex {spelled}` emitted no envelope ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

fn data(dir: &Path, args: &[&str]) -> serde_json::Value {
    let owned: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    let envelope = envelope(dir, &owned);
    assert_eq!(
        envelope["ok"],
        serde_json::Value::Bool(true),
        "`harnex {}` failed: {envelope}",
        args.join(" ")
    );
    envelope["data"].clone()
}

/// Every field a document cites — a code span holding one identifier and
/// nothing else.
///
/// Two things are excluded, and both are commands rather than citations.
/// Fenced blocks hold the invocations the skill runs, and an inline span can
/// hold one too: `harnex lifecycle candidates` names a subcommand, not the
/// survey's `candidates` field, so reading its words as citations would report
/// a field consumption the document never wrote. A field is named on its own.
fn cited_identifiers(doc: &str, body: &str) -> BTreeSet<String> {
    let fences: Vec<&str> = body.split("```").collect();
    // Both delimiters balance, or the split silently drops the tail of the
    // document and every citation in it goes unread — a guard that stops
    // looking is a guard that reports whatever it saw first.
    assert!(
        fences.len() % 2 == 1,
        "{doc} leaves a ``` fence unclosed, so this guard would read only the \
         part of it before that fence"
    );
    let unfenced: String = fences.into_iter().step_by(2).collect::<Vec<_>>().join("\n");
    let spans: Vec<&str> = unfenced.split('`').collect();
    assert!(
        spans.len() % 2 == 1,
        "{doc} leaves a ` unclosed outside its fences, so this guard cannot \
         tell a citation from prose"
    );
    spans
        .iter()
        .skip(1)
        .step_by(2)
        .map(|span| span.trim())
        .filter(|span| {
            !span.is_empty() && span.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        .map(str::to_string)
        .collect()
}

#[test]
fn the_drain_prose_is_written_against_fields_the_envelopes_carry() {
    fn keys(value: serde_json::Value) -> BTreeSet<String> {
        value
            .as_object()
            .expect("an object")
            .keys()
            .cloned()
            .collect()
    }
    let project = scaffolded();
    // The envelopes as the binary emits them, and the records inside them as
    // they serialise — an empty ledger carries no candidate, tag or closed
    // wording to read their fields off.
    let shapes: BTreeMap<&str, BTreeSet<String>> = BTreeMap::from([
        (
            "the survey",
            keys(data(project.path(), &["lifecycle", "candidates"])),
        ),
        (
            "a candidate",
            keys(
                serde_json::to_value(harness_core::lifecycle::ObservationGroup {
                    tag: String::new(),
                    normalized_text: String::new(),
                    instance_count: 0,
                    span_days: 0,
                    first_seen: jiff::Timestamp::UNIX_EPOCH,
                    last_seen: jiff::Timestamp::UNIX_EPOCH,
                    sources: Vec::new(),
                })
                .unwrap(),
            ),
        ),
        (
            "the live layout",
            keys(data(project.path(), &["lifecycle", "observations"])),
        ),
        (
            "a tag",
            keys(
                serde_json::to_value(harness_core::lifecycle::TagObservations {
                    tag: String::new(),
                    sources: Vec::new(),
                    groups: Vec::new(),
                    resolved: Vec::new(),
                })
                .unwrap(),
            ),
        ),
        (
            "a closed wording",
            keys(
                serde_json::to_value(harness_core::lifecycle::ResolvedGroup {
                    normalized_text: String::new(),
                    decision: harness_core::lifecycle::PromotionDecision::Deferred,
                    sources: Vec::new(),
                })
                .unwrap(),
            ),
        ),
        (
            "the retirement sweep",
            keys(data(project.path(), &["lifecycle", "retire"])),
        ),
    ]);
    for (shape, fields) in DRAIN_READS {
        let carried = &shapes[shape];
        for field in *fields {
            assert!(
                carried.contains(*field),
                "the curate skill reads `{field}` off {shape}, which carries \
                 {carried:?} — the envelope dropped a field the drain is written against"
            );
        }
    }

    // Compared whole, never intersected with what the envelope carries: an
    // intersection cannot see a citation of a field that does NOT exist, and
    // a document still naming the retired `total` is the regression this
    // series exists to prevent.
    let watched: BTreeSet<String> = DRAIN_READS
        .iter()
        .flat_map(|(_, fields)| fields.iter().map(|f| (*f).to_string()))
        .collect();
    let cited = cited_identifiers(CURATE, &template(CURATE));
    assert_eq!(
        cited, watched,
        "the curate skill names {cited:?} on their own and this guard watches \
         {watched:?}. Register a new citation in DRAIN_READS under the shape it \
         is read off, restore the field the prose still names, or stop naming \
         one the envelope never carried"
    );
}
