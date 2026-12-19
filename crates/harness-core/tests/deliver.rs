//! What `guard deliver` puts in front of a subagent opening a file.
//!
//! The fixture is the case delivery exists for: a subagent in an isolation
//! worktree, whose transcript holds what the runtime gave it at launch — the
//! main checkout's files, attached under the main checkout's paths — while the
//! rules covering the worktree file it opens never load.
//! A rule's text, not its path, says whether it entered, so the main
//! checkout's copy of a rule counts for the worktree's.

use std::path::{Path, PathBuf};

use harness_core::context::Project;
use harness_core::context::text::read;
use harness_core::guard::Delivery;
use harness_core::guard::deliver::deliver;
use harness_core::session::{EDIT_TOOLS, READ_TOOL, SHELL_TOOL};

const AGENT: &str = "a1b2";
const CLAUDE_MD: &str = "# Project\n\nThe project's own instructions.\n";
const STYLE: &str =
    "---\npaths:\n  - \"src/**\"\n---\n\n# Style\n\nEvery source file follows the style.\n";
const ERRORS: &str =
    "---\npaths:\n  - \"src/**/*.rs\"\n---\n\n# Errors\n\nEvery failure is a typed error.\n";
const DOCS: &str = "---\npaths:\n  - \"docs/**\"\n---\n\n# Docs\n\nNot about source.\n";

struct Fixture {
    _dir: tempfile::TempDir,
    main: PathBuf,
    worktree: PathBuf,
    /// The session's own transcript; the subagent's lies below it.
    session: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().canonicalize().expect("canonical tempdir");
        let main = root.join("repo");
        let worktree = main.join(".claude/worktrees/agent-a1b2");
        for checkout in [&main, &worktree] {
            put(checkout, "CLAUDE.md", CLAUDE_MD);
            put(checkout, ".claude/rules/style.md", STYLE);
            put(checkout, ".claude/rules/errors.md", ERRORS);
            put(checkout, ".claude/rules/docs.md", DOCS);
            put(checkout, "src/lib.rs", "pub fn f() {}\n");
        }
        std::fs::create_dir_all(main.join(".git")).expect("a repository");
        put(
            &worktree,
            ".git",
            "gitdir: ../../../.git/worktrees/agent-a1b2\n",
        );
        let session = root.join("projects/-repo/s1.jsonl");
        put(&root, "projects/-repo/s1.jsonl", "");
        Self {
            _dir: dir,
            main,
            worktree,
            session,
        }
    }

    fn subagent_transcript(&self) -> PathBuf {
        self.session
            .with_extension("")
            .join(format!("subagents/agent-{AGENT}.jsonl"))
    }

    /// The subagent's transcript, one record per line.
    fn transcript(&self, records: &[serde_json::Value]) {
        let lines: Vec<String> = records.iter().map(|r| r.to_string()).collect();
        let path = self.subagent_transcript();
        std::fs::create_dir_all(path.parent().expect("a directory")).expect("subagents dir");
        std::fs::write(path, lines.join("\n") + "\n").expect("write transcript");
    }

    /// The PreToolUse event for a `tool` call on `file` in the worktree.
    fn call(&self, tool: &str, file: &str, agent: Option<&str>, transcript: &Path) -> String {
        let input = match tool {
            SHELL_TOOL => serde_json::json!({"command": format!("cat {file}")}),
            _ => serde_json::json!({"file_path": self.worktree.join(file)}),
        };
        let mut event = serde_json::json!({
            "session_id": "s1",
            "transcript_path": transcript,
            "cwd": self.worktree,
            "hook_event_name": "PreToolUse",
            "tool_name": tool,
            "tool_input": input,
        });
        if let Some(agent) = agent {
            event["agent_id"] = agent.into();
            event["agent_type"] = "general-purpose".into();
        }
        event.to_string()
    }

    fn subagent_opens(&self, file: &str) -> Delivery {
        deliver(&self.call("Edit", file, Some(AGENT), &self.session))
    }

    /// What the subagent's call `id`, opening `src/lib.rs`, is given.
    fn call_opens(&self, id: &str) -> Delivery {
        let event = self.call("Read", "src/lib.rs", Some(AGENT), &self.session);
        let mut event: serde_json::Value = serde_json::from_str(&event).expect("an event");
        event["tool_use_id"] = id.into();
        deliver(&event.to_string())
    }
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("mkdir");
    std::fs::write(path, text).expect("write");
}

fn attachment(body: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "type": "attachment", "isSidechain": true, "agentId": AGENT,
        "uuid": "u", "timestamp": "2026-12-01T00:00:00Z", "sessionId": "s1",
        "attachment": body,
    })
}

/// What the runtime attaches up front: the main checkout's `CLAUDE.md`, its
/// trailing newline trimmed.
fn instructions(main: &Path) -> serde_json::Value {
    attachment(serde_json::json!({
        "type": "instructions",
        "files": [{"path": main.join("CLAUDE.md"), "type": "Project", "content": CLAUDE_MD.trim_end()}],
    }))
}

/// A rule as the runtime attaches it when work reaches its paths: the body
/// past its frontmatter.
fn nested_memory(path: &Path, text: &str) -> serde_json::Value {
    let body = text.split_once("---\n\n").map_or(text, |(_, body)| body);
    attachment(serde_json::json!({
        "type": "nested_memory", "path": path,
        "content": {"path": path, "type": "Project", "content": body},
    }))
}

fn read_call(path: &Path) -> serde_json::Value {
    serde_json::json!({
        "type": "assistant", "isSidechain": true, "agentId": AGENT,
        "uuid": "r", "timestamp": "2026-12-01T00:00:01Z", "sessionId": "s1",
        "message": {"id": "m", "content": [{"type": "tool_use", "id": "t", "name": "Read", "input": {"file_path": path}}]},
    })
}

/// What the runtime records of the call [`read_call`] made: the file's lines,
/// each numbered.
fn read_result(text: &str) -> serde_json::Value {
    let numbered: Vec<String> = text
        .lines()
        .enumerate()
        .map(|(at, line)| format!("{}\t{line}", at + 1))
        .collect();
    tool_result(numbered.join("\n").into())
}

fn tool_result(content: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "type": "user", "isSidechain": true, "agentId": AGENT,
        "uuid": "p", "timestamp": "2026-12-01T00:00:01Z", "sessionId": "s1",
        "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "t", "content": content},
        ]},
    })
}

/// What the runtime records of `call`, and of what its hook added where that
/// reached the window.
fn recorded(call: &str, added: Option<&Delivery>) -> Vec<serde_json::Value> {
    let added = added.map(|delivery| {
        attachment(serde_json::json!({
            "type": "hook_additional_context", "content": [delivered(delivery)],
            "hookName": "PreToolUse:Read", "hookEvent": "PreToolUse", "toolUseID": call,
        }))
    });
    let mut result = tool_result("read".into());
    result["message"]["content"][0]["tool_use_id"] = call.into();
    added.into_iter().chain([result]).collect()
}

/// A turn given to the subagent, as another agent's message arrives.
fn turn(text: &str) -> serde_json::Value {
    serde_json::json!({
        "type": "user", "isSidechain": true, "agentId": AGENT,
        "uuid": "q", "timestamp": "2026-12-01T00:00:01Z", "sessionId": "s1",
        "message": {"role": "user", "content": text},
    })
}

/// A message the subagent wrote.
fn answer(id: &str) -> serde_json::Value {
    serde_json::json!({
        "type": "assistant", "isSidechain": true, "agentId": AGENT,
        "uuid": id, "timestamp": "2026-12-01T00:00:01Z", "sessionId": "s1",
        "message": {"id": id, "content": [{"type": "text", "text": "On it."}]},
    })
}

fn compaction() -> serde_json::Value {
    serde_json::json!({
        "type": "system", "subtype": "compact_boundary", "isSidechain": true,
        "uuid": "c", "timestamp": "2026-12-01T00:00:02Z", "sessionId": "s1",
        "compactMetadata": {"trigger": "auto"},
    })
}

fn delivered(delivery: &Delivery) -> &str {
    match delivery {
        Delivery::Context(text) => text,
        other => panic!("expected a delivery, got {other:?}"),
    }
}

#[test]
fn deliver_gives_a_worktree_subagent_each_rule_that_did_not_load_for_it() {
    let fx = Fixture::new();
    fx.transcript(&[]);
    let delivery = fx.subagent_opens("src/lib.rs");
    let text = delivered(&delivery);
    for rule in ["style.md", "errors.md"] {
        let path = fx.worktree.join(".claude/rules").join(rule);
        assert!(
            text.contains(&format!("Contents of {}:", path.display())),
            "{rule} covers the file and never loaded: {text}"
        );
    }
    assert!(text.contains("Every failure is a typed error."), "{text}");
    assert!(
        !text.contains("Not about source."),
        "docs.md covers no file opened"
    );
    assert!(
        !text.contains("The project's own instructions."),
        "what a session holds from launch is the runtime's to give or withhold"
    );
}

/// The context reaches the model next to the call's result, so only a call
/// that opens the file before the edit carries it ahead of the edit.
#[test]
fn deliver_reaches_the_subagent_with_the_read_before_the_edit() {
    let fx = Fixture::new();
    fx.transcript(&[]);
    for tool in [READ_TOOL, SHELL_TOOL] {
        let on_read = deliver(&fx.call(tool, "src/lib.rs", Some(AGENT), &fx.session));
        assert!(delivered(&on_read).contains("Every failure is a typed error."));
    }
    assert_eq!(
        deliver(&fx.call("Grep", "src/lib.rs", Some(AGENT), &fx.session)),
        Delivery::Quiet,
        "a tool the runtime loads no rule on"
    );
}

/// The runtime attaches a nested `CLAUDE.md` with the files it imports, so a
/// delivery of the importer alone would hand over a line naming a file.
#[test]
fn deliver_carries_what_a_nested_memory_file_imports() {
    let fx = Fixture::new();
    fx.transcript(&[]);
    put(&fx.worktree, "src/CLAUDE.md", "# Source\n\n@terms.md\n");
    put(&fx.worktree, "src/terms.md", "A term means one thing.\n");
    let delivery = fx.subagent_opens("src/lib.rs");
    assert!(
        delivered(&delivery).contains("A term means one thing."),
        "{delivery:?}"
    );
}

/// The message names the command that prints what it left out, and the page
/// the subagent then prints is in its window as a tool result.
#[test]
fn deliver_counts_a_printed_page_as_entered() {
    let fx = Fixture::new();
    let project = Project::find(&fx.worktree).expect("the worktree is a project");
    let page = read(&project, &["src/lib.rs".into()], 1).expect("a page");
    for content in [
        serde_json::json!(page.text),
        serde_json::json!([{"type": "text", "text": page.text}]),
    ] {
        fx.transcript(&[tool_result(content)]);
        assert_eq!(fx.subagent_opens("src/lib.rs"), Delivery::Quiet);
    }
    let cut = page.text.replace("Every failure is a typed error.", "");
    fx.transcript(&[tool_result(serde_json::json!(cut))]);
    let delivery = fx.subagent_opens("src/lib.rs");
    let text = delivered(&delivery);
    assert!(
        text.contains("Every failure is a typed error.") && !text.contains("follows the style"),
        "a page the host cut holds only what is left of it: {text}"
    );
}

#[test]
fn deliver_adds_nothing_where_the_runtime_attached_every_governing_rule() {
    let fx = Fixture::new();
    let rules = fx.main.join(".claude/rules");
    fx.transcript(&[
        instructions(&fx.main),
        nested_memory(&rules.join("style.md"), STYLE),
        nested_memory(&rules.join("errors.md"), ERRORS),
    ]);
    assert_eq!(fx.subagent_opens("src/lib.rs"), Delivery::Quiet);
}

/// What an earlier delivery put in the window is recorded as hook context.
#[test]
fn deliver_counts_an_earlier_delivery_as_entered() {
    let fx = Fixture::new();
    let Delivery::Context(first) = ({
        fx.transcript(&[instructions(&fx.main)]);
        fx.subagent_opens("src/lib.rs")
    }) else {
        panic!("the first call delivers");
    };
    fx.transcript(&[
        instructions(&fx.main),
        attachment(serde_json::json!({
            "type": "hook_additional_context", "content": [first],
            "hookName": "PreToolUse:Edit", "hookEvent": "PreToolUse", "toolUseID": "t0",
        })),
    ]);
    assert_eq!(fx.subagent_opens("src/lib.rs"), Delivery::Quiet);
}

/// The runtime runs the hooks of one message's calls at once and records what
/// they added with the calls' results, so none finds another's delivery in the
/// transcript. A delivery whose call came back without it was dropped.
#[test]
fn deliver_carries_each_part_once_across_the_calls_of_one_message() {
    let fx = Fixture::new();
    let long = |n: usize| {
        let body: String = (0..120)
            .map(|i| format!("Rule {n} says {i}.\n\n"))
            .collect();
        format!("---\npaths:\n  - \"src/**\"\n---\n\n{body}")
    };
    for n in 0..20 {
        put(
            &fx.worktree,
            &format!(".claude/rules/long-{n}.md"),
            &long(n),
        );
    }
    let said = |delivery: &Delivery| -> Vec<String> {
        let lines = delivered(delivery).lines();
        let rules = lines.filter(|line| line.starts_with("Rule "));
        rules.map(str::to_owned).collect()
    };
    fx.transcript(&[]);
    let calls = ["t1", "t2", "t3"];
    let deliveries: Vec<Delivery> = std::thread::scope(|scope| {
        let hooks = calls.map(|call| scope.spawn(|| fx.call_opens(call)));
        hooks.map(|hook| hook.join().expect("delivered")).into()
    });
    let together = |dropped: Option<&str>| -> Vec<serde_json::Value> {
        let calls = calls.iter().zip(&deliveries);
        calls
            .flat_map(|(call, delivery)| {
                recorded(call, (dropped != Some(call)).then_some(delivery))
            })
            .collect()
    };
    fx.transcript(&together(Some("t2")));
    assert_eq!(said(&fx.call_opens("t4")), said(&deliveries[1]));

    let mut window = together(None);
    window.extend(recorded("t4", None));
    let mut lines: Vec<String> = deliveries.iter().flat_map(&said).collect();
    for call in (5..).map(|n| format!("t{n}")) {
        fx.transcript(&window);
        let delivery = fx.call_opens(&call);
        if delivery == Delivery::Quiet {
            break;
        }
        lines.extend(said(&delivery));
        window.extend(recorded(&call, Some(&delivery)));
    }
    let carried = lines.len();
    lines.sort();
    lines.dedup();
    assert_eq!((lines.len(), carried), (2_400, 2_400));
}

/// A call that was stopped never gets a result. Waiting for one would withhold
/// its rules from the subagent for as long as it lives.
#[test]
fn deliver_gives_again_what_a_stopped_call_was_to_carry() {
    let began = turn("Fix the parser.");
    for (after, went_on) in [
        (vec![answer("m1"), turn("Go on.")], "a turn"),
        (vec![answer("m1"), compaction()], "a compaction"),
        (vec![answer("m1"), answer("m2")], "another message"),
    ] {
        let fx = Fixture::new();
        fx.transcript(std::slice::from_ref(&began));
        let first = fx.call_opens("t1");
        assert!(delivered(&first).contains("Every failure is a typed error."));
        fx.transcript(&[began.clone(), answer("m1")]);
        assert_eq!(fx.call_opens("t2"), Delivery::Quiet, "t1 is running");
        let mut window = [vec![began.clone()], after].concat();
        fx.transcript(&window);
        assert_eq!(fx.call_opens("t3"), first, "{went_on}");
        window.extend(recorded("t3", Some(&first)));
        fx.transcript(&window);
        assert_eq!(fx.call_opens("t4"), Delivery::Quiet, "t3 returned");
    }
}

/// A rule the subagent read itself is in the window as far as the result
/// carried its current text, and not for having been asked for.
#[test]
fn deliver_counts_a_rule_read_by_the_text_that_came_back() {
    let fx = Fixture::new();
    let style = nested_memory(&fx.main.join(".claude/rules/style.md"), STYLE);
    let call = read_call(&fx.worktree.join(".claude/rules/errors.md"));
    fx.transcript(&[style.clone(), call.clone(), read_result(ERRORS)]);
    assert_eq!(fx.subagent_opens("src/lib.rs"), Delivery::Quiet);

    let refused = tool_result("Permission to use Read has been denied.".into());
    let in_part = ERRORS.lines().take(4).collect::<Vec<_>>().join("\n");
    let since_changed = ERRORS.replace("a typed error", "a string");
    for (came_back, why) in [
        (None, "no result yet"),
        (Some(refused), "refused"),
        (Some(read_result(&in_part)), "read in part"),
        (Some(read_result(&since_changed)), "changed since"),
    ] {
        let mut records = vec![style.clone(), call.clone()];
        records.extend(came_back);
        fx.transcript(&records);
        assert!(
            delivered(&fx.subagent_opens("src/lib.rs")).contains("Every failure is a typed error."),
            "{why}"
        );
    }
}

#[test]
fn deliver_starts_over_after_a_compaction() {
    let fx = Fixture::new();
    let rules = fx.main.join(".claude/rules");
    fx.transcript(&[
        instructions(&fx.main),
        nested_memory(&rules.join("style.md"), STYLE),
        nested_memory(&rules.join("errors.md"), ERRORS),
        compaction(),
    ]);
    let delivery = fx.subagent_opens("src/lib.rs");
    let text = delivered(&delivery);
    for rule in [".claude/rules/style.md", ".claude/rules/errors.md"] {
        assert!(
            text.contains(&fx.worktree.join(rule).display().to_string()),
            "{rule} left the window with the compaction: {text}"
        );
    }
}

/// The hooks page does not say whether `transcript_path` inside a subagent is
/// the session's file or the subagent's, so both lead to the same window.
#[test]
fn deliver_reads_the_subagent_s_window_from_either_transcript_path() {
    let fx = Fixture::new();
    let rules = fx.main.join(".claude/rules");
    fx.transcript(&[
        instructions(&fx.main),
        nested_memory(&rules.join("style.md"), STYLE),
        nested_memory(&rules.join("errors.md"), ERRORS),
    ]);
    for transcript in [fx.session.clone(), fx.subagent_transcript()] {
        assert_eq!(
            deliver(&fx.call("Read", "src/lib.rs", Some(AGENT), &transcript)),
            Delivery::Quiet,
            "from {}",
            transcript.display()
        );
    }
}

#[test]
fn deliver_leaves_the_main_thread_to_the_runtime() {
    let fx = Fixture::new();
    fx.transcript(&[]);
    assert_eq!(
        deliver(&fx.call("Read", "src/lib.rs", None, &fx.session)),
        Delivery::Quiet
    );
}

/// A duplicate costs characters and a miss costs the rule, so a window it
/// cannot read is one that holds nothing — and the delivery says why it is
/// whole.
#[test]
fn deliver_gives_everything_when_the_transcript_cannot_be_read() {
    let fx = Fixture::new();
    let delivery = deliver(&fx.call("Read", "src/lib.rs", Some("other"), &fx.session));
    let text = delivered(&delivery);
    assert!(text.contains("could not be read"), "{text}");
    assert!(
        text.contains("Every source file follows the style."),
        "{text}"
    );

    fx.transcript(&[]);
    std::fs::write(fx.subagent_transcript(), [0xED, 0x95]).expect("half a character");
    for call in ["t1", "t2"] {
        let delivery = fx.call_opens(call);
        let text = delivered(&delivery);
        assert!(text.contains("could not be read"), "{text}");
    }
}

#[test]
fn deliver_fails_open_and_reports_only_what_the_operator_can_act_on() {
    let fx = Fixture::new();
    fx.transcript(&[]);
    assert!(
        matches!(deliver("{not json"), Delivery::Skip { .. }),
        "a runtime and a binary that disagree on the event are the operator's to settle"
    );
    let outside = tempfile::tempdir().expect("tempdir");
    let mut event: serde_json::Value =
        serde_json::from_str(&fx.call("Read", "src/lib.rs", Some(AGENT), &fx.session)).unwrap();
    put(outside.path(), "notes.md", "Notes.\n");
    let notes = outside.path().join("notes.md").display().to_string();
    event["tool_input"]["file_path"] = notes.clone().into();
    assert_eq!(
        deliver(&event.to_string()),
        Delivery::Quiet,
        "no repository holds the file, so no repository instruction governs it"
    );
    let beside = format!("{notes} src/lib.rs");
    let delivery = deliver(&fx.call(SHELL_TOOL, &beside, Some(AGENT), &fx.session));
    assert!(delivered(&delivery).contains("Every failure is a typed error."));
    put(&fx.worktree, "harness.toml", "[meta]\nnot_a_key = 1\n");
    let Delivery::Skip { reason } = fx.subagent_opens("src/lib.rs") else {
        panic!("a harness.toml that does not load is the operator's to fix");
    };
    assert!(reason.contains("harness.toml"), "{reason}");
}

/// The shipped entry fronts exactly the tools delivery acts on: a tool the
/// matcher leaves out opens its file undelivered, and one delivery does not
/// act on spawns a hook for nothing.
#[test]
fn deliver_is_wired_for_exactly_the_tools_it_acts_on() {
    let hooks: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../plugins/harnex/templates/common/hooks.json"),
        )
        .expect("read hooks.json"),
    )
    .expect("hooks.json parses");
    let matchers: Vec<&str> = hooks["PreToolUse"]
        .as_array()
        .expect("PreToolUse entries")
        .iter()
        .filter(|entry| {
            entry["hooks"].as_array().is_some_and(|h| {
                h.iter().any(|h| {
                    h["command"]
                        .as_str()
                        .is_some_and(|c| c.ends_with("/deliver-instructions.sh"))
                })
            })
        })
        .filter_map(|entry| entry["matcher"].as_str())
        .collect();
    let acted_on = format!("{SHELL_TOOL}|{READ_TOOL}|{}", EDIT_TOOLS.join("|"));
    assert_eq!(matchers, [acted_on]);
}
