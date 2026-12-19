//! Integration tests for validate.

use harness_core::config::{
    AgentsPolicy, OutputStylesPolicy, RoutinesPolicy, RulesPolicy, SkillsPolicy,
};
use harness_core::envelope::Severity;
use harness_core::validate::{
    AgentValidator, OutputStyleValidator, RoutineValidator, RuleValidator, SettingsScope,
    SettingsValidator, SkillScope, SkillValidator, agents,
};
use std::path::Path;
use tempfile::TempDir;

#[test]
fn rule_validator_flags_missing_paths_frontmatter() {
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 200,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec!["constitution".into()],
    };
    let v = RuleValidator::new(&policy);
    let md = "# Body without frontmatter\n";
    let findings = v.validate_text(md, Path::new("my-rule.md"));
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "rule-missing-paths-frontmatter")
    );
}

#[test]
fn rule_validator_accepts_constitution_without_paths() {
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 200,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec!["constitution".into()],
    };
    let v = RuleValidator::new(&policy);
    let md = "# I. Some article\n\nText.";
    let findings = v.validate_text(md, Path::new("constitution.md"));
    assert!(findings.is_empty(), "unexpected: {findings:?}");
}

fn long_body(lines: usize) -> String {
    (1..=lines)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn rule_validator_flags_overlong_always_loaded_rule() {
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 5,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec!["constitution".into()],
    };
    let v = RuleValidator::new(&policy);
    let findings = v.validate_text(&long_body(10), Path::new("constitution.md"));
    let finding = findings
        .iter()
        .find(|f| f.slug == "rule-too-long")
        .unwrap_or_else(|| panic!("expected rule-too-long: {findings:?}"));
    assert_eq!(finding.severity, Severity::Major);
}

#[test]
fn rule_validator_accepts_long_path_scoped_rule_by_default() {
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 5,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec![],
    };
    let v = RuleValidator::new(&policy);
    let md = format!("---\npaths: [\"x\"]\n---\n{}", long_body(10));
    let findings = v.validate_text(&md, Path::new("rule.md"));
    assert!(
        findings.is_empty(),
        "a path-scoped rule loads only on its own paths and is unbounded by default: {findings:?}"
    );
}

#[test]
fn rule_validator_flags_overlong_path_scoped_rule_when_opted_in() {
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 200,
        max_scoped_lines: Some(5),
        max_first_read_chars: None,
        always_loaded_slugs: vec![],
    };
    let v = RuleValidator::new(&policy);
    let md = format!("---\npaths: [\"x\"]\n---\n{}", long_body(10));
    let findings = v.validate_text(&md, Path::new("rule.md"));
    let finding = findings
        .iter()
        .find(|f| f.slug == "rule-too-long")
        .unwrap_or_else(|| panic!("expected rule-too-long: {findings:?}"));
    assert_eq!(finding.severity, Severity::Minor);
}

#[test]
fn a_rule_loaded_on_demand_is_counted_whole_as_wc_counts_it() {
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 200,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec!["always".into()],
    };
    let v = RuleValidator::new(&policy);
    let cut = |frontmatter: &str, body: String, path: &str| -> Vec<Severity> {
        v.validate_text(&format!("{frontmatter}{body}\n"), Path::new(path))
            .into_iter()
            .filter(|f| f.slug == "rule-cut-when-loaded")
            .map(|f| f.severity)
            .collect()
    };
    let scoped = "---\npaths: [\"x\"]\n---\n";
    // A body that makes the whole file `whole` characters, its frontmatter and
    // closing line break included.
    let body = |whole: usize| "a".repeat(whole - scoped.chars().count() - 1);
    assert!(cut(scoped, body(40_000), "rule.md").is_empty());
    assert_eq!(cut(scoped, body(40_001), "rule.md"), [Severity::Minor]);
    // A character beyond the BMP is one, as `wc -m` counts it.
    let emoji = format!("{}\u{1F600}", body(39_999));
    assert!(cut(scoped, emoji, "rule.md").is_empty());
    // A comment is part of the file.
    let commented = format!("<!-- {} -->{}", "c".repeat(10_000), body(30_000));
    assert_eq!(cut(scoped, commented, "rule.md"), [Severity::Minor]);
    // A rule loaded at launch is not cut.
    assert!(cut("", "a".repeat(40_001), "always.md").is_empty());
}

#[test]
fn skill_validator_flags_missing_frontmatter() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "# No frontmatter SKILL\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "skill-missing-frontmatter")
    );
}

#[test]
fn skill_validator_flags_bad_name_shape() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: bad\u{200b}name\ndescription: short\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("bad_name/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(findings.iter().any(|f| f.slug == "skill-name-shape"));
}

#[test]
fn skill_validator_accepts_declared_names_independently_of_the_directory() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let path = Path::new(".claude/skills/deploy-staging/SKILL.md");
    for name in [
        "deploy",
        "Bad_Name",
        "review.v2",
        "코드 검토",
        "plugin:review",
        "👩‍💻-review",
        "❤️-review",
    ] {
        let md = format!("---\nname: {name}\ndescription: short\n---\nBody\n");
        let findings = v.validate_text(&md, path);
        assert!(findings.is_empty(), "{name}: {findings:?}");
    }
}

#[test]
fn skill_validator_rejects_names_the_runtime_cannot_display() {
    let policy: SkillsPolicy = toml::from_str("").unwrap();
    let v = SkillValidator::new(&policy);
    for name in [
        "",
        " x",
        "x ",
        "x  y",
        "x\u{a0}y",
        "x\u{200b}y",
        "x\u{202e}y",
        "<x>",
        "x\u{e000}",
        "x\u{2800}",
        "x\u{fffc}",
    ] {
        let md = format!("---\nname: '{name}'\n---\nBody\n");
        let findings = v.validate_text(&md, Path::new(".claude/skills/review/SKILL.md"));
        assert!(
            findings.iter().any(|f| f.slug == "skill-name-shape"),
            "{name:?}: {findings:?}"
        );
    }
    for (name, valid) in [
        ("x".repeat(256), true),
        ("😀".repeat(128), true),
        ("x".repeat(257), false),
        ("😀".repeat(129), false),
    ] {
        let md = format!("---\nname: '{name}'\n---\nBody\n");
        let findings = v.validate_text(&md, Path::new(".claude/skills/review/SKILL.md"));
        assert_eq!(findings.is_empty(), valid, "{name:?}: {findings:?}");
    }
    assert!(
        v.validate_text(
            "---\n{}\n---\nBody\n",
            Path::new(".claude/skills/review/SKILL.md")
        )
        .is_empty()
    );
}

#[test]
fn skill_validator_distinguishes_directory_identity_from_plugin_sanitization() {
    let policy: SkillsPolicy = toml::from_str("").unwrap();
    for scope in SkillScope::ALL {
        let validator = SkillValidator::new(&policy).with_scope(*scope);
        for (directory, alias, valid) in [
            ("bad\u{200b}name", "review", *scope == SkillScope::Plugin),
            ("review", "bad\u{200b}name", false),
            ("review", "👩‍💻-review", true),
        ] {
            let path = Path::new(directory).join("SKILL.md");
            let text = format!("---\nname: {alias}\n---\nBody\n");
            let findings = validator.validate_text(&text, &path);
            assert_eq!(
                findings.is_empty(),
                valid,
                "{scope:?} {directory:?} {alias:?}: {findings:?}"
            );
        }
    }
}

#[test]
fn skill_validator_flags_description_over_budget() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 50,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let long = "x".repeat(100);
    let md = format!("---\nname: my-skill\ndescription: {long}\n---\nBody\n");
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(&md, &path);
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "skill-description-over-budget")
    );
}

#[test]
fn a_skill_description_is_measured_as_the_characters_the_listing_shows() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 50,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let over_budget = |md: String| {
        v.validate_text(&md, &path)
            .iter()
            .any(|f| f.slug == "skill-description-over-budget")
    };
    let over = |description: &str, when: &str| {
        over_budget(format!(
            "---\nname: my-skill\ndescription: {description}\nwhen_to_use: \"{when}\"\n---\nBody\n"
        ))
    };
    let undescribed = |heading: &str, when: &str| {
        over_budget(format!(
            "---\nname: my-skill\nwhen_to_use: \"{when}\"\n---\n# {heading}\n"
        ))
    };
    assert!(!over(&"한".repeat(50), ""), "fifty characters fit");
    assert!(
        over(&"x".repeat(40), &"y".repeat(8)),
        "the ` - ` is listed too"
    );
    assert!(!over(&"x".repeat(40), &"y".repeat(7)));
    assert!(!over(&"😀".repeat(25), ""), "an emoji is two code units");
    assert!(over(&"😀".repeat(26), ""));
    let padded = format!("\"{}{}{}\"", " ".repeat(5), "x".repeat(50), " ".repeat(5));
    assert!(!over(&padded, ""), "the listing trims");
    assert!(
        undescribed(&"h".repeat(49), ""),
        "without a description the body's whole first line is listed"
    );
    assert!(!undescribed(&"h".repeat(48), ""));
    assert!(undescribed(&"h".repeat(6), &"w".repeat(40)));
    assert!(!undescribed(&"h".repeat(5), &"w".repeat(40)));
    assert!(
        over(&format!("{}<>", "x".repeat(43)), ""),
        "`<` and `>` count as the listing shows them"
    );
    assert!(!over(&format!("{}<", "x".repeat(46)), ""));
}

#[test]
fn skill_validator_silent_on_side_effect_verbs_by_default() {
    // The heuristic is opt-in. With `flag_side_effect_verbs: false` (default),
    // a description full of side-effect verbs produces no finding — matching
    // prose to intent is the kind of advisory check the keep-soften-cut policy
    // pushes to opt-in advisory.
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md =
        "---\nname: deploy-app\ndescription: Deploy the application to production\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("deploy-app/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        !findings
            .iter()
            .any(|f| f.slug == "skill-side-effect-no-disable"),
        "default-off must not flag side-effect verbs: {findings:?}"
    );
}

#[test]
fn skill_validator_recommends_disable_for_side_effect_verbs_when_opted_in() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: true,
    };
    let v = SkillValidator::new(&policy);
    let md =
        "---\nname: deploy-app\ndescription: Deploy the application to production\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("deploy-app/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "skill-side-effect-no-disable"
                && matches!(f.severity, Severity::Minor))
    );
}

#[test]
fn skill_validator_accepts_disable_on_side_effect_when_opted_in() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: true,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: deploy-app\ndescription: Deploy the application\ndisable-model-invocation: true\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("deploy-app/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        !findings
            .iter()
            .any(|f| f.slug == "skill-side-effect-no-disable")
    );
}

#[test]
fn skill_validator_ignores_substring_matches_when_opted_in() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: true,
    };
    let v = SkillValidator::new(&policy);
    for word in &[
        "committee",
        "sender",
        "publisher",
        "released",
        "deployed",
        "deleted",
        "submitted",
    ] {
        let md = format!("---\nname: my-skill\ndescription: The {word} handles data\n---\nBody\n");
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("my-skill/SKILL.md");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let findings = v.validate_text(&md, &path);
        assert!(
            !findings
                .iter()
                .any(|f| f.slug == "skill-side-effect-no-disable"),
            "'{word}' should not trigger side-effect warning"
        );
    }
}

#[test]
fn settings_validator_flags_unknown_hook_event() {
    let v = SettingsValidator::new();
    let json = r#"{
        "hooks": {
            "InstructionsLoaded": [],
            "MadeUpEvent": []
        }
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    let unknowns: Vec<_> = findings
        .iter()
        .filter(|f| f.slug == "settings-unknown-hook-event")
        .collect();
    assert_eq!(unknowns.len(), 1);
    assert!(unknowns[0].message.contains("MadeUpEvent"));
}

#[test]
fn settings_validator_accepts_a_pre_skill_shell_command_hook() {
    // The hooks page's event that runs before a skill's injected command; its
    // matcher filters the tool that runs it.
    let v = SettingsValidator::new();
    let json = r#"{
        "hooks": {
            "PreSkillShellCommand": [
                {
                    "matcher": "Bash|PowerShell",
                    "hooks": [{"type": "command", "command": "./block.sh", "onFailure": "block"}]
                }
            ]
        }
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    assert!(
        findings
            .iter()
            .all(|f| f.slug != "settings-unknown-hook-event"),
        "{findings:?}"
    );
}

#[test]
fn settings_validator_flags_a_session_start_source_that_starts_no_session() {
    let v = SettingsValidator::new();
    let json = r#"{
        "hooks": {
            "SessionStart": [
                {"matcher": "startup|resume|clear|compact|fork"},
                {"matcher": "startup|resumed"}
            ]
        }
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    let unknowns: Vec<_> = findings
        .iter()
        .filter(|f| f.slug == "settings-unknown-session-start-source")
        .collect();
    assert_eq!(unknowns.len(), 1);
    assert!(unknowns[0].message.contains("resumed"));
}

#[test]
fn settings_validator_flags_a_dead_literal_session_start_matcher() {
    // The matcher splits on `|` and `,` and trims each token, so a dead
    // alternative is one that survives that as a whole token equalling no
    // source: an interior space or hyphen glues two sources into one dead
    // literal, and a typo is a dead literal outright.
    let v = SettingsValidator::new();
    for (matcher, dead) in [
        ("startup resume", "startup resume"),
        ("startup-resume", "startup-resume"),
        ("sesion_start", "sesion_start"),
        ("startup, resumed", "resumed"),
    ] {
        let json = format!(r#"{{"hooks": {{"SessionStart": [{{"matcher": "{matcher}"}}]}}}}"#);
        let findings = v.validate_text(
            &json,
            Path::new(".claude/settings.json"),
            SettingsScope::Project,
        );
        let unknowns: Vec<_> = findings
            .iter()
            .filter(|f| f.slug == "settings-unknown-session-start-source")
            .collect();
        assert!(
            unknowns.iter().any(|f| f.message.contains(dead)),
            "matcher '{matcher}' fires for no session and went unreported: {findings:?}"
        );
    }
}

#[test]
fn settings_validator_accepts_the_separator_spellings_the_matcher_splits() {
    // The hooks page: "list of exact strings separated by `|` or `,` with
    // optional surrounding whitespace", and an empty alternative equals
    // nothing — so every spelling here
    // fires for real sources and a finding against one is a false positive.
    let v = SettingsValidator::new();
    for matcher in [
        "startup,resume",
        "startup, resume",
        "startup | resume",
        "|startup",
    ] {
        let json = format!(r#"{{"hooks": {{"SessionStart": [{{"matcher": "{matcher}"}}]}}}}"#);
        let findings = v.validate_text(
            &json,
            Path::new(".claude/settings.json"),
            SettingsScope::Project,
        );
        assert!(
            !findings
                .iter()
                .any(|f| f.slug == "settings-unknown-session-start-source"),
            "matcher '{matcher}' fires for real sources and was flagged: {findings:?}"
        );
    }
}

#[test]
fn settings_validator_leaves_a_regex_session_start_matcher_alone() {
    // A matcher is a JS regex, so an alternative carrying a metacharacter
    // matches sources no closed set can enumerate. Testing membership on one
    // would flag a working configuration — the cost of a blocking-gate false
    // positive is operator distrust, which is why the check judges plain words
    // only. A matcher-less entry (every source) is likewise not a claim about
    // any source.
    let v = SettingsValidator::new();
    for json in [
        r#"{"hooks": {"SessionStart": [{"matcher": ".*"}]}}"#,
        r#"{"hooks": {"SessionStart": [{"matcher": "st.*|resume"}]}}"#,
        r#"{"hooks": {"SessionStart": [{"matcher": "compact$"}]}}"#,
        r#"{"hooks": {"SessionStart": [{"hooks": []}]}}"#,
        // `*`, `""` and an absent matcher are the spec's three spellings of
        // "every source". An empty alternative widens the matcher, so it can
        // never be the dead branch this check names.
        r#"{"hooks": {"SessionStart": [{"matcher": ""}]}}"#,
        r#"{"hooks": {"SessionStart": [{"matcher": "startup|resume|"}]}}"#,
    ] {
        let findings = v.validate_text(
            json,
            Path::new(".claude/settings.json"),
            SettingsScope::Project,
        );
        assert!(
            !findings
                .iter()
                .any(|f| f.slug == "settings-unknown-session-start-source"),
            "regex or matcher-less SessionStart entry was flagged: {json}"
        );
    }
}

#[test]
fn settings_validator_warns_on_empty_deny() {
    let v = SettingsValidator::new();
    let json = r#"{"permissions": {"allow": ["Bash(ls *)"]}}"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    assert!(findings.iter().any(|f| f.slug == "settings-no-deny-rules"));
}

#[test]
fn settings_validator_accepts_well_formed() {
    let v = SettingsValidator::new();
    let json = r#"{
        "hooks": {"SessionStart": [], "Stop": [], "PreCompact": []},
        "permissions": {"allow": [], "deny": ["Bash(sudo *)"]}
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    assert!(findings.is_empty(), "unexpected: {findings:?}");
}

// ---------- Skill frontmatter expansion (Part 1) ----------

#[test]
fn skill_validator_flags_invalid_context_value() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\ncontext: inline\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "skill-context-invalid" && matches!(f.severity, Severity::Major)),
        "expected skill-context-invalid finding: {findings:?}"
    );
}

#[test]
fn skill_validator_accepts_valid_context_fork() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\ncontext: fork\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        !findings.iter().any(|f| f.slug == "skill-context-invalid"),
        "context: fork should be accepted: {findings:?}"
    );
}

#[test]
fn skill_validator_flags_invalid_effort_value() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\neffort: ultra\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "skill-effort-invalid" && matches!(f.severity, Severity::Major)),
        "expected skill-effort-invalid finding: {findings:?}"
    );
}

#[test]
fn skill_validator_accepts_valid_effort_levels() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    for level in &["low", "medium", "high", "xhigh", "max"] {
        let md = format!("---\nname: my-skill\ndescription: a skill\neffort: {level}\n---\nBody\n");
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("my-skill/SKILL.md");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let findings = v.validate_text(&md, &path);
        assert!(
            !findings.iter().any(|f| f.slug == "skill-effort-invalid"),
            "effort: {level} should be accepted: {findings:?}"
        );
    }
}

#[test]
fn skill_validator_accepts_string_and_array_allowed_tools() {
    // The spec accepts allowed-tools as a space-separated STRING or a YAML
    // list — neither form is a finding.
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for at in ["Bash(gh *) Read", "[Bash, Read, Edit]"] {
        let md =
            format!("---\nname: my-skill\ndescription: a skill\nallowed-tools: {at}\n---\nBody\n");
        let findings = v.validate_text(&md, &path);
        assert!(
            !findings
                .iter()
                .any(|f| f.slug == "skill-allowed-tools-invalid"),
            "allowed-tools {at:?} is valid, should not be flagged: {findings:?}"
        );
    }
}

#[test]
fn skill_validator_flags_non_string_non_array_allowed_tools() {
    // A scalar that is neither a string nor a list (here a number) is invalid.
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\nallowed-tools: 42\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "skill-allowed-tools-invalid"
                && matches!(f.severity, Severity::Major)),
        "expected skill-allowed-tools-invalid for a numeric value: {findings:?}"
    );
}

#[test]
fn skill_validator_accepts_string_and_array_disallowed_tools() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for dt in ["Agent WebSearch", "[Agent, WebSearch]"] {
        let md = format!(
            "---\nname: my-skill\ndescription: a skill\ndisallowed-tools: {dt}\n---\nBody\n"
        );
        let findings = v.validate_text(&md, &path);
        assert!(
            !findings
                .iter()
                .any(|f| f.slug == "skill-disallowed-tools-invalid"),
            "disallowed-tools {dt:?} is valid, should not be flagged: {findings:?}"
        );
    }
}

#[test]
fn skill_validator_flags_non_string_non_array_disallowed_tools() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\ndisallowed-tools: 42\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "skill-disallowed-tools-invalid"
                && matches!(f.severity, Severity::Major)),
        "expected skill-disallowed-tools-invalid for a numeric value: {findings:?}"
    );
}

/// The runtime reads a skill flag spelled `yes`, `on` or `1` as set; a
/// validator that wanted a YAML boolean refused a skill that loads as written.
#[test]
fn skill_validator_accepts_every_flag_spelling_the_runtime_reads() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: true,
        flag_side_effect_verbs: true,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: deploy-app\ndescription: Deploy the application\n\
              disable-model-invocation: yes\nuser-invocable: Off\ncontext: fork\nbackground: 0\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("deploy-app/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(findings.is_empty(), "unexpected: {findings:?}");
}

#[test]
fn skill_validator_flags_a_flag_the_runtime_reads_as_neither() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md =
        "---\nname: my-skill\ndescription: a skill\ndisable-model-invocation: maybe\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let slugs: Vec<String> = v
        .validate_text(md, &path)
        .into_iter()
        .map(|f| f.slug)
        .collect();
    assert_eq!(slugs, ["skill-disable-model-invocation-invalid"]);
}

#[test]
fn skill_validator_flags_invalid_user_invocable() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\nuser-invocable: yes-please\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "skill-user-invocable-invalid"),
        "expected skill-user-invocable-invalid: {findings:?}"
    );
}

#[test]
fn skill_validator_accepts_any_agent_and_model_without_finding() {
    // agent and model are valid free-form fields; flagging them is CUT-tier
    // noise (a finding that implies no action). A custom agent and an explicit
    // model produce no agent/model finding.
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\nagent: custom-bot\nmodel: claude-opus-4-20250514\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        !findings
            .iter()
            .any(|f| f.slug == "skill-agent-unknown" || f.slug == "skill-model-override"),
        "agent/model must not produce a finding: {findings:?}"
    );
}

#[test]
fn skill_validator_flags_unknown_hook_event_in_skill() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\nhooks:\n  MadeUpEvent: []\n  PreToolUse: []\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "skill-hooks-unknown-event"),
        "expected skill-hooks-unknown-event: {findings:?}"
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.slug == "skill-hooks-unknown-event" && f.message.contains("PreToolUse")),
        "PreToolUse should be accepted"
    );
}

#[test]
fn skill_validator_flags_invalid_paths_glob() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\npaths:\n  - \"src/**/*.rs\"\n  - \"[invalid\"\n  - 3\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings: Vec<(String, Option<String>)> = v
        .validate_text(md, &path)
        .into_iter()
        .filter(|f| f.slug == "skill-paths-invalid")
        .map(|f| (f.message, f.hint))
        .collect();
    assert_eq!(
        findings,
        [
            (
                "paths glob '[invalid' opens `[` without closing it".to_string(),
                Some("close it, or escape a literal `[` as `\\[`".to_string()),
            ),
            (
                "paths[2] is not a string".to_string(),
                Some("each entry in paths must be a glob string".to_string()),
            ),
        ]
    );
}

#[test]
fn skill_validator_ignores_unknown_keys_by_default() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: false,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\nbogus_key: x\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        !findings
            .iter()
            .any(|f| f.slug == "skill-unknown-frontmatter-key"),
        "unknown-key check is opt-in and must not fire by default: {findings:?}"
    );
}

#[test]
fn skill_validator_flags_unknown_key_when_enabled() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: true,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\nbogus_key: x\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    let unknown: Vec<_> = findings
        .iter()
        .filter(|f| f.slug == "skill-unknown-frontmatter-key")
        .collect();
    assert_eq!(unknown.len(), 1, "expected exactly one: {findings:?}");
    assert!(unknown[0].message.contains("bogus_key"));
    assert!(matches!(unknown[0].severity, Severity::Major));
}

#[test]
fn skill_validator_accepts_unmodeled_spec_keys_when_strict() {
    let policy = SkillsPolicy {
        max_skill_md_lines: 500,
        max_description_chars: 400,
        reject_unknown_keys: true,
        flag_side_effect_verbs: false,
    };
    let v = SkillValidator::new(&policy);
    let md = "---\nname: my-skill\ndescription: a skill\nargument-hint: \"<file>\"\narguments: \"$1\"\nshell: bash\n---\nBody\n";
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("my-skill/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let findings = v.validate_text(md, &path);
    assert!(
        !findings
            .iter()
            .any(|f| f.slug == "skill-unknown-frontmatter-key"),
        "valid-but-unmodeled spec keys must not be flagged: {findings:?}"
    );
}

// ---------- Settings expansion (Part 2) ----------

#[test]
fn settings_validator_flags_invalid_skill_override() {
    let v = SettingsValidator::new();
    let json = r#"{
        "skillOverrides": {
            "my-skill": "turbo",
            "other-skill": "on"
        },
        "permissions": {"deny": ["x"]}
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    let invalids: Vec<_> = findings
        .iter()
        .filter(|f| f.slug == "settings-skill-override-invalid")
        .collect();
    assert_eq!(invalids.len(), 1, "expected 1 invalid: {invalids:?}");
    assert!(invalids[0].message.contains("turbo"));
}

#[test]
fn settings_validator_accepts_valid_skill_overrides() {
    let v = SettingsValidator::new();
    let json = r#"{
        "skillOverrides": {
            "a": "on",
            "b": "name-only",
            "c": "user-invocable-only",
            "d": "off"
        },
        "permissions": {"deny": ["x"]}
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.slug == "settings-skill-override-invalid"),
        "all valid overrides should be accepted: {findings:?}"
    );
}

#[test]
fn settings_validator_names_an_exclude_harnex_does_not_read_in_committed_settings() {
    let v = SettingsValidator::new();
    let json = r#"{
        "claudeMdExcludes": ["**/docs/{a,b}/CLAUDE.md", "/r/@(draft|wip).md"],
        "permissions": {"deny": ["x"]}
    }"#;
    let unread = |scope| {
        v.validate_text(json, Path::new(".claude/settings.json"), scope)
            .into_iter()
            .filter(|f| f.slug == "settings-exclude-unread")
            .collect::<Vec<_>>()
    };
    let project = unread(SettingsScope::Project);
    assert_eq!(project.len(), 2, "{project:?}");
    assert!(project[0].message.contains("**/docs/{a,b}/CLAUDE.md"));
    assert!(project[1].message.contains("/r/@(draft|wip).md"));
    assert!(project.iter().all(|f| f.severity == Severity::Info));
    assert!(
        unread(SettingsScope::Local).is_empty(),
        "harnex reads no exclude from the developer's own settings"
    );
}

#[test]
fn settings_validator_flags_absent_permissions_as_no_deny() {
    // A settings.json with no permissions block at all has zero guardrails —
    // the no-deny advisory must fire, not silently skip.
    let v = SettingsValidator::new();
    let json = r#"{ "hooks": {} }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    assert!(
        findings.iter().any(|f| f.slug == "settings-no-deny-rules"),
        "absent permissions must surface settings-no-deny-rules: {findings:?}"
    );
}

#[test]
fn the_no_deny_advisory_is_project_scope_only() {
    // A deny floor is a team guarantee, and the committed file is the only
    // scope that carries one. Permission rules merge across scopes, so an empty
    // deny in `settings.local.json` withholds nothing — and that file is where
    // the generated `governance.md` sends a developer to record an override, so
    // flagging it made the harness scold an operator for following its own
    // instructions.
    let v = SettingsValidator::new();
    let json = r#"{ "permissions": { "allow": ["Bash(pnpm *)"] } }"#;
    for (scope, path) in [
        (SettingsScope::Local, ".claude/settings.local.json"),
        (SettingsScope::User, "~/.claude/settings.json"),
        (
            SettingsScope::Managed,
            "/etc/claude-code/managed-settings.json",
        ),
    ] {
        let findings = v.validate_text(json, Path::new(path), scope);
        assert!(
            !findings.iter().any(|f| f.slug == "settings-no-deny-rules"),
            "{} scope must not demand a deny floor: {findings:?}",
            scope.as_str()
        );
    }
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    assert!(
        findings.iter().any(|f| f.slug == "settings-no-deny-rules"),
        "project scope still carries the floor: {findings:?}"
    );
}

#[test]
fn settings_validator_warns_overly_permissive_allow() {
    let v = SettingsValidator::new();
    let json = r#"{
        "permissions": {
            "allow": ["Bash(rm:*)", "Bash(ls:*)"],
            "deny": ["Bash(ls:*)"]
        }
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    let permissive: Vec<_> = findings
        .iter()
        .filter(|f| f.slug == "settings-overly-permissive")
        .collect();
    assert_eq!(
        permissive.len(),
        1,
        "expected 1 overly-permissive: {findings:?}"
    );
    assert!(permissive[0].message.contains("Bash(rm:*)"));
}

#[test]
fn settings_validator_accepts_scoped_allow() {
    let v = SettingsValidator::new();
    let json = r#"{
        "permissions": {
            "allow": ["Bash(rm:./tmp/*)"],
            "deny": ["Bash(sudo *)"]
        }
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.slug == "settings-overly-permissive"),
        "scoped pattern should not trigger: {findings:?}"
    );
}

#[test]
fn settings_validator_flags_a_rule_no_permission_check_consults() {
    let v = SettingsValidator::new();
    let json = r#"{
        "permissions": {
            "allow": ["Glob(src/**)", "Write(content:*)"],
            "ask": ["NotebookEdit(notebooks/**)", "Grep(pattern:password)"],
            "deny": ["Write(*.pem)", "Edit(*.pem)", "Bash(command:rm -rf *)", "Write(content:*KEY*)"]
        }
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    let inert: Vec<_> = findings
        .iter()
        .filter(|f| f.slug == "settings-inert-permission-rule")
        .collect();
    // A deny on a file tool's parameter is read; the same rule as an allow
    // is a path, and is not.
    assert_eq!(inert.len(), 5, "expected 5 inert rules: {findings:?}");
    assert!(inert.iter().any(|f| {
        f.message
            .contains("'Write(content:*)' in permissions.allow")
    }));
    let write = inert
        .iter()
        .find(|f| f.message.contains("Write(*.pem)"))
        .expect("the Write path rule is flagged");
    assert_eq!(write.severity, Severity::Major);
    assert_eq!(write.hint.as_deref(), Some("state it as `Edit(*.pem)`"));
    assert!(
        inert
            .iter()
            .any(|f| f.message.contains("permissions.allow"))
    );
    assert!(inert.iter().any(|f| f.message.contains("permissions.ask")));
}

#[test]
fn settings_validator_flags_a_rule_that_reaches_other_than_it_reads() {
    let v = SettingsValidator::new();
    let json = r#"{
        "permissions": {
            "allow": ["Bash(pnpm gate:*)", "Bash(pnpm --filter * dev)"],
            "deny": ["Bash(git push:*)", "Bash(find * -delete)"]
        }
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    let misleading: Vec<_> = findings
        .iter()
        .filter(|f| f.slug == "settings-misleading-permission-rule")
        .collect();
    let legacy = misleading
        .iter()
        .find(|f| f.message.contains("Bash(pnpm gate:*)"))
        .expect("the legacy colon wildcard is flagged");
    assert_eq!(legacy.severity, Severity::Minor);
    assert!(legacy.message.contains("never `pnpm gate:<suffix>`"));
    let tail = misleading
        .iter()
        .find(|f| f.message.contains("Bash(pnpm --filter * dev)"))
        .expect("the allow with a tail after its wildcard is flagged");
    assert!(tail.message.contains("`dev` anchors the end"));
    // The deny direction: a legacy colon still misreads, a tail past a
    // wildcard is the fail-safe over-reach the baseline writes deliberately.
    assert!(
        misleading
            .iter()
            .any(|f| f.message.contains("Bash(git push:*)"))
    );
    assert!(
        !misleading
            .iter()
            .any(|f| f.message.contains("Bash(find * -delete)")),
        "a deny reaching further than it reads still refuses: {findings:?}"
    );
}

#[test]
fn settings_validator_accepts_the_rules_permission_checks_read() {
    let v = SettingsValidator::new();
    let json = r#"{
        "permissions": {
            "allow": ["Bash(cargo *)", "Edit", "Write"],
            "ask": ["Agent(model:opus)"],
            "deny": ["Read(.env)", "Edit(~/.ssh/*)", "WebFetch(domain:example.com)", "Bash(sudo *)"]
        }
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.slug == "settings-inert-permission-rule"),
        "consulted rules must not be flagged: {findings:?}"
    );
}

#[test]
fn settings_validator_flags_space_wildcard_dangerous_allow() {
    // The canonical spelling the permission dialog writes is the space form
    // `Bash(rm -rf *)`, equivalent to `Bash(rm -rf:*)`. Detection must catch it
    // regardless of wildcard style, and a colon-style deny must still excuse it.
    let v = SettingsValidator::new();
    let json = r#"{
        "permissions": {
            "allow": ["Bash(rm -rf *)", "Bash(sudo *)"],
            "deny": ["Bash(sudo:*)"]
        }
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    let permissive: Vec<_> = findings
        .iter()
        .filter(|f| f.slug == "settings-overly-permissive")
        .collect();
    // `rm -rf *` is dangerous + undenied → flagged; `sudo *` is excused by the
    // colon-style `sudo:*` deny.
    assert_eq!(
        permissive.len(),
        1,
        "expected only rm -rf flagged: {findings:?}"
    );
    assert!(permissive[0].message.contains("Bash(rm -rf *)"));
}

#[test]
fn settings_validator_no_finding_for_auto_memory() {
    // autoMemoryEnabled is a valid, intentional config; acknowledging it with
    // an Info finding is CUT-tier noise. Present or absent, it produces nothing.
    let v = SettingsValidator::new();
    let json = r#"{
        "autoMemoryEnabled": false,
        "permissions": {"deny": ["x"]}
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.slug == "settings-auto-memory-configured"),
        "autoMemoryEnabled must not produce a finding: {findings:?}"
    );
}

// ---------- Keys and values a settings file's scope does not take effect from ----------

const SCOPES: [SettingsScope; 4] = [
    SettingsScope::Project,
    SettingsScope::Local,
    SettingsScope::User,
    SettingsScope::Managed,
];

fn ignored(json: &str, scope: SettingsScope) -> Vec<harness_core::envelope::Finding> {
    SettingsValidator::new()
        .validate_text(json, Path::new("settings.json"), scope)
        .into_iter()
        .filter(|f| f.slug == "settings-ignored-key" || f.slug == "settings-ignored-value")
        .collect()
}

#[test]
fn a_key_is_ignored_in_each_file_its_scope_column_leaves_out() {
    // One key per Scope value of the settings reference, and the four files
    // it is read from: project, local, user, managed.
    let cases = [
        (
            r#"{"autoMemoryDirectory": "~/m"}"#,
            [false, false, false, false],
        ),
        (
            r#"{"strictKnownMarketplaces": []}"#,
            [true, true, true, false],
        ),
        (r#"{"spellcheck": false}"#, [true, true, false, false]),
        (
            r#"{"useAutoModeDuringPlan": false}"#,
            [true, false, false, false],
        ),
        (
            r#"{"worktree": {"location": "../wt"}}"#,
            [true, true, false, true],
        ),
        (r#"{"copyOnSelect": true}"#, [true, true, true, true]),
        // A repository file still switches these off.
        (
            r#"{"sandbox": {"allowNestedUserNamespaces": false}}"#,
            [false, false, false, false],
        ),
        (
            r#"{"sandbox": {"allowNestedUserNamespaces": true}}"#,
            [true, true, false, false],
        ),
        (
            r#"{"bashEditDiffEnabled": false}"#,
            [false, false, false, false],
        ),
        (
            r#"{"autoContinueAtUsageLimit": false}"#,
            [false, false, false, false],
        ),
    ];
    for (json, expected) in cases {
        for (scope, flagged) in SCOPES.into_iter().zip(expected) {
            assert_eq!(
                !ignored(json, scope).is_empty(),
                flagged,
                "{json} at {scope:?}"
            );
        }
    }
    for json in [
        r#"{"bashEditDiffEnabled": true}"#,
        r#"{"autoContinueAtUsageLimit": true}"#,
    ] {
        let on = ignored(json, SettingsScope::Project);
        assert_eq!(on.len(), 1, "{on:?}");
        assert!(
            on[0].message.ends_with("it can only turn the feature off"),
            "{on:?}"
        );
    }
}

#[test]
fn an_ignored_key_gates_only_where_it_decides_what_a_session_may_do() {
    let cases = [
        (r#"{"strictKnownMarketplaces": []}"#, Severity::Major),
        (r#"{"autoMode": {"environment": []}}"#, Severity::Major),
        (
            r#"{"sandbox": {"network": {"strictAllowlist": true}}}"#,
            Severity::Major,
        ),
        (r#"{"spellcheck": false}"#, Severity::Minor),
        (r#"{"copyOnSelect": true}"#, Severity::Minor),
    ];
    for (json, severity) in cases {
        let findings = ignored(json, SettingsScope::Project);
        assert_eq!(findings.len(), 1, "{json}: {findings:?}");
        assert_eq!(findings[0].severity, severity, "{json}");
    }
}

#[test]
fn a_key_under_a_reported_one_is_not_reported_again() {
    let json = r#"{"policyHelper": {"path": "/bin/p", "timeoutMs": 10}}"#;
    let findings = ignored(json, SettingsScope::Project);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(findings[0].message.contains("'policyHelper'"));
}

#[test]
fn a_restricted_value_is_ignored_outside_user_and_managed_settings() {
    let cases = [
        r#"{"permissions": {"defaultMode": "auto"}}"#,
        r#"{"permissions": {"defaultMode": "bypassPermissions"}}"#,
        r#"{"sandbox": {"credentials": {"files": [{"path": "~/.netrc", "mode": "mask"}]}}}"#,
        r#"{"sandbox": {"credentials": {"envVars": [{"name": "TOKEN", "mode": "mask"}]}}}"#,
    ];
    for json in cases {
        for (scope, flagged) in SCOPES.into_iter().zip([true, true, false, false]) {
            let findings = ignored(json, scope);
            assert_eq!(!findings.is_empty(), flagged, "{json} at {scope:?}");
            assert!(findings.iter().all(|f| f.severity == Severity::Major));
        }
    }
    // A preference a repository can turn off and not on is advisory.
    for (scope, flagged) in SCOPES.into_iter().zip([true, true, false, false]) {
        let findings = ignored(r#"{"remoteControlAtStartup": true}"#, scope);
        assert_eq!(!findings.is_empty(), flagged, "at {scope:?}");
        assert!(findings.iter().all(|f| f.severity == Severity::Minor));
    }
    for json in [
        r#"{"permissions": {"defaultMode": "plan"}}"#,
        r#"{"remoteControlAtStartup": false}"#,
        r#"{"sandbox": {"credentials": {"files": [{"path": "~/.netrc", "mode": "deny"}]}}}"#,
    ] {
        assert!(ignored(json, SettingsScope::Project).is_empty(), "{json}");
    }
}

#[test]
fn settings_validator_flags_invalid_default_mode() {
    let v = SettingsValidator::new();
    let json = r#"{
        "permissions": {"defaultMode": "turbo", "deny": ["Bash(sudo *)"]}
    }"#;
    let findings = v.validate_text(
        json,
        Path::new(".claude/settings.json"),
        SettingsScope::Project,
    );
    assert!(
        findings
            .iter()
            .any(|f| f.slug == "settings-default-mode-invalid" && f.message.contains("turbo")),
        "expected settings-default-mode-invalid: {findings:?}"
    );
}

#[test]
fn settings_validator_accepts_valid_default_modes() {
    let v = SettingsValidator::new();
    for mode in &[
        "default",
        "acceptEdits",
        "plan",
        "dontAsk",
        "bypassPermissions",
        "manual",
    ] {
        let json = format!(
            r#"{{ "permissions": {{ "defaultMode": "{mode}", "deny": ["Bash(sudo *)"] }} }}"#
        );
        let findings = v.validate_text(
            &json,
            Path::new(".claude/settings.json"),
            SettingsScope::Project,
        );
        assert!(
            !findings
                .iter()
                .any(|f| f.slug == "settings-default-mode-invalid"),
            "defaultMode = {mode} should be accepted: {findings:?}"
        );
    }
}

fn agents_policy(reject_unknown_keys: bool) -> AgentsPolicy {
    AgentsPolicy {
        reject_unknown_keys,
    }
}

#[test]
fn agent_validator_accepts_a_fully_declared_definition() {
    let policy = agents_policy(true);
    let v = AgentValidator::new(&policy);
    let md = "---\nname: code-reviewer\ndescription: Reviews a change set\ntools: Read, Grep\ndisallowedTools: [Agent]\nmodel: claude-opus-5\npermissionMode: plan\nmaxTurns: 12\nautoCompactWindow: 100000\nskills: [lint-rules]\nhooks:\n  PreToolUse: []\nmemory: project\nbackground: false\nomitClaudeMd: true\nexperimental:\n  cacheTtl: 5m\neffort: high\nisolation: worktree\ncolor: cyan\ninitialPrompt: start\n---\n\nSystem prompt.\n";
    let findings = v.validate_text(md, Path::new(".claude/agents/code-reviewer.md"));
    assert!(findings.is_empty(), "unexpected: {findings:?}");
}

/// A project skill an agent preloads, written beside the agent as the runtime
/// resolves it.
fn agent_beside_skill(skill_frontmatter: &str) -> (TempDir, std::path::PathBuf) {
    let tmp = TempDir::new().unwrap();
    let skill = tmp.path().join(".claude/skills/lenses/SKILL.md");
    std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
    std::fs::write(&skill, format!("---\n{skill_frontmatter}\n---\nBody\n")).unwrap();
    let agent = tmp.path().join(".claude/agents/reviewer.md");
    std::fs::create_dir_all(agent.parent().unwrap()).unwrap();
    (tmp, agent)
}

#[test]
fn agent_preload_flags_a_preloaded_skill_the_runtime_skips() {
    let md = "---\nname: reviewer\ndescription: d\nskills: [lenses, elsewhere]\n---\nBody\n";
    for spelled in ["true", "yes", "ON", "1"] {
        let (_tmp, agent) = agent_beside_skill(&format!(
            "description: d\ndisable-model-invocation: {spelled}"
        ));
        let slugs: Vec<String> = agents::audit_preload(md, &agent)
            .into_iter()
            .map(|f| f.slug)
            .collect();
        assert_eq!(slugs, ["agent-skill-not-preloadable"], "{spelled}");
    }
}

#[test]
fn agent_preload_accepts_a_preloadable_or_unseen_skill() {
    let md = "---\nname: reviewer\ndescription: d\nskills: [lenses, elsewhere]\n---\nBody\n";
    for frontmatter in [
        "description: d\nuser-invocable: false",
        "description: d\ndisable-model-invocation: false",
        "description: d",
    ] {
        let (_tmp, agent) = agent_beside_skill(frontmatter);
        let findings = agents::audit_preload(md, &agent);
        assert!(findings.is_empty(), "{frontmatter}: {findings:?}");
    }
    // A plugin names its skills under its own namespace, so a skill directory
    // beside a plugin's agents is not where the runtime resolves this name.
    let tmp = TempDir::new().unwrap();
    let skill = tmp.path().join("plugin/skills/lenses/SKILL.md");
    std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
    std::fs::write(
        &skill,
        "---\ndescription: d\ndisable-model-invocation: true\n---\n",
    )
    .unwrap();
    let plugin_agent = tmp.path().join("plugin/agents/reviewer.md");
    assert!(agents::audit_preload(md, &plugin_agent).is_empty());
}

#[test]
fn agent_validator_flags_closed_set_violations() {
    let policy = agents_policy(false);
    let v = AgentValidator::new(&policy);
    let md = "---\nname: r\ndescription: d\npermissionMode: yolo\neffort: turbo\nisolation: chroot\nmemory: session\ncolor: taupe\n---\nBody\n";
    let findings = v.validate_text(md, Path::new(".claude/agents/r.md"));
    let slugs: Vec<&str> = findings.iter().map(|f| f.slug.as_str()).collect();
    for expected in [
        "agent-permission-mode-invalid",
        "agent-effort-invalid",
        "agent-isolation-invalid",
        "agent-memory-invalid",
        "agent-color-invalid",
    ] {
        assert!(
            slugs.contains(&expected),
            "missing {expected}: {findings:?}"
        );
    }
}

#[test]
fn agent_validator_holds_background_to_true_or_false() {
    // The page documents `true` and no other spelling; a skill's `yes` or `1`
    // is its own page's.
    let policy = agents_policy(false);
    let v = AgentValidator::new(&policy);
    for (spelled, flagged) in [
        ("true", false),
        ("\"true\"", false),
        ("false", false),
        ("'false'", false),
        ("yes", true),
        ("\"True\"", true),
        ("1", true),
    ] {
        let md = format!("---\nname: r\ndescription: d\nbackground: {spelled}\n---\nBody\n");
        let findings = v.validate_text(&md, Path::new(".claude/agents/r.md"));
        assert_eq!(
            findings
                .iter()
                .any(|f| f.slug == "agent-background-invalid"),
            flagged,
            "`{spelled}`: {findings:?}"
        );
    }
}

#[test]
fn agent_validator_flags_a_hooks_block_that_is_not_a_mapping() {
    // Only the mapping arm was read, so every other shape declared hooks and
    // wired none of them without a word.
    let policy = agents_policy(false);
    let v = AgentValidator::new(&policy);
    for body in ["hooks: []", "hooks: PreToolUse", "hooks: 3"] {
        let md = format!("---\nname: r\ndescription: d\n{body}\n---\nBody\n");
        let findings = v.validate_text(&md, Path::new(".claude/agents/r.md"));
        let slugs: Vec<&str> = findings.iter().map(|f| f.slug.as_str()).collect();
        assert!(
            slugs.contains(&"agent-hooks-invalid"),
            "{body}: {findings:?}"
        );
    }
}

#[test]
fn agent_validator_flags_mcp_servers_entries_that_name_nothing() {
    let policy = agents_policy(false);
    let v = AgentValidator::new(&policy);
    let md = "---\nname: r\ndescription: d\nmcpServers: [123, true]\n---\nBody\n";
    let findings = v.validate_text(md, Path::new(".claude/agents/r.md"));
    let slugs: Vec<&str> = findings.iter().map(|f| f.slug.as_str()).collect();
    assert!(slugs.contains(&"agent-mcp-servers-invalid"), "{findings:?}");

    // An inline definition is a mapping, and its interior is the spec's
    // business rather than this validator's.
    let ok = "---\nname: r\ndescription: d\nmcpServers:\n  - name-one\n  - command: node\n    args: [server.js]\n---\nBody\n";
    let findings = v.validate_text(ok, Path::new(".claude/agents/r.md"));
    assert!(findings.is_empty(), "unexpected: {findings:?}");
}

#[test]
fn agent_validator_flags_unaddressable_name() {
    let policy = agents_policy(false);
    let v = AgentValidator::new(&policy);
    let md = "---\nname: My:Reviewer\ndescription: d\n---\nBody\n";
    let findings = v.validate_text(md, Path::new(".claude/agents/reviewer.md"));
    assert!(findings.iter().any(|f| f.slug == "agent-name-shape"));
}

#[test]
fn agent_validator_accepts_a_name_that_differs_from_the_filename() {
    // The spec resolves an agent by its declared `name`, not by its path.
    let policy = agents_policy(false);
    let v = AgentValidator::new(&policy);
    let md = "---\nname: reviewer\ndescription: d\n---\nBody\n";
    let findings = v.validate_text(md, Path::new(".claude/agents/review/deep.md"));
    assert!(findings.is_empty(), "unexpected: {findings:?}");
}

#[test]
fn agent_validator_uses_the_runtime_name_boundaries() {
    let policy = agents_policy(true);
    let v = AgentValidator::new(&policy);
    for (name, valid) in [
        ("Code_Reviewer".to_string(), true),
        ("코드 검토".to_string(), true),
        ("x".repeat(256), true),
        ("😀".repeat(128), true),
        ("x".repeat(257), false),
        ("😀".repeat(129), false),
        ("-reviewer".to_string(), false),
        ("my:reviewer".to_string(), false),
        ("my\u{ff1a}reviewer".to_string(), false),
        (String::new(), false),
    ] {
        let md = format!("---\nname: '{name}'\ndescription: Reviews changes\n---\n");
        let findings = v.validate_text(&md, Path::new(".claude/agents/reviewer.md"));
        assert_eq!(findings.is_empty(), valid, "{name:?}: {findings:?}");
    }
}

#[test]
fn agent_validator_silent_on_unknown_keys_by_default() {
    let policy = agents_policy(false);
    let v = AgentValidator::new(&policy);
    let md = "---\nname: reviewer\ndescription: d\nfutureKey: value\n---\nBody\n";
    let findings = v.validate_text(md, Path::new(".claude/agents/reviewer.md"));
    assert!(
        findings.is_empty(),
        "a stale key list must not fail a valid definition: {findings:?}"
    );
}

#[test]
fn output_style_validator_accepts_a_correct_style() {
    let policy = OutputStylesPolicy {
        reject_unknown_keys: true,
    };
    let v = OutputStyleValidator::new(&policy);
    let md = "---\nname: Diagrams first\ndescription: Lead every explanation with a diagram\nkeep-coding-instructions: true\n---\n\nBody.\n";
    let findings = v.validate_text(md, Path::new(".claude/output-styles/diagrams.md"));
    assert!(findings.is_empty(), "unexpected: {findings:?}");
}

#[test]
fn output_style_validator_holds_each_flag_to_true_or_false() {
    // The page documents `true` and a `false` default and no other spelling;
    // a skill's `yes`, `on` and `1` are its own page's.
    let policy = OutputStylesPolicy {
        reject_unknown_keys: true,
    };
    let v = OutputStyleValidator::new(&policy);
    for (spelled, flagged) in [
        ("true", false),
        ("\"true\"", false),
        ("false", false),
        ("'false'", false),
        ("yes", true),
        ("On", true),
        ("1", true),
        ("off", true),
        ("0", true),
        ("\"True\"", true),
    ] {
        let md = format!(
            "---\nkeep-coding-instructions: {spelled}\nforce-for-plugin: {spelled}\n---\nBody\n"
        );
        let findings = v.validate_text(&md, Path::new(".claude/output-styles/coach.md"));
        let slugs: Vec<&str> = findings.iter().map(|f| f.slug.as_str()).collect();
        let expected: &[&str] = if flagged {
            &[
                "output-style-keep-coding-instructions-invalid",
                "output-style-force-for-plugin-invalid",
            ]
        } else {
            &[]
        };
        assert_eq!(slugs, expected, "`{spelled}`: {findings:?}");
    }
}

#[test]
fn output_style_validator_flags_a_value_that_is_no_flag_at_all() {
    // A value read as unset leaves the flag at its `false` default, and
    // nothing says so.
    let policy = OutputStylesPolicy {
        reject_unknown_keys: false,
    };
    let v = OutputStyleValidator::new(&policy);
    let md = "---\nkeep-coding-instructions: always\nforce-for-plugin: [true]\n---\nBody\n";
    let findings = v.validate_text(md, Path::new(".claude/output-styles/coach.md"));
    let slugs: Vec<&str> = findings.iter().map(|f| f.slug.as_str()).collect();
    assert_eq!(
        slugs,
        [
            "output-style-keep-coding-instructions-invalid",
            "output-style-force-for-plugin-invalid"
        ],
        "{findings:?}"
    );
}

#[test]
fn output_style_validator_accepts_a_style_without_frontmatter() {
    // It loads under its file name with every flag at its default.
    let policy = OutputStylesPolicy {
        reject_unknown_keys: true,
    };
    let v = OutputStyleValidator::new(&policy);
    let findings = v.validate_text(
        "Answer in one paragraph.\n",
        Path::new(".claude/output-styles/terse.md"),
    );
    assert!(findings.is_empty(), "unexpected: {findings:?}");
}

#[test]
fn output_style_validator_accepts_a_style_without_a_name() {
    // The spec falls back to the file name, so requiring `name` would flag a
    // style that loads exactly as its author intended.
    let policy = OutputStylesPolicy {
        reject_unknown_keys: true,
    };
    let v = OutputStyleValidator::new(&policy);
    let md = "---\ndescription: A style\n---\nBody\n";
    let findings = v.validate_text(md, Path::new(".claude/output-styles/terse.md"));
    assert!(findings.is_empty(), "unexpected: {findings:?}");
}

#[test]
fn routine_validator_accepts_a_scheduled_routine() {
    let v = RoutineValidator::new(&RoutinesPolicy::default());
    let md = "---\nwhen: 2027-03-26\ncadence: semiannual\nowner: harness\nprompt: run the pass\n---\n\nLast measured 2026-09-26.\n";
    let findings = v.validate_text(md, Path::new(".claude/routines/recheck.md"));
    assert!(findings.is_empty(), "unexpected: {findings:?}");
}

#[test]
fn routine_validator_flags_a_routine_never_given_its_first_tick() {
    // Without a `when` nothing ever makes it due, so it would sit in the tree
    // with no surface naming it.
    let v = RoutineValidator::new(&RoutinesPolicy::default());
    let md = "---\ncadence: semiannual\nowner: harness\nprompt: run the pass\n---\n";
    let findings = v.validate_text(md, Path::new(".claude/routines/recheck.md"));
    let slugs: Vec<&str> = findings.iter().map(|f| f.slug.as_str()).collect();
    assert_eq!(slugs, ["routine-invalid"], "{findings:?}");
    assert_eq!(findings[0].severity, Severity::Major);
    assert!(findings[0].message.contains("first tick"), "{findings:?}");
}

#[test]
fn routine_validator_refuses_a_field_outside_the_grammar() {
    // A tick leaves no file and a routine retires by deletion, so neither a
    // record path nor a status is part of the grammar.
    let v = RoutineValidator::new(&RoutinesPolicy::default());
    for extra in ["produces: records/q3.md", "status: superseded"] {
        let md = format!(
            "---\nwhen: 2027-03-26\ncadence: semiannual\nowner: harness\nprompt: run the pass\n{extra}\n---\n"
        );
        let findings = v.validate_text(&md, Path::new(".claude/routines/recheck.md"));
        let slugs: Vec<&str> = findings.iter().map(|f| f.slug.as_str()).collect();
        assert_eq!(slugs, ["routine-invalid"], "{extra}: {findings:?}");
    }
}

#[test]
fn rule_validator_treats_paths_that_scope_nothing_as_always_loaded() {
    // Zero globs, and globs that are nothing but `**` once a trailing `/**`
    // is removed, leave Claude Code loading the rule on every turn — reading
    // key presence alone would exempt it from both the declaration
    // requirement and the always-loaded budget.
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 5,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec![],
    };
    let v = RuleValidator::new(&policy);
    for frontmatter in [
        "paths:",
        "paths: []",
        "paths: [\"\", \"  \"]",
        "paths: \"**\"",
        "paths: [\"**/**\"]",
        "paths: \"/**\"",
    ] {
        let md = format!("---\n{frontmatter}\n---\n{}", long_body(10));
        let findings = v.validate_text(&md, Path::new("rule.md"));
        let slugs: Vec<&str> = findings.iter().map(|f| f.slug.as_str()).collect();
        assert!(
            slugs.contains(&"rule-missing-paths-frontmatter"),
            "`{frontmatter}` scopes nothing and must not read as path-scoped: {findings:?}"
        );
        assert!(
            slugs.contains(&"rule-too-long"),
            "`{frontmatter}` leaves the rule always-loaded, so the budget applies: {findings:?}"
        );
    }
}

#[test]
fn a_double_star_beside_a_real_glob_still_scopes_the_rule() {
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 5,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec![],
    };
    let md = format!("---\npaths: [\"**\", \"src/**\"]\n---\n{}", long_body(10));
    let findings = RuleValidator::new(&policy).validate_text(&md, Path::new("rule.md"));
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn rule_validator_flags_a_paths_value_that_is_not_globs() {
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 200,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec![],
    };
    let v = RuleValidator::new(&policy);
    let md = "---\npaths: 42\n---\nBody\n";
    let findings = v.validate_text(md, Path::new("rule.md"));
    assert!(
        findings.iter().any(|f| f.slug == "rule-paths-invalid"),
        "{findings:?}"
    );
}

#[test]
fn rule_validator_covers_nested_rules() {
    // The memory spec discovers `.claude/rules/**` recursively, so a rule in a
    // subdirectory loads exactly like a top-level one and must be validated
    // the same way.
    use harness_core::validate::SurfaceValidator;
    assert_eq!(
        <RuleValidator as SurfaceValidator>::GLOB,
        ".claude/rules/**/*.md"
    );
}

#[test]
fn rule_validator_flags_a_paths_glob_that_does_not_compile() {
    // The memory spec: `photos [2024/**` "is invalid: it matches nothing".
    // Unflagged, the rule never loads AND is exempted from the always-loaded
    // budget on the strength of a pattern that scopes nothing.
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 200,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec![],
    };
    let v = RuleValidator::new(&policy);
    let md = "---\npaths: [\"photos [2024/**\"]\n---\nBody\n";
    let findings = v.validate_text(md, Path::new("rule.md"));
    assert!(
        findings.iter().any(|f| f.slug == "rule-paths-invalid"),
        "{findings:?}"
    );
}

#[test]
fn rule_validator_slug_distinguishes_rules_in_different_directories() {
    // Discovery is recursive, so a bare file stem would let one entry exempt
    // every same-named rule in the tree. These are two different rules.
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 200,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec!["style".into()],
    };
    let v = RuleValidator::new(&policy);
    let md = "# No frontmatter\n";

    let top = v.validate_text(md, Path::new("/repo/.claude/rules/style.md"));
    assert!(top.is_empty(), "the declared slug is exempt: {top:?}");

    let nested = v.validate_text(md, Path::new("/repo/.claude/rules/vendor/style.md"));
    assert!(
        nested
            .iter()
            .any(|f| f.slug == "rule-missing-paths-frontmatter"),
        "`vendor/style` is a different rule and was never declared: {nested:?}"
    );

    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 200,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec!["vendor/style".into()],
    };
    let v = RuleValidator::new(&policy);
    let declared = v.validate_text(md, Path::new("/repo/.claude/rules/vendor/style.md"));
    assert!(
        declared.is_empty(),
        "the nested rule is declared by its path below the rules dir: {declared:?}"
    );
}

#[test]
fn rule_validator_requires_governs_on_path_scoped_rules_only() {
    let policy = RulesPolicy {
        require_governs: true,
        max_lines: 200,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec!["constitution".into()],
    };
    let v = RuleValidator::new(&policy);

    let scoped_bare = "---\npaths: [\"src/**\"]\n---\n# Rule\n";
    let findings = v.validate_text(scoped_bare, Path::new(".claude/rules/naming.md"));
    assert!(
        findings.iter().any(|f| f.slug == "rule-missing-governs"),
        "path-scoped without governs must be flagged: {findings:?}"
    );

    let scoped_declared =
        "---\npaths: [\"src/**\"]\ngoverns:\n  concept: naming\n  live_truth: src\n---\n# Rule\n";
    assert!(
        v.validate_text(scoped_declared, Path::new(".claude/rules/naming.md"))
            .is_empty()
    );

    // Always-loaded: exempt from the requirement, whether declaring or not.
    assert!(
        v.validate_text("# Articles\n", Path::new(".claude/rules/constitution.md"))
            .is_empty()
    );
}

#[test]
fn rule_validator_shape_checks_a_declared_governs_regardless_of_opt_in() {
    let policy = RulesPolicy {
        require_governs: false,
        max_lines: 200,
        max_scoped_lines: None,
        max_first_read_chars: None,
        always_loaded_slugs: vec![],
    };
    let v = RuleValidator::new(&policy);
    let md = "---\npaths: [\"src/**\"]\ngoverns:\n  concept: naming\n  live_truth: 'src/*'\n---\n";
    let findings = v.validate_text(md, Path::new(".claude/rules/naming.md"));
    let finding = findings
        .iter()
        .find(|f| f.slug == "rule-governs-invalid")
        .unwrap_or_else(|| panic!("expected rule-governs-invalid: {findings:?}"));
    assert_eq!(finding.severity, Severity::Major);
    // Malformed is still declared — one defect, one finding.
    assert!(!findings.iter().any(|f| f.slug == "rule-missing-governs"));
}
