use std::process::Command;

use harness_core::path_guard::write_atomic;

#[test]
fn context_resolves_from_nested_cwd_and_refuses_incomplete_scope() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for (path, text) in [
        (
            "harness.toml",
            format!("[meta]\nharnex_version = {:?}\n", env!("CARGO_PKG_VERSION")),
        ),
        ("CLAUDE.md", "root".into()),
        ("src/CLAUDE.md", "subtree".into()),
        (
            ".claude/rules/code.md",
            "---\npaths: ['src/**']\n---\ncode".into(),
        ),
    ] {
        write_atomic(&root.join(path), text.as_bytes()).unwrap();
    }
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_harnex"))
            .current_dir(root.join("src"))
            .args(args)
            .output()
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        (out.status.code(), json)
    };
    let (exit, json) = run(&["context", "resolve", "src/new.rs"]);
    assert_eq!(exit, Some(0));
    assert_eq!(json["data"]["targets"], serde_json::json!(["src/new.rs"]));
    assert_eq!(
        json["data"]["required_instructions"],
        serde_json::json!(["CLAUDE.md", ".claude/rules/code.md", "src/CLAUDE.md"])
    );
    let (exit, json) = run(&["context", "resolve"]);
    assert_eq!(exit, Some(0));
    assert_eq!(
        json["data"]["required_instructions"],
        serde_json::json!(["CLAUDE.md"])
    );
    let (exit, json) = run(&["context", "resolve", "../outside.rs"]);
    assert_eq!(exit, Some(2));
    assert_eq!(json["error"]["code"], "CONTEXT_TARGET_INVALID");
    assert_eq!(
        json["error"]["location"],
        serde_json::json!({"path": "../outside.rs"})
    );
    write_atomic(
        &root.join(".claude/rules/code.md"),
        b"---\npaths: ['[']\n---\n",
    )
    .unwrap();
    let (exit, json) = run(&["context", "resolve"]);
    assert_eq!(exit, Some(2));
    assert_eq!(json["ok"], false);
    assert!(json.get("data").is_none());
}

#[test]
fn context_counts_a_claude_file_above_the_repository_but_not_the_user_s_memory() {
    let temp = tempfile::tempdir().unwrap();
    let home = std::fs::canonicalize(temp.path()).unwrap();
    let config = format!("[meta]\nharnex_version = {:?}\n", env!("CARGO_PKG_VERSION"));
    for (path, text) in [
        ("repo/harness.toml", config.as_str()),
        ("repo/AGENTS.md", "agents\n"),
        (".claude/CLAUDE.md", "the user's memory\n"),
    ] {
        write_atomic(&home.join(path), text.as_bytes()).unwrap();
    }
    std::fs::create_dir(home.join("repo/.git")).unwrap();
    let required = || {
        let out = Command::new(env!("CARGO_BIN_EXE_harnex"))
            .current_dir(home.join("repo"))
            .env("HOME", &home)
            .args(["context", "resolve"])
            .output()
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        json["data"]["required_instructions"].clone()
    };
    assert_eq!(required(), serde_json::json!(["AGENTS.md"]));

    write_atomic(&home.join("CLAUDE.md"), b"above the repository\n").unwrap();
    assert_eq!(required(), serde_json::json!([]));
}

#[test]
fn context_answers_in_a_repository_without_harness_toml() {
    let temp = tempfile::tempdir().unwrap();
    let repo = std::fs::canonicalize(temp.path()).unwrap().join("repo");
    write_atomic(&repo.join("CLAUDE.md"), b"repo\n").unwrap();
    std::fs::create_dir(repo.join(".git")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_harnex"))
        .current_dir(&repo)
        .args(["context", "resolve", "src/new.rs"])
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{json}");
    assert_eq!(
        json["data"]["required_instructions"],
        serde_json::json!(["CLAUDE.md"])
    );
}

/// A host that loads no path-scoped rule prints what one file brings in, and
/// follows the pages to the end.
#[test]
fn context_read_prints_every_instruction_across_pages_the_host_does_not_cut() {
    let temp = tempfile::tempdir().unwrap();
    let repo = std::fs::canonicalize(temp.path()).unwrap().join("repo");
    let long: String = (0..2_000).map(|i| format!("Rule {i} holds.\n\n")).collect();
    for (path, text) in [
        ("CLAUDE.md", "held from launch\n".to_owned()),
        (
            ".claude/rules/code.md",
            format!("---\npaths: ['src/**']\n---\n\n{long}"),
        ),
        ("src/CLAUDE.md", "the last of them\n".into()),
    ] {
        write_atomic(&repo.join(path), text.as_bytes()).unwrap();
    }
    std::fs::create_dir(repo.join(".git")).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_harnex"))
            .current_dir(&repo)
            .args(["context", "read"])
            .args(args)
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap())
    };
    let envelope = |args: &[&str]| -> (Option<i32>, serde_json::Value) {
        let (exit, text) = run(args);
        (exit, serde_json::from_str(&text).unwrap())
    };

    let (exit, first) = envelope(&["src/new.rs"]);
    assert_eq!(exit, Some(0), "{first}");
    let pages = first["data"]["pages"].as_u64().unwrap();
    assert!(pages > 1);
    let mut all = String::new();
    for page in 1..=pages {
        let (exit, text) = run(&["--raw", "--page", &page.to_string(), "src/new.rs"]);
        assert_eq!(exit, Some(0));
        assert!(text.len() <= harness_core::context::text::PAGE_BYTES + 1);
        assert!(text.starts_with(&format!("harnex context read: page {page} of {pages}\n")));
        assert_eq!(text.contains(&format!("--page {}", page + 1)), page < pages);
        all.push_str(&text);
    }
    assert!((0..2_000).all(|i| all.matches(&format!("Rule {i} holds.")).count() == 1));
    assert!(all.contains("the last of them") && !all.contains("held from launch"));

    assert!(run(&["--raw"]).1.contains("held from launch"));
    let (exit, past) = envelope(&["--page", "99", "src/new.rs"]);
    assert_eq!(exit, Some(2));
    assert_eq!(past["error"]["code"], "CONTEXT_PAGE_MISSING");
}
