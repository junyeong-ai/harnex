//! What `harnex guard deliver` puts on the PreToolUse channels.
//!
//! Every outcome exits 0, because delivery adds context and decides nothing:
//! a delivery is `hookSpecificOutput.additionalContext`, which the runtime
//! reads only on the event it names; a reason the operator can act on is a
//! `systemMessage` notice; anything else is silence. What is delivered when is
//! `harness-core`'s `tests/deliver.rs`.

use std::path::Path;
use std::process::{Command, Output, Stdio};

fn run(cwd: &Path, stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_harnex"))
        .args(["guard", "deliver"])
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run harnex");
    use std::io::Write;
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin.as_bytes())
        .expect("write the hook event");
    child.wait_with_output().expect("collect output")
}

/// A subagent's edit of a file one rule governs, in a repository with no
/// `harness.toml`, whose transcript records nothing yet.
fn edit_in(dir: &Path, agent_id: Option<&str>) -> String {
    let rule = "---\npaths:\n  - \"src/**\"\n---\n\n# Style\n\nThe style holds.\n";
    std::fs::create_dir_all(dir.join(".git")).expect("a repository");
    std::fs::create_dir_all(dir.join(".claude/rules")).expect("rules");
    std::fs::write(dir.join(".claude/rules/style.md"), rule).expect("rule");
    let mut event = serde_json::json!({
        "session_id": "s1",
        "transcript_path": dir.join("s1.jsonl"),
        "cwd": dir,
        "hook_event_name": "PreToolUse",
        "tool_name": "Write",
        "tool_input": {"file_path": dir.join("src/new.rs"), "content": ""},
    });
    if let Some(agent_id) = agent_id {
        let transcript = dir
            .join("s1/subagents")
            .join(format!("agent-{agent_id}.jsonl"));
        std::fs::create_dir_all(transcript.parent().expect("dir")).expect("subagents");
        std::fs::write(transcript, "").expect("transcript");
        event["agent_id"] = agent_id.into();
    }
    event.to_string()
}

#[test]
fn a_delivery_is_pre_tool_use_additional_context_and_exits_0() {
    let dir = tempfile::tempdir().expect("tempdir");
    let output = run(dir.path(), &edit_in(dir.path(), Some("a1")));
    assert_eq!(output.status.code(), Some(0));
    let body: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("one JSON object on stdout");
    assert_eq!(body["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    let context = body["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .expect("the delivered text");
    assert!(context.contains("The style holds."), "{context}");
    assert!(
        body.get("systemMessage").is_none(),
        "a delivery is the model's, not the operator's: {body}"
    );
}

#[test]
fn the_main_thread_gets_nothing_and_exits_0() {
    let dir = tempfile::tempdir().expect("tempdir");
    let output = run(dir.path(), &edit_in(dir.path(), None));
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
}

#[test]
fn an_event_it_cannot_read_is_a_notice_that_exits_0() {
    let dir = tempfile::tempdir().expect("tempdir");
    let output = run(dir.path(), "{not json");
    assert_eq!(output.status.code(), Some(0), "never a block");
    let body: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("one JSON object on stdout");
    assert!(
        body["systemMessage"]
            .as_str()
            .is_some_and(|m| m.starts_with("[instruction delivery skipped:")),
        "{body}"
    );
    assert_eq!(body["suppressOutput"], true);
}

/// The shell arm every scaffold ships asks this exact question before handing
/// an edit over, and stands down silently where it does not parse.
#[test]
fn the_question_the_shipped_arm_asks_first_parses() {
    let output = Command::new(env!("CARGO_BIN_EXE_harnex"))
        .args(["guard", "deliver", "--help"])
        .output()
        .expect("run the oracle");
    assert_eq!(
        output.status.code(),
        Some(0),
        "`harnex guard deliver --help` is the probe in \
         plugins/harnex/templates/common/deliver-instructions.sh"
    );
}

/// A delivery written to a stdout nobody reads any more has no channel left to
/// fail on, and an exit 2 there is a block. The reader is closed before the
/// event is sent, so the write fails every time.
#[test]
fn a_stdout_it_cannot_write_still_exits_0() {
    let dir = tempfile::tempdir().expect("tempdir");
    let event = edit_in(dir.path(), Some("a1"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_harnex"))
        .args(["guard", "deliver"])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("run harnex");
    drop(child.stdout.take());
    use std::io::Write;
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(event.as_bytes())
        .expect("write the hook event");
    assert_eq!(child.wait().expect("the hook ends").code(), Some(0));
}
