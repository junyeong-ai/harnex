//! `harnex lifecycle` end to end, over the configuration a scaffold ships.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use harness_core::path_guard::write_atomic;

/// The fields the curate skill reads off the retirement sweep by name. The
/// skill is a procedure a project runs, not code, and nothing but this guard
/// holds it to the envelope it reads (constitution IX): a field the sweep
/// drops would be read as an answer by its absence.
const CURATE_READS: &[&str] = &["kinds_processed", "kinds_skipped"];

/// The `harness.toml` a scaffold seeds, which declares no `[[kinds]]`.
fn seed_config() -> String {
    let seed = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/harnex/templates/common/harness.toml");
    std::fs::read_to_string(&seed).unwrap_or_else(|e| panic!("read {}: {e}", seed.display()))
}

/// The curate skill a scaffold ships.
fn curate() -> String {
    let curate = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/harnex/templates/common/skills/harness-curate/SKILL.md");
    std::fs::read_to_string(&curate).unwrap_or_else(|e| panic!("read {}: {e}", curate.display()))
}

fn retire(root: &Path) -> serde_json::Value {
    let out = Command::new(env!("CARGO_BIN_EXE_harnex"))
        .current_dir(root)
        .args(["lifecycle", "retire"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn warning_codes(envelope: &serde_json::Value) -> Vec<String> {
    envelope["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["code"].as_str().unwrap().to_string())
        .collect()
}

/// An empty verdict list reads the same whether the sweep walked every
/// artifact or had none to walk, so the second case says so.
#[test]
fn a_sweep_with_no_declared_kind_says_it_walked_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let seed = seed_config();
    assert!(
        !seed.contains("\n[[kinds]]"),
        "the seed now declares a kind, so this no longer tests the scaffold"
    );
    write_atomic(&tmp.path().join("harness.toml"), seed.as_bytes()).unwrap();

    let json = retire(tmp.path());
    assert_eq!(json["data"]["kinds_processed"], serde_json::json!([]));
    assert!(
        warning_codes(&json).contains(&"retire-no-kinds".to_string()),
        "{json}"
    );
    // The curate skill is the reader this warning exists for, and it matches
    // the code as text: a renamed code leaves it waiting for one that never
    // comes.
    let curate = curate();
    for code in warning_codes(&json) {
        if code.starts_with("retire-") {
            assert!(
                curate.contains(&format!("`{code}`")),
                "the curate skill does not name `{code}`, the warning the sweep emits"
            );
        }
    }

    let declared = format!(
        "{seed}\n[[kinds]]\nname = \"rule\"\nglob = \".claude/rules/*.md\"\nfoundation = false\n"
    );
    write_atomic(&tmp.path().join("harness.toml"), declared.as_bytes()).unwrap();
    let json = retire(tmp.path());
    assert!(
        !warning_codes(&json).contains(&"retire-no-kinds".to_string()),
        "{json}"
    );
}

/// Every field a document cites — a code span holding one identifier and
/// nothing else.
///
/// Fenced blocks are excluded, and so is any span holding more than one word:
/// both hold the invocations the skill runs, and `harnex lifecycle retire`
/// names a subcommand, not a field. A field is named on its own.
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

/// The sweep the curate skill reads is the one the built binary emits against
/// the config the scaffold ships, and every field the skill names on its own
/// is one this guard watches.
#[test]
fn the_curate_skill_reads_fields_the_sweep_carries() {
    let tmp = tempfile::tempdir().unwrap();
    write_atomic(&tmp.path().join("harness.toml"), seed_config().as_bytes()).unwrap();
    let carried: BTreeSet<String> = retire(tmp.path())["data"]
        .as_object()
        .expect("the sweep is an object")
        .keys()
        .cloned()
        .collect();
    for field in CURATE_READS {
        assert!(
            carried.contains(*field),
            "the curate skill reads `{field}` off the retirement sweep, which carries \
             {carried:?} — the envelope dropped a field the skill is written against"
        );
    }

    // Compared whole, never intersected with what the envelope carries: an
    // intersection cannot see a citation of a field that does not exist.
    let watched: BTreeSet<String> = CURATE_READS.iter().map(|f| (*f).to_string()).collect();
    let cited = cited_identifiers("the curate skill", &curate());
    assert_eq!(
        cited, watched,
        "the curate skill names {cited:?} on their own and this guard watches \
         {watched:?}. Register a new citation in CURATE_READS, restore the field \
         the prose still names, or stop naming one the envelope never carried"
    );
}
