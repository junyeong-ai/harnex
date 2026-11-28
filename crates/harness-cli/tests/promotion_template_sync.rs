//! The promotion loop's two shipped ends meet at the released binary.
//!
//! A spec's wrapup EMITS an observation and the curate pass DRAINS it. Neither
//! half is code — one is a template a project fills in, the other a skill a
//! project runs — and nothing but this test holds either to the CLI surface
//! between them (constitution IX). Broken, the loop goes silent in both
//! directions: an emit whose flags no longer parse writes nothing, and a drain
//! written against a field the envelope stopped carrying reads the absence as
//! an answer.
//!
//! So the emit is not described here and then approximated — it is taken out
//! of the template, filled in, and run. A guard that checks tokens and then
//! executes its own correct copy of the command reports coverage it does not
//! have, which is the failure this repository refuses everywhere else.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const WRAPUP: &str = "templates/patterns/spec-workflow/specs/wrapup.md";
const CURATE: &str = "templates/common/skills/harness-curate/SKILL.md";
const SPEC_SKILL: &str = "templates/patterns/spec-workflow/skill/SKILL.md";
const SCAFFOLD_CONFIG: &str = "templates/common/harness.toml";

/// The `harnex lifecycle` verbs the wrapup instructs: the read that finds the
/// standing wording, and the emit.
const WRAPUP_VERBS: [&str; 2] = ["observations", "observe"];

/// The flags the emit owes, as a set: three distinct options, so a template
/// that repeats one or drops one fails on the set rather than on a count.
const EMIT_FLAGS: [&str; 3] = ["tag", "text", "source"];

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

/// The `harnex lifecycle <verb>` line the wrapup instructs, as an argv, with
/// each `<placeholder>` replaced by `fill`.
///
/// Splitting honours the double quotes the template needs around its text
/// argument; a shell would, and the instruction is written to be pasted into
/// one.
fn instructed(verb: &str, fill: &dyn Fn(&str) -> String) -> Vec<String> {
    let wrapup = template(WRAPUP);
    let lines: Vec<&str> = wrapup
        .lines()
        .map(str::trim)
        .filter(|line| {
            let mut words = line.split_whitespace();
            words.next() == Some("harnex")
                && words.next() == Some("lifecycle")
                && words.next() == Some(verb)
        })
        .collect();
    // Exactly one, so this guard cannot check the first and leave a second
    // unrun — the reader would follow either.
    assert_eq!(
        lines.len(),
        1,
        "wrapup.md must instruct `harnex lifecycle {verb}` as exactly one runnable \
         command line, and it carries {}",
        lines.len()
    );
    let line = lines[0];

    let mut argv = Vec::new();
    let mut token = String::new();
    let mut quoted = false;
    let mut started = false;
    for ch in line.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    argv.push(std::mem::take(&mut token));
                    started = false;
                }
            }
            c => {
                token.push(c);
                started = true;
            }
        }
    }
    if started {
        argv.push(token);
    }
    assert!(!quoted, "the emit line leaves a quote open: {line}");
    assert_eq!(
        argv.first().map(String::as_str),
        Some("harnex"),
        "the emit line must be the command itself"
    );

    argv.into_iter()
        .skip(1)
        .map(
            |arg| match arg.strip_prefix('<').and_then(|a| a.strip_suffix('>')) {
                Some(name) => fill(name),
                None => arg,
            },
        )
        .collect()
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
fn the_observation_the_wrapup_instructs_lands_where_the_curate_pass_reads_it() {
    let flags: BTreeSet<String> = instructed("observe", &|name| format!("<{name}>"))
        .iter()
        .filter_map(|a| a.strip_prefix("--").map(str::to_string))
        .collect();
    let owed: BTreeSet<String> = EMIT_FLAGS.iter().map(|f| (*f).to_string()).collect();
    assert_eq!(
        flags, owed,
        "the wrapup instructs flags {flags:?} and the emit owes {owed:?} — a \
         repeated or missing option writes every spec's harness proposals to nothing"
    );

    // The claim no token check can make: the instructed command, filled in and
    // run against the config the scaffold ships, moves the numbers the drain
    // reads.
    let project = scaffolded();
    let before = data(project.path(), &["lifecycle", "candidates"]);
    assert!(
        before["candidates"].as_array().is_some_and(Vec::is_empty),
        "the survey answers with the candidate list itself, and a fresh \
         scaffold's is empty: {before}"
    );
    assert_eq!(
        before["observations_read"], 0,
        "a fresh scaffold has observed nothing until a wrapup does"
    );
    let read = |topic: &str| {
        let argv = instructed("observations", &|name| match name {
            "topic" => topic.to_string(),
            other => {
                panic!("the read line carries a placeholder the wrapup does not fill: <{other}>")
            }
        });
        data(
            project.path(),
            &argv.iter().map(String::as_str).collect::<Vec<_>>(),
        )
    };
    let unwritten = read("naming");
    assert!(
        unwritten["tags"].as_array().is_some_and(Vec::is_empty),
        "before any wrapup, the topic has no standing wording to reuse: {unwritten}"
    );
    assert_eq!(unwritten["observations_read"], 0);

    let wording = "the same constraint, in the standing wording";
    for slug in ["spec-a", "spec-b"] {
        let argv = instructed("observe", &|name| match name {
            "slug" => slug.to_string(),
            "topic" => "naming".to_string(),
            _ => wording.to_string(),
        });
        let recorded = data(
            project.path(),
            &argv.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        // Each argument reached the field it names. A placeholder the command
        // drops or fills from the wrong slot still records something, and the
        // one that decides is `source`: the promotion bar is evidence across
        // independent contexts, so two specs filing under one source is one
        // session wearing the shape of two.
        assert_eq!(recorded["source"], slug, "the emit recorded: {recorded}");
        assert_eq!(recorded["tag"], "naming", "the emit recorded: {recorded}");
        assert_eq!(recorded["text"], wording, "the emit recorded: {recorded}");
    }

    let after = data(project.path(), &["lifecycle", "candidates"]);
    assert_eq!(
        after["observations_read"], 2,
        "the emit must land in the ledger the drain reads"
    );
    assert_eq!(
        after["groups_considered"], 1,
        "one wording is one group, however many specs saw it"
    );

    // And the read the wrapup puts before the emit answers with the wording
    // the next spec is told to reuse, credited to the specs that filed it —
    // and with nothing from another topic, however similar its name.
    let argv = instructed("observe", &|name| match name {
        "slug" => "spec-c".to_string(),
        "topic" => "naming-tests".to_string(),
        _ => "a wording under another topic".to_string(),
    });
    data(
        project.path(),
        &argv.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let standing = read("naming");
    assert_eq!(
        standing["tags"].as_array().map(Vec::len),
        Some(1),
        "one topic asked, one tag answered: {standing}"
    );
    let tag = &standing["tags"][0];
    assert_eq!(tag["tag"], "naming");
    assert_eq!(tag["groups"][0]["normalized_text"], wording);
    assert_eq!(tag["sources"], serde_json::json!(["spec-a", "spec-b"]));
    let partial = read("nam");
    assert!(
        partial["tags"].as_array().is_some_and(Vec::is_empty),
        "a topic is matched whole, never as a prefix of another: {partial}"
    );
    // The filter narrows the tags and nothing else: a read that answers with
    // no tag still says the ledger it read them from was written.
    assert_eq!(standing["observations_read"], 3);
    assert_eq!(partial["observations_read"], 3);
}

#[test]
fn the_spec_skill_may_run_every_command_its_wrapup_instructs() {
    // A skill's `allowed-tools` is the whole tool surface it runs under, so an
    // instruction naming a command the frontmatter does not grant is an
    // instruction that prompts or stops — which is how the emit half came to
    // never fire. Each verb is granted by name; this guard reads nothing into
    // how far one grant's prefix might reach.
    let skill = template(SPEC_SKILL);
    let allowed = skill
        .lines()
        .find_map(|l| l.strip_prefix("allowed-tools:"))
        .expect("the spec skill declares allowed-tools");
    for verb in WRAPUP_VERBS {
        let spelled = instructed(verb, &|name| format!("<{name}>"))
            .iter()
            .take_while(|arg| !arg.starts_with("--"))
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        let grant = format!("Bash(harnex {spelled} *)");
        assert!(
            allowed.contains(&grant),
            "the wrapup instructs `harnex {spelled}` and the spec skill grants {allowed:?} — \
             it must carry {grant}"
        );
    }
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
