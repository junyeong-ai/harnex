//! Drift guard for the envelope names the plugin's shipped prose depends on.
//!
//! Each document below is written against fields of a harness envelope or of
//! `harness.toml`. Renaming one would leave the prose describing a key nothing
//! carries, and a model reads an absent key as an answer rather than as an
//! error — a removal verb silently unavailable, or a judgement made against a
//! field the agent filled in for itself.
//!
//! A field is named with the type that carries it, because the names collide:
//! `sessions` belongs to both `Coverage` and `RepeatedBlock`, `chars` to three
//! types, and several of the entries below share a name with another type. Asking
//! only whether some schema somewhere has the name cannot see either of them
//! being renamed.
//!
//! Both directions, because each catches a different mistake: a name the
//! schema dropped, and a document that stopped citing a name this guard still
//! claims to watch. Constitution IX — no hand-maintained fact in two places
//! without a guard.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use harness_core::export::{SchemaTarget, schema_for};

/// Plugin documents and the fields each is written against, as `Type.field`.
const CONTRACTS: &[(&str, &[&str])] = &[
    (
        "reference/retire.md",
        &[
            "SessionFacts.harness",
            "HarnessFacts.hooks",
            "HarnessFacts.rule_loads",
            "RuleLoadGroup.paths",
            "HookCost.runs",
            "HookCost.total_ms",
            "HookCost.stops_with_prevention",
        ],
    ),
    (
        "templates/common/skills/harness-upkeep/work.md",
        &[
            "Config.trend",
            "Reviews.passes",
            "Reviews.longest",
            "Reviews.unrecorded",
            "GroupSize.bytes",
            "GroupSize.files",
        ],
    ),
    (
        "templates/patterns/review/review-and-fix/SKILL.md",
        &["Config.trend", "TrendConfig.review_trailer"],
    ),
    (
        // The agent judges one submission, and is told what these fields leave
        // out.
        "agents/session-judge.md",
        &[
            "Submission.citation",
            "Citation.file",
            "Citation.uuid",
            "Submission.edits",
            "Submission.written",
            "Submission.commits",
            "Submission.committed",
            "Submission.interrupts",
            "Submission.denials",
            "Submission.questions",
        ],
    ),
    (
        "commands/measure.md",
        &[
            "Config.meta",
            "MetaConfig.harnex_version",
            "SessionConfig.submission_sample",
            "SessionConfig.min_support",
            "BaselineWindow.observed_to",
            "BaselineWindow.models",
            "BaselineDiff.method_change",
            "BaselineDiff.harness_change",
            "MetricDelta.change",
            "Coverage.observed_from",
            "SessionFacts.prompts",
            "PromptFacts.submissions",
            "PromptFacts.across_sessions",
            "PromptFacts.within_sessions",
            "PromptFacts.block_chars",
            "PromptFacts.authored_chars",
            "SubmissionWindow.submissions",
            "Submission.prompt_ids",
            "Submission.rule_loads",
            "Submission.steered_away",
            "Submission.agent_turns",
            "Submission.written",
            "Submission.commits",
            "Submission.committed",
            "SessionFacts.recovery",
            "SessionFacts.context",
            "SessionFacts.delivery",
            "InstructionDelivery.governing",
            "InstructionDelivery.entered",
            "InstructionDelivery.unresolved_files",
            "RepositoryFacts.authored_in_span",
            "RepositoryFacts.by_fate",
            "CommitOutcome.reverted_by",
            "HarnessFacts.invocations",
            "HarnessFacts.rule_loads",
            "HarnessFacts.hooks",
            "HarnessFacts.denials",
        ],
    ),
];

fn plugin_file(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins/harnex")
        .join(relative);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{relative} unreadable at {}: {e}", path.display()))
}

/// Every named type in the schemas the plugin's prose reads, with the
/// properties it carries.
fn schema_types() -> BTreeMap<String, BTreeSet<String>> {
    fn take(types: &mut BTreeMap<String, BTreeSet<String>>, name: &str, body: &serde_json::Value) {
        if let Some(serde_json::Value::Object(properties)) = body.get("properties") {
            types.insert(name.to_string(), properties.keys().cloned().collect());
        }
    }

    let mut types = BTreeMap::new();
    for target in [
        SchemaTarget::Session,
        SchemaTarget::SessionSubmissions,
        SchemaTarget::SessionBaseline,
        SchemaTarget::Trend,
        SchemaTarget::Config,
    ] {
        let schema = schema_for(target);
        if let Some(title) = schema.get("title").and_then(serde_json::Value::as_str) {
            take(&mut types, title, &schema);
        }
        if let Some(serde_json::Value::Object(defs)) = schema.get("$defs") {
            for (name, body) in defs {
                take(&mut types, name, body);
            }
        }
    }
    types
}

fn split(qualified: &str) -> (&str, &str) {
    qualified
        .split_once('.')
        .unwrap_or_else(|| panic!("`{qualified}` names no type; write it as `Type.field`"))
}

/// Every identifier a document cites in a code span.
///
/// A citation is a code span, not a word. `tools`, `commits` and `harness` are
/// ordinary English in these documents, so searching the prose for them passes
/// whatever the prose says — including prose that stopped citing the field.
fn cited_identifiers(doc: &str, body: &str) -> BTreeSet<String> {
    let spans: Vec<&str> = body.split('`').collect();
    assert!(
        spans.len() % 2 == 1,
        "{doc} leaves a ` unclosed, so this guard cannot tell a citation from prose"
    );
    spans
        .iter()
        .skip(1)
        .step_by(2)
        .flat_map(|span| span.split(|c: char| !c.is_alphanumeric() && c != '_'))
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn every_field_the_prose_depends_on_is_carried_by_the_type_named_with_it() {
    let types = schema_types();
    for (doc, fields) in CONTRACTS {
        for qualified in *fields {
            let (owner, field) = split(qualified);
            let properties = types.get(owner).unwrap_or_else(|| {
                panic!("{doc} is written against `{qualified}`, and no schema carries `{owner}`")
            });
            assert!(
                properties.contains(field),
                "{doc} is written against `{qualified}`, and `{owner}` has no `{field}`"
            );
        }
    }
}

#[test]
fn every_field_this_guard_watches_is_still_cited_in_a_code_span() {
    for (doc, fields) in CONTRACTS {
        let cited = cited_identifiers(doc, &plugin_file(doc));
        for qualified in *fields {
            let (_, field) = split(qualified);
            assert!(
                cited.contains(field),
                "`{field}` is guarded here but {doc} cites it in no code span; \
                 either the contract changed or this guard is watching nothing"
            );
        }
    }
}

#[test]
fn the_command_dispatches_the_agent_the_plugin_ships() {
    let command = plugin_file("commands/measure.md");
    let agent = plugin_file("agents/session-judge.md");
    let name = agent
        .lines()
        .find_map(|l| l.strip_prefix("name: "))
        .expect("the agent declares a name");

    // Plugin agents are namespaced `plugin:agent`, and the bare name does not
    // resolve — verified against an installed copy, where `session-judge` is
    // absent and `harnex:session-judge` is what exists.
    let qualified = format!("harnex:{name}");
    assert!(
        command.contains(&qualified),
        "measure.md must dispatch `{qualified}`; the bare `{name}` is not a type \
         Claude Code resolves for a plugin agent"
    );
}
