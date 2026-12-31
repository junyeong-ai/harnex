//! Integration tests for the unified `check` gate.

use std::fs;
use std::path::Path;

use harness_core::check::ProjectChecker;
use harness_core::config::Config;
use harness_core::envelope::Severity;
use tempfile::TempDir;

mod common;

use common::project;

fn write(p: &Path, contents: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, contents).unwrap();
}

fn minimal_config_toml() -> String {
    common::pinned(
        r#"
[evidence]

[validate.rules]
max_lines = 200
always_loaded_slugs = ["constitution"]

[validate.skills]
max_skill_md_lines = 500
max_description_chars = 1536

[validate.agents]

[validate.output_styles]

[policy.permissions]
profiles = ["baseline"]
"#,
    )
}

fn load_cfg(tmp: &TempDir, toml_body: &str) -> Config {
    let path = tmp.path().join("harness.toml");
    fs::write(&path, toml_body).unwrap();
    Config::load_from(&path).unwrap()
}

#[test]
fn check_runs_every_enabled_validator() {
    let tmp = project();
    let cfg = load_cfg(
        &tmp,
        &format!(
            "{}\n[validate.always_loaded]\nmax_chars = 100000\n",
            floor_config_toml().replace(
                "[validate.rules]\n",
                "[validate.rules]\nmax_first_read_chars = 100000\n"
            )
        ),
    );

    write(
        &tmp.path().join(".claude/rules/constitution.md"),
        "# Constitution\n",
    );
    write(
        &tmp.path().join(".claude/rules/api.md"),
        "# Rule without paths frontmatter\n",
    );
    write(
        &tmp.path().join(".claude/skills/deploy/SKILL.md"),
        "---\nname: deploy\ndescription: Deploy the app to production\n---\nBody\n",
    );
    write(
        &tmp.path().join(".claude/settings.json"),
        r#"{"permissions":{"allow":[],"deny":["Bash(sudo *)"]}}"#,
    );
    write(&tmp.path().join("CLAUDE.md"), "Some prose.\n");

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();

    // Every enabled validator ran
    for v in [
        "validate.rules",
        "validate.skills",
        "validate.agents",
        "validate.output_styles",
        "validate.settings",
        "evidence",
        "advisory",
        "governs",
        "paths-reading",
        "paths-reach",
        "agent-preload",
        "policy.permissions",
        "guard.floor",
        "hook-scripts",
        "validate.always_loaded",
        "first-read",
    ] {
        assert!(outcome.run.contains(&v.to_string()), "missing {v}");
    }

    // The rule with no `paths:` frontmatter must surface — proof that the
    // rule validator actually ran against the fixture. The presence of
    // `validate.skills` in `outcome.run` (asserted above) is the proof
    // the skill validator ran; we don't couple this test to optional
    // skill-policy opt-ins like `flag_side_effect_verbs`.
    let slugs: Vec<&str> = outcome.findings.iter().map(|f| f.slug.as_str()).collect();
    assert!(slugs.contains(&"rule-missing-paths-frontmatter"));
}

#[test]
fn check_skips_validators_with_no_config_section() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &common::pinned(""));
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(outcome.run.is_empty());
    for expected in [
        "advisory",
        "agent-preload",
        "evidence",
        "first-read",
        "governs",
        "guard.floor",
        "hook-scripts",
        "paths-reach",
        "paths-reading",
        "policy.permissions",
        "validate.agents",
        "validate.always_loaded",
        "validate.output_styles",
        "validate.rules",
        "validate.settings",
        "validate.skills",
    ] {
        assert!(
            outcome.skipped.iter().any(|s| s.slug == expected),
            "expected {expected} in skipped list"
        );
    }
}

#[test]
fn check_emits_permission_audit_findings() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    // settings.json missing baseline denies — auditor flags
    write(
        &tmp.path().join(".claude/settings.json"),
        r#"{"permissions":{"allow":[]}}"#,
    );

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    let missing: Vec<_> = outcome
        .findings
        .iter()
        .filter(|f| f.slug == "permission-missing-baseline-deny")
        .collect();
    assert!(!missing.is_empty(), "expected baseline-deny findings");
}

fn floor_config_toml() -> String {
    format!(
        "{}\n[guard.floor]\nprotected_paths = [\"hooks/\", \".github/workflows/\"]\n",
        minimal_config_toml()
    )
}

fn floor_findings(
    outcome: &harness_core::check::CheckOutcome,
) -> Vec<&harness_core::envelope::Finding> {
    outcome
        .findings
        .iter()
        .filter(|f| f.slug == "floor-sandbox-uncovered")
        .collect()
}

#[test]
fn every_floor_path_the_sandbox_leaves_writable_is_named_with_its_entry() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &floor_config_toml());
    write(
        &tmp.path().join(".claude/settings.json"),
        r#"{"sandbox":{"filesystem":{"denyWrite":["./hooks/pre-commit","./.github"]}}}"#,
    );

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();

    assert!(outcome.run.contains(&"guard.floor".to_string()));
    let hints: Vec<&str> = floor_findings(&outcome)
        .iter()
        .map(|f| f.hint.as_deref().unwrap())
        .collect();
    assert_eq!(hints.len(), 2, "{hints:?}");
    for entry in ["./harness.toml", "./hooks"] {
        assert!(
            hints.iter().any(|h| h.contains(&format!("\"{entry}\""))),
            "no finding hands over {entry}: {hints:?}"
        );
    }
}

#[test]
fn a_settings_file_that_projects_the_floor_leaves_nothing_to_report() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &floor_config_toml());
    write(
        &tmp.path().join(".claude/settings.json"),
        r#"{"sandbox":{"filesystem":{"denyWrite":["./harness.toml","./hooks","./.github/workflows"]}}}"#,
    );

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();

    assert!(outcome.run.contains(&"guard.floor".to_string()));
    assert!(
        floor_findings(&outcome).is_empty(),
        "{:?}",
        outcome.findings
    );
}

#[test]
fn a_floor_with_no_settings_file_hands_the_sandbox_nothing() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &floor_config_toml());

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();

    assert!(outcome.run.contains(&"guard.floor".to_string()));
    assert_eq!(floor_findings(&outcome).len(), 3, "{:?}", outcome.findings);
}

#[test]
fn a_floor_whose_settings_cannot_be_read_is_declared_unjudged() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &floor_config_toml());
    write(&tmp.path().join(".claude/settings.json"), "{ not json");

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();

    assert!(!outcome.run.contains(&"guard.floor".to_string()));
    assert!(outcome.skipped.iter().any(|s| s.slug == "guard.floor"));
    assert!(floor_findings(&outcome).is_empty());
}

#[test]
fn a_set_past_its_budget_is_one_finding_at_its_largest_member_beside_each_punctuated_import() {
    let tmp = project();
    let cfg = load_cfg(
        &tmp,
        &common::pinned("[validate.always_loaded]\nmax_chars = 10\n"),
    );
    write(&tmp.path().join("CLAUDE.md"), "twelve chars\n");
    write(&tmp.path().join(".claude/CLAUDE.md"), "@s.md,\n");
    write(&tmp.path().join(".claude/s.md"), "short\n");

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();

    let at = |slug: &str| -> Vec<_> {
        outcome
            .findings
            .iter()
            .filter(|f| f.slug == slug)
            .map(|f| (&f.location.path, &f.message))
            .collect()
    };
    let over = at("always-loaded-over-budget");
    assert_eq!(over.len(), 1, "{:?}", outcome.findings);
    assert_eq!(*over[0].0, tmp.path().join("CLAUDE.md"));
    assert!(over[0].1.starts_with("23 characters"), "{}", over[0].1);
    let punctuated = at("always-loaded-import-punctuated");
    assert_eq!(punctuated.len(), 1, "{:?}", outcome.findings);
    assert_eq!(*punctuated[0].0, tmp.path().join(".claude/CLAUDE.md"));
}

/// A project whose reads load three loads: only what every session holds at
/// the root; a broad rule and `src/CLAUDE.md` under `src`; and beside them a
/// narrower rule and `src/web/CLAUDE.md` under `src/web`, whose import
/// `src/CLAUDE.md` imports too and whose other import every session holds.
fn first_read_project(budget: Option<usize>) -> (TempDir, Config) {
    let tmp = project();
    let key = budget.map_or(String::new(), |chars| {
        format!("max_first_read_chars = {chars}\n")
    });
    let cfg = load_cfg(&tmp, &common::pinned(&format!("[validate.rules]\n{key}")));
    for (path, text) in [
        ("CLAUDE.md", "root\n@docs/shared.md\n".to_string()),
        ("docs/shared.md", "S".repeat(10)),
        (
            ".claude/rules/broad.md",
            format!("---\npaths: [\"src/**\"]\n---\n{}\n", "B".repeat(100)),
        ),
        (
            ".claude/rules/web.md",
            format!("---\npaths: [\"src/web/**\"]\n---\n{}\n", "W".repeat(50)),
        ),
        ("src/CLAUDE.md", "@web/notes.md\n".into()),
        (
            "src/web/CLAUDE.md",
            "@notes.md\n@../../docs/shared.md\n".into(),
        ),
        ("src/web/notes.md", "N".repeat(20)),
        ("src/web/CLAUDE.local.md", "L".repeat(1000)),
        (".gitignore", "CLAUDE.local.md\n".into()),
        ("src/a.rs", String::new()),
        ("src/b.rs", String::new()),
        ("src/web/c.ts", String::new()),
    ] {
        write(&tmp.path().join(path), &text);
    }
    (tmp, cfg)
}

fn over_first_read(outcome: &harness_core::check::CheckOutcome) -> Vec<(String, String, String)> {
    outcome
        .findings
        .iter()
        .filter(|f| f.slug == "first-read-over-budget")
        .map(|f| {
            (
                f.location.path.to_str().unwrap().to_string(),
                f.message.clone(),
                f.hint.clone().unwrap(),
            )
        })
        .collect()
}

/// Every file over the budget is one finding, located at the heaviest read:
/// a load counted as the always-loaded budget counts a member — imports
/// followed, a file already in every session or already brought in by the
/// read counted once, a developer's `CLAUDE.local.md` not at all — and each
/// contributor named with how many project files load it.
#[test]
fn first_read_budget_reports_the_files_over_it_with_their_contributors() {
    let (tmp, cfg) = first_read_project(Some(200));
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(outcome.run.contains(&"first-read".to_string()));
    let over = over_first_read(&outcome);
    assert_eq!(over.len(), 1, "{over:#?}");
    let (at, message, hint) = &over[0];
    assert_eq!(*at, tmp.path().join("src/web/CLAUDE.md").to_str().unwrap());
    assert_eq!(
        message,
        "a first read of 3 of 12 project files puts more than max_first_read_chars=200 \
         characters in the session, up to 244 for `src/web/CLAUDE.md`: 30 from every session \
         and 214 the read brings in"
    );
    assert_eq!(
        hint,
        "largest contributors to the reads over it: `.claude/rules/broad.md` 100, in 3 of \
         them, reaching 6 of 12 project files (50%); `src/web/CLAUDE.md` 51, in 3 of them, \
         reaching 3 of 12 project files (25%); `.claude/rules/web.md` 50, in 3 of them, \
         reaching 3 of 12 project files (25%); `src/CLAUDE.md` 33, in 3 of them, reaching 6 of \
         12 project files (50%); the always-loaded set 30, in every one (`harnex validate \
         always-loaded` lists it). Narrow the `paths:` of a rule that reaches most files to \
         the files it governs, split a large rule or memory file so a read brings in only what \
         applies, or cut what loads in every session. Move or delete whole statements: one \
         shortened to fit costs every reader its meaning"
    );

    let (tmp, cfg) = first_read_project(Some(162));
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    let over = over_first_read(&outcome);
    assert_eq!(over.len(), 1, "{over:#?}");
    assert!(
        over[0]
            .1
            .starts_with("a first read of 6 of 12 project files"),
        "{over:#?}"
    );
    // Ranked by what each adds across the reads over the budget: the six
    // under `src` carry `src/CLAUDE.md`, only the three under `src/web` the
    // larger `src/web/CLAUDE.md`.
    assert!(
        over[0].2.starts_with(
            "largest contributors to the reads over it: `.claude/rules/broad.md` 100, in 6 of \
             them, reaching 6 of 12 project files (50%); `src/CLAUDE.md` 33, in 6 of them"
        ),
        "{over:#?}"
    );

    let (tmp, cfg) = first_read_project(Some(244));
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(outcome.run.contains(&"first-read".to_string()));
    assert!(over_first_read(&outcome).is_empty(), "{outcome:#?}");
}

#[test]
fn first_read_budget_measures_nothing_without_its_key() {
    let (tmp, cfg) = first_read_project(None);
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(over_first_read(&outcome).is_empty());
    assert!(
        outcome
            .skipped
            .iter()
            .any(|s| s.slug == "first-read" && s.reason.contains("max_first_read_chars")),
        "{:#?}",
        outcome.skipped
    );
}

/// `tmp` held to both budgets, graded from `base`.
fn graded_from(tmp: &TempDir, base: &str) -> Config {
    load_cfg(
        tmp,
        &common::pinned(&format!(
            "[validate]\nbudget_base = {base:?}\n[validate.always_loaded]\nmax_chars = 20\n\
             [validate.rules]\nmax_first_read_chars = 100\n"
        )),
    )
}

fn run_git(root: &Path, args: &[&str]) {
    let status = common::git(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// Everything under `root` committed, and `trunk` left there.
fn commit_trunk(root: &Path) {
    run_git(root, &["add", "--all"]);
    run_git(root, &["commit", "-qm", "base"]);
    run_git(root, &["branch", "trunk"]);
}

fn over_budget(cfg: &Config, root: &Path) -> Vec<(String, Severity, String)> {
    let outcome = ProjectChecker::new(cfg, root).run().unwrap();
    outcome
        .findings
        .into_iter()
        .filter(|f| f.slug.ends_with("-over-budget"))
        .map(|f| (f.slug, f.severity, f.message))
        .collect()
}

/// A rule can name what lies under a linked directory by the link, and a file
/// opened by that name loads it.
#[test]
fn first_read_budget_counts_a_rule_scoped_through_a_linked_directory() {
    let (tmp, cfg) = first_read_project(Some(200));
    write(&tmp.path().join("lib/x.rs"), "");
    std::os::unix::fs::symlink("lib", tmp.path().join("alias")).unwrap();
    write(
        &tmp.path().join(".claude/rules/linked.md"),
        &format!(
            "---\npaths: [\"alias/**/*.rs\"]\n---\n{}\n",
            "R".repeat(5000)
        ),
    );
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    let over = over_first_read(&outcome);
    let heaviest = tmp.path().join("alias/x.rs");
    assert_eq!(over[0].0, heaviest.to_str().unwrap(), "{over:#?}");
}

/// The severities of both budgets' findings, the one every session holds
/// first.
fn budget_severities(cfg: &Config, root: &Path) -> [Option<Severity>; 2] {
    let over = over_budget(cfg, root);
    ["always-loaded-over-budget", "first-read-over-budget"].map(|slug| {
        let found = over.iter().find(|(found, ..)| found == slug);
        found.map(|(_, severity, _)| *severity)
    })
}

const ADVISORY: [Option<Severity>; 2] = [Some(Severity::Minor); 2];
const GATING: [Option<Severity>; 2] = [Some(Severity::Major); 2];

/// A project over both budgets before it declared them: what it already held
/// is advisory, and only what its work adds gates.
#[test]
fn a_budget_base_gates_growth_and_reports_what_was_already_over() {
    let (tmp, _) = first_read_project(None);
    let root = tmp.path();
    let config = |base: &str| graded_from(&tmp, base);
    let cfg = config("trunk");
    commit_trunk(root);
    let git = |args: &[&str]| run_git(root, args);
    let graded = |cfg: &Config| over_budget(cfg, root);
    let severities = || -> Vec<(String, Severity)> {
        graded(&cfg)
            .into_iter()
            .map(|(slug, s, _)| (slug, s))
            .collect()
    };
    let (always, first_read) = (
        "always-loaded-over-budget".to_string(),
        "first-read-over-budget".to_string(),
    );
    let advisory = vec![
        (always.clone(), Severity::Minor),
        (first_read.clone(), Severity::Minor),
    ];
    assert_eq!(severities(), advisory);

    // A file added under a rule that already reached its place, the rule's
    // text unchanged, is no growth.
    write(&root.join("src/web/new.ts"), "");
    write(&root.join("src/moved/a.rs"), "");
    assert_eq!(severities(), advisory);

    // A rule widened onto files it did not reach grows their reads alone.
    let web = root.join(".claude/rules/web.md");
    let narrow = std::fs::read_to_string(&web).unwrap();
    write(&web, &narrow.replace("src/web/**", "src/**"));
    let (_, severity, message) = graded(&cfg).remove(0);
    assert_eq!(severity, Severity::Major);
    assert!(
        message.starts_with("a first read of 4 of 14 project files")
            && message.contains(", and more than at `trunk`"),
        "{message}"
    );
    write(&web, &narrow);

    // What every session holds is in every read, so growing it grows all.
    write(&root.join("CLAUDE.md"), "root, longer\n@docs/shared.md\n");
    git(&["commit", "-qam", "grow"]);
    let grown = graded(&cfg);
    assert!(
        grown.iter().all(|(_, s, _)| *s == Severity::Major),
        "{grown:?}"
    );
    assert!(
        grown[0]
            .2
            .contains("over max_chars=20, and over the 30 held at `trunk`"),
        "{grown:?}"
    );

    let missing = ProjectChecker::new(&config("absent"), root).run();
    assert_eq!(
        missing.unwrap_err().code(),
        harness_core::error::ErrorCode::CheckGitFailure,
        "growth from a ref git cannot find is not zero growth"
    );
}

/// What the work dropped, renamed or put in another's place was there when it
/// left, whatever its name, and a link is judged by what it leads to now.
#[test]
fn a_budget_base_holds_what_the_work_has_since_dropped() {
    let tmp = project();
    let root = tmp.path();
    for (path, text) in [
        ("CLAUDE.md", "@package.json\n@old.txt\n@notes\n".to_string()),
        ("package.json", "J".repeat(100)),
        ("old.txt", "O".repeat(100)),
        ("notes", "N".repeat(100)),
        (
            ".claude/rules/real.md",
            format!("---\npaths: [\"real/**\"]\n---\n{}\n", "R".repeat(200)),
        ),
        ("real/impl.ts", String::new()),
    ] {
        write(&root.join(path), &text);
    }
    let cfg = graded_from(&tmp, "trunk");
    commit_trunk(root);

    write(&root.join("CLAUDE.md"), "@new.txt\n@notes/a.txt\n");
    fs::rename(root.join("old.txt"), root.join("new.txt")).unwrap();
    fs::rename(root.join("notes"), root.join("a.txt")).unwrap();
    fs::create_dir(root.join("notes")).unwrap();
    fs::rename(root.join("a.txt"), root.join("notes/a.txt")).unwrap();
    std::os::unix::fs::symlink("real/impl.ts", root.join("alias.ts")).unwrap();
    assert_eq!(budget_severities(&cfg, root), ADVISORY);

    write(&root.join("new.txt"), &"O".repeat(250));
    assert_eq!(budget_severities(&cfg, root), GATING);
}

/// The past is what the commit holds, not what this checkout's filters would
/// write of it.
#[test]
fn a_budget_base_reads_no_past_through_a_filter() {
    let tmp = project();
    let root = tmp.path();
    write(&root.join("CLAUDE.md"), &"C".repeat(150));
    let cfg = graded_from(&tmp, "trunk");
    commit_trunk(root);
    run_git(
        root,
        &["config", "filter.pad.smudge", "cat; printf %0500d 0"],
    );
    write(&root.join(".gitattributes"), "CLAUDE.md filter=pad\n");
    write(&root.join("CLAUDE.md"), &"C".repeat(300));
    assert_eq!(budget_severities(&cfg, root), GATING);
}

/// An exclude names a file by its absolute path, so the past is excluded as it
/// would be where the project lies.
#[test]
fn a_budget_base_excludes_by_the_project_s_own_path() {
    let tmp = project();
    let root = tmp.path();
    let top = root.canonicalize().unwrap();
    let named = format!("**/{}/EXCLUDED.md", top.file_name().unwrap().display());
    write(
        &root.join(".claude/settings.json"),
        &serde_json::json!({
            "claudeMdExcludes": [top.join(".claude/rules/excluded.md"), named]
        })
        .to_string(),
    );
    write(&root.join(".claude/rules/excluded.md"), &"E".repeat(500));
    write(&root.join("EXCLUDED.md"), &"E".repeat(500));
    write(
        &root.join("CLAUDE.md"),
        &format!("@EXCLUDED.md\n{}", "C".repeat(150)),
    );
    let cfg = graded_from(&tmp, "trunk");
    commit_trunk(root);
    assert_eq!(budget_severities(&cfg, root), ADVISORY);
    write(
        &root.join("CLAUDE.md"),
        &format!("@EXCLUDED.md\n{}", "C".repeat(300)),
    );
    assert_eq!(budget_severities(&cfg, root), GATING);
}

/// A past no reader can measure fails the run: passed over, it would let
/// growth through, and the configuration named a ref to answer from.
#[test]
fn a_past_that_cannot_be_measured_fails_the_run() {
    let refused = |cfg: &Config, root: &Path| -> String {
        let error = ProjectChecker::new(cfg, root).run().unwrap_err();
        assert_eq!(
            error.code(),
            harness_core::error::ErrorCode::CheckGitFailure
        );
        error.to_string()
    };

    let tmp = project();
    let root = tmp.path();
    let rule = root.join(".claude/rules/src.md");
    write(&root.join("src/a.ts"), "");
    write(&rule, "---\npaths: {a: 1}\n---\nrule\n");
    let cfg = graded_from(&tmp, "trunk");
    commit_trunk(root);
    write(
        &rule,
        &format!("---\npaths: [\"src/**\"]\n---\n{}\n", "S".repeat(150)),
    );
    let message = refused(&cfg, root);
    assert!(
        message.contains("left `trunk` cannot be measured")
            && message.contains(": .claude/rules/src.md: "),
        "{message}"
    );
    // The way out it names.
    run_git(root, &["commit", "-qam", "correct the rule"]);
    run_git(root, &["tag", "corrected"]);
    let corrected = graded_from(&tmp, "corrected");
    assert_eq!(
        budget_severities(&corrected, root),
        [None, Some(Severity::Minor)]
    );

    // A shallow clone, whose missing history git reports in silence.
    run_git(root, &["commit", "-qam", "more", "--allow-empty"]);
    let url = format!("file://{}", root.display());
    let clones = TempDir::new().unwrap();
    let clone = clones.path().join("shallow");
    let fetch = [
        "clone",
        "-q",
        "--no-single-branch",
        "--depth",
        "1",
        &url,
        "shallow",
    ];
    run_git(clones.path(), &fetch);
    let shallow = graded_from(&tmp, "origin/trunk");
    let message = refused(&shallow, &clone);
    assert!(
        message.contains("shallow") && message.contains("git fetch --unshallow"),
        "{message}"
    );
}

/// A partial clone answers from what it holds: a blob no budget reads is not
/// missed, and one a budget does read is refused rather than fetched.
#[test]
fn a_budget_base_fetches_nothing() {
    let tmp = project();
    let root = tmp.path();
    write(&root.join("CLAUDE.md"), &"C".repeat(150));
    write(&root.join("docs/guide.md"), "before\n");
    let cfg = graded_from(&tmp, "origin/trunk");
    commit_trunk(root);
    run_git(root, &["config", "uploadpack.allowFilter", "true"]);
    write(&root.join("docs/guide.md"), "after\n");
    run_git(root, &["commit", "-qam", "a file no budget reads"]);
    let url = format!("file://{}", root.display());
    let clones = TempDir::new().unwrap();
    let cloned = |name: &str| {
        let filtered = ["clone", "-q", "--filter=blob:none", &url, name];
        run_git(clones.path(), &filtered);
        clones.path().join(name)
    };
    assert_eq!(budget_severities(&cfg, &cloned("unread")), ADVISORY);

    write(&root.join("CLAUDE.md"), &"C".repeat(300));
    run_git(root, &["commit", "-qam", "grow"]);
    let clone = cloned("read");
    let missing = || {
        let listed = common::git(&clone)
            .args(["rev-list", "--objects", "--all", "--missing=print"])
            .output()
            .unwrap();
        String::from_utf8(listed.stdout)
            .unwrap()
            .matches('?')
            .count()
    };
    let before = missing();
    let error = ProjectChecker::new(&cfg, &clone).run().unwrap_err();
    assert!(
        error.to_string().contains("`CLAUDE.md`") && error.to_string().contains("--refetch"),
        "{error}"
    );
    assert_eq!((before, missing()), (2, 2));
}

#[test]
fn check_sorts_findings_by_severity_then_slug_then_path() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    // Generate mixed-severity findings
    write(&tmp.path().join(".claude/rules/x.md"), "# no frontmatter\n"); // Major: rule-missing-paths-frontmatter
    write(
        &tmp.path().join(".claude/skills/deploy/SKILL.md"),
        "---\nname: deploy\ndescription: Deploy and submit changes\n---\nBody\n",
    ); // Minor: skill-side-effect-no-disable
    write(
        &tmp.path().join(".claude/settings.json"),
        r#"{"permissions":{"deny":["Bash(sudo *)"]}}"#,
    );

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    // Verify monotonic non-decreasing severity rank
    let ranks: Vec<u8> = outcome
        .findings
        .iter()
        .map(|f| match f.severity {
            harness_core::envelope::Severity::Blocker => 0,
            harness_core::envelope::Severity::Major => 1,
            harness_core::envelope::Severity::Minor => 2,
            harness_core::envelope::Severity::Info => 3,
        })
        .collect();
    for w in ranks.windows(2) {
        assert!(w[0] <= w[1], "sort violated: {ranks:?}");
    }
}

#[test]
fn since_filter_excludes_unchanged_files_when_git_unavailable() {
    // When git isn't available or path is bogus, since spawn returns
    // CheckGitFailure. We assert the error path triggers, exercising
    // the `--since` code branch without needing a real git repo.
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    let result = ProjectChecker::new(&cfg, tmp.path())
        .with_since("nonexistent-ref-12345")
        .run();
    // Either git is absent (spawn failure) or git rejects the ref
    // (also CheckGitFailure with non-zero status). Both surface as
    // CheckGitFailure.
    let err = match result {
        Ok(_) => panic!("expected error from bogus --since ref"),
        Err(e) => e,
    };
    assert_eq!(err.code(), harness_core::error::ErrorCode::CheckGitFailure);
}

#[test]
fn files_scanned_counts_only_passing_filter() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    write(
        &tmp.path().join(".claude/rules/a.md"),
        "---\npaths: [\"x\"]\n---\n",
    );
    write(
        &tmp.path().join(".claude/rules/b.md"),
        "---\npaths: [\"y\"]\n---\n",
    );
    write(
        &tmp.path().join(".claude/settings.json"),
        r#"{"permissions":{"deny":["Bash(sudo *)"]}}"#,
    );
    write(&tmp.path().join("CLAUDE.md"), "x\n");

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    // 2 rules (a, b) + 1 settings + 3 evidence (CLAUDE.md + a.md + b.md) = 6
    assert!(
        outcome.files_scanned >= 5,
        "files_scanned = {}",
        outcome.files_scanned
    );
}

#[test]
fn check_reports_a_governs_truth_that_no_longer_exists() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    std::fs::create_dir_all(tmp.path().join("src")).unwrap();
    write(
        &tmp.path().join(".claude/rules/naming.md"),
        "---\npaths: [\"src/**\"]\ngoverns:\n  concept: naming\n  live_truth:\n    - src\n    - vanished/registry.rs\n---\n# Naming\n",
    );
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    let truth_missing: Vec<_> = outcome
        .findings
        .iter()
        .filter(|f| f.slug == "governs-truth-missing")
        .collect();
    assert_eq!(truth_missing.len(), 1, "{:?}", outcome.findings);
    assert!(truth_missing[0].message.contains("vanished/registry.rs"));
}

/// A rule's two readings part only on a file the project has: `docs/**` is
/// clean while `docs` sits at the root, and reported once a nested `docs`
/// directory gives the dropped `/**` a file the glob as written leaves out.
#[test]
fn check_reports_paths_whose_readings_part_on_a_project_file() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    write(
        &tmp.path().join(".claude/rules/docs.md"),
        "---\npaths: [\"docs/**\"]\n---\n# Docs\n",
    );
    write(&tmp.path().join("docs/a.md"), "");
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(outcome.run.contains(&"paths-reading".to_string()));
    assert!(
        outcome
            .findings
            .iter()
            .all(|f| f.slug != "paths-reading-differs"),
        "{:#?}",
        outcome.findings
    );

    write(&tmp.path().join("apps/web/docs/b.md"), "");
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    let parted: Vec<_> = outcome
        .findings
        .iter()
        .filter(|f| f.slug == "paths-reading-differs")
        .collect();
    assert_eq!(parted.len(), 1, "{:#?}", outcome.findings);
    assert!(parted[0].message.contains("`apps/web/docs/b.md`"));
    assert!(!parted[0].severity.fails_gate());
}

/// git lists a submodule as its gitlink and an untracked nested repository as
/// its directory; neither is a file a rule applies to.
#[test]
fn paths_reading_reads_files_and_not_a_submodule_or_a_nested_repository() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    write(
        &tmp.path().join(".claude/rules/vendored.md"),
        "---\npaths: [\"vendor/**\", \"nested/**\"]\n---\n# Vendored\n",
    );
    std::fs::create_dir(tmp.path().join("vendor")).unwrap();
    let gitlink = common::git(tmp.path())
        .args([
            "update-index",
            "--add",
            "--cacheinfo",
            "160000,0123456789abcdef0123456789abcdef01234567,vendor",
        ])
        .status()
        .unwrap();
    assert!(gitlink.success());
    write(&tmp.path().join("nested/a.md"), "");
    let nested = common::git(&tmp.path().join("nested"))
        .args(["init", "-q"])
        .status()
        .unwrap();
    assert!(nested.success());
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(outcome.run.contains(&"paths-reading".to_string()));
    assert!(
        outcome
            .findings
            .iter()
            .all(|f| f.slug != "paths-reading-differs"),
        "{:#?}",
        outcome.findings
    );
}

#[test]
fn paths_reading_is_unmeasured_where_git_cannot_list_the_project() {
    let tmp = TempDir::new().unwrap();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    let rule = tmp.path().join(".claude/rules/docs.md");
    // No value drops a `/**`, so no reading can part and nothing is listed.
    write(&rule, "---\npaths: [\"docs/*.md\"]\n---\n");
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(
        outcome.run.contains(&"paths-reading".to_string()),
        "{:#?}",
        outcome.skipped
    );

    write(&rule, "---\npaths: [\"docs/**\"]\n---\n");
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(!outcome.run.contains(&"paths-reading".to_string()));
    assert!(
        outcome
            .skipped
            .iter()
            .any(|s| s.slug == "paths-reading" && s.reason.contains("unlisted")),
        "{:#?}",
        outcome.skipped
    );
}

/// Each piece of a rule's `paths:` that reaches no project file under any
/// reading is named, advisory; a piece reaching one, a `!` glob, a rule
/// without `paths:` and a file `.gitignore` keeps out of the project are not
/// counted for one.
#[test]
fn check_names_each_paths_entry_that_reaches_no_project_file() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    write(
        &tmp.path().join(".claude/rules/web.md"),
        "---\npaths: [\"SRC/**/*.ts\", \"src/\", \"lib/**\", \"!src/gen/**\"]\n---\n# Web\n",
    );
    write(
        &tmp.path().join(".claude/rules/docs.md"),
        "---\npaths: \"docs/*.md, notes/{a,b}.md\"\n---\n# Docs\n",
    );
    write(
        &tmp.path().join(".claude/rules/constitution.md"),
        "# Always\n",
    );
    write(&tmp.path().join("src/a.ts"), "");
    write(&tmp.path().join("docs/x.md"), "");
    write(&tmp.path().join(".gitignore"), "lib/\n");
    write(&tmp.path().join("lib/a.rs"), "");
    let unmatched = |outcome: &harness_core::check::CheckOutcome| -> Vec<(String, String)> {
        outcome
            .findings
            .iter()
            .filter(|f| f.slug == "rule-paths-unmatched")
            .inspect(|f| assert!(!f.severity.fails_gate(), "{f:?}"))
            .map(|f| {
                let rule = f.location.path.strip_prefix(tmp.path()).unwrap();
                (rule.to_str().unwrap().to_string(), f.message.clone())
            })
            .collect()
    };

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(outcome.run.contains(&"paths-reach".to_string()));
    let reported = unmatched(&outcome);
    assert_eq!(reported.len(), 2, "{reported:#?}");
    assert!(reported[0].0.ends_with("docs.md"));
    assert!(
        reported[0].1.contains("`notes/{a,b}.md`"),
        "{}",
        reported[0].1
    );
    assert!(reported[1].0.ends_with("web.md"));
    assert!(reported[1].1.contains("`lib/**`"), "{}", reported[1].1);

    write(&tmp.path().join(".gitignore"), "");
    write(&tmp.path().join("notes/b.md"), "");
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(unmatched(&outcome).is_empty(), "{:#?}", outcome.findings);

    std::os::unix::fs::symlink("src", tmp.path().join("app")).unwrap();
    write(
        &tmp.path().join(".claude/rules/web.md"),
        "---\npaths: [\"app/*.ts\", \"app/*.rs\"]\n---\n# Web\n",
    );
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    let reported = unmatched(&outcome);
    assert_eq!(reported.len(), 1, "{reported:#?}");
    assert!(reported[0].1.contains("`app/*.rs`"), "{}", reported[0].1);
}

#[test]
fn strict_paths_makes_what_the_paths_arms_advise_of_fail() {
    let tmp = project();
    write(
        &tmp.path().join(".claude/rules/docs.md"),
        "---\npaths: [\"plans/*.md\", \"docs/**\"]\n---\n# Docs\n",
    );
    write(&tmp.path().join("docs/a.md"), "");
    write(&tmp.path().join("apps/docs/b.md"), "");
    let refused = |validate: &str| -> Vec<String> {
        let cfg = load_cfg(&tmp, &format!("{validate}\n{}", minimal_config_toml()));
        let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
        let gating = outcome
            .findings
            .into_iter()
            .filter(|f| f.severity.fails_gate());
        gating.map(|finding| finding.slug).collect()
    };
    assert!(refused("").is_empty());
    assert_eq!(
        refused("[validate]\nstrict_paths = true"),
        ["paths-reading-differs", "rule-paths-unmatched"]
    );
}

/// The governs arm ignores `--since`: the defect is created by a change to a
/// declared truth, not to the rule that declares it, so a diff-windowed rule
/// filter would read a deleted truth as nothing-to-check.
#[test]
fn governs_truth_missing_survives_a_since_window_that_excludes_the_rule() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    std::fs::create_dir_all(tmp.path().join("src")).unwrap();
    write(&tmp.path().join("src/registry.rs"), "// truth\n");
    write(
        &tmp.path().join(".claude/rules/naming.md"),
        "---\npaths: [\"src/**\"]\ngoverns:\n  concept: naming\n  live_truth: src/registry.rs\n---\n",
    );
    let git = |args: &[&str]| {
        let out = common::git(tmp.path())
            .args(args)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "base"]);
    std::fs::remove_file(tmp.path().join("src/registry.rs")).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "delete the declared truth, rule untouched"]);

    let outcome = ProjectChecker::new(&cfg, tmp.path())
        .with_since("HEAD~1")
        .run()
        .unwrap();
    assert!(
        outcome
            .findings
            .iter()
            .any(|f| f.slug == "governs-truth-missing"),
        "windowed check missed the vanished truth: {:?}",
        outcome.findings
    );
}

/// The advisory arm holds a declared measurement's basis fresh: undeclared
/// evidence never passes as clean, and an unattended run downgrades exactly
/// the entries whose re-measurement is not clearable in one sitting.
#[test]
fn check_gates_advisory_staleness_by_context() {
    let tmp = project();
    let toml = format!(
        "{}\n[[evidence.advisories]]\nid = \"contrast\"\ninputs = [\"styles\"]\n",
        minimal_config_toml()
    );
    let cfg = load_cfg(&tmp, &toml);
    std::fs::create_dir_all(tmp.path().join("styles")).unwrap();
    write(&tmp.path().join("styles/a.css"), "a { color: red }\n");

    let unmeasured = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(
        unmeasured
            .findings
            .iter()
            .any(|f| f.slug == "advisory-unmeasured"),
        "{:?}",
        unmeasured.findings
    );

    harness_core::evidence::advisory::record(
        tmp.path(),
        cfg.evidence.as_ref().unwrap(),
        "contrast",
        serde_json::Value::Null,
    )
    .unwrap();
    assert!(
        ProjectChecker::new(&cfg, tmp.path())
            .run()
            .unwrap()
            .findings
            .is_empty()
    );

    write(&tmp.path().join("styles/a.css"), "a { color: blue }\n");
    let severity_of = |checker: ProjectChecker| {
        checker
            .run()
            .unwrap()
            .findings
            .iter()
            .find(|f| f.slug == "advisory-stale-input")
            .map(|f| f.severity)
            .unwrap()
    };
    assert_eq!(
        severity_of(ProjectChecker::new(&cfg, tmp.path())),
        harness_core::envelope::Severity::Major
    );
    assert_eq!(
        severity_of(ProjectChecker::new(&cfg, tmp.path()).with_unattended()),
        harness_core::envelope::Severity::Minor
    );
}

fn evidence_config() -> String {
    common::pinned(
        r#"
[evidence]

[validate.rules]
max_lines = 200
[validate.skills]
[validate.agents]
[validate.output_styles]
"#,
    )
}

#[test]
fn evidence_rechecks_unchanged_claims_when_their_target_changes() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &evidence_config());
    let source = tmp.path().join("src/api.rs");
    write(&source, "pub fn load() {}\n");
    write(
        &tmp.path().join("CLAUDE.md"),
        "Owner: [file: src/api.rs :: fn load].\n",
    );
    for args in [
        vec!["add", "."],
        vec![
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "base",
        ],
    ] {
        assert!(
            common::git(tmp.path())
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let check = ProjectChecker::new(&cfg, tmp.path()).with_since("HEAD");
    assert!(check.run().unwrap().findings.is_empty());

    write(&source, "pub fn renamed() {}\n");
    let broken = check.run().unwrap();
    assert!(
        broken
            .findings
            .iter()
            .any(|f| f.slug == "evidence-claim-unresolved")
    );

    write(&source, "pub fn load() {}\npub fn added() {}\n");
    assert!(check.run().unwrap().findings.is_empty());
}

#[test]
fn a_changed_config_revalidates_unchanged_surfaces_from_its_own_root() {
    for directory in ["", "apps/web"] {
        let tmp = project();
        let root = tmp.path().join(directory);
        let config = root.join("harness.toml");
        let policy = |reject| {
            common::pinned(&format!(
                "[validate.skills]\nreject_unknown_keys = {reject}\n"
            ))
        };
        write(&config, &policy(false));
        write(
            &root.join(".claude/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Review code\nmisspelled: true\n---\nReview\n",
        );
        for args in [
            vec!["add", "."],
            vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-qm",
                "base",
            ],
        ] {
            assert!(
                common::git(tmp.path())
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        write(&config, &policy(true));
        let cfg = Config::load_from(&config).unwrap();
        let outcome = ProjectChecker::new(&cfg, &root)
            .with_since("HEAD")
            .run()
            .unwrap();
        assert!(
            outcome
                .findings
                .iter()
                .any(|f| f.slug == "skill-unknown-frontmatter-key"),
            "{directory}: {outcome:?}"
        );
    }
}

#[test]
fn an_untracked_config_revalidates_existing_surfaces_even_when_ignored() {
    for ignored in [false, true] {
        let tmp = project();
        write(
            &tmp.path().join(".claude/skills/review/SKILL.md"),
            "---\nname: review\ndescription: Review code\nmisspelled: true\n---\nReview\n",
        );
        if ignored {
            write(&tmp.path().join(".gitignore"), "harness.toml\n");
        }
        for args in [
            vec!["add", "."],
            vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-qm",
                "base",
            ],
        ] {
            assert!(
                common::git(tmp.path())
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let cfg = load_cfg(
            &tmp,
            &common::pinned("[validate.skills]\nreject_unknown_keys=true\n"),
        );
        let outcome = ProjectChecker::new(&cfg, tmp.path())
            .with_since("HEAD")
            .run()
            .unwrap();
        assert!(
            outcome
                .findings
                .iter()
                .any(|f| f.slug == "skill-unknown-frontmatter-key")
        );
    }
}

/// The path each `evidence-claim-unresolved` finding names, after `no/such/`.
fn cited(outcome: &harness_core::check::CheckOutcome) -> Vec<String> {
    let mut cited: Vec<String> = outcome
        .findings
        .iter()
        .filter(|f| f.slug == "evidence-claim-unresolved")
        .filter_map(|f| {
            f.message
                .split('\'')
                .nth(1)
                .map(|path| path.trim_start_matches("no/such/").to_string())
        })
        .collect();
    cited.sort();
    cited
}

#[test]
fn check_reads_a_claim_from_every_shape_validated_surface() {
    // Each surface carries a claim into a file that does not exist, so the
    // finding names the surface that was read. A surface `run` validates for
    // shape and this list does not read is the silence this test exists for:
    // add a validator, and its glob has to appear in `run_evidence` too.
    let tmp = project();
    write(&tmp.path().join("harness.toml"), &evidence_config());
    write(
        &tmp.path().join("CLAUDE.md"),
        "Owner: [file: no/such/root.rs:1].\n",
    );
    write(
        &tmp.path().join("crates/x/CLAUDE.md"),
        "Owner: [file: no/such/nested.rs:1].\n",
    );
    write(
        &tmp.path().join(".claude/rules/r.md"),
        "---\npaths: [\"src/**\"]\n---\n\nOwner: [file: no/such/rule.rs:1].\n",
    );
    write(
        &tmp.path().join(".claude/skills/s/SKILL.md"),
        "---\nname: s\ndescription: d\n---\n\nOwner: [file: no/such/skill.rs:1].\n",
    );
    write(
        &tmp.path().join(".claude/agents/a.md"),
        "---\nname: a\ndescription: d\n---\n\nOwner: [file: no/such/agent.rs:1].\n",
    );
    write(
        &tmp.path().join(".claude/output-styles/o.md"),
        "---\nname: o\ndescription: d\n---\n\nOwner: [file: no/such/style.rs:1].\n",
    );
    let cfg = Config::load_from(&tmp.path().join("harness.toml")).unwrap();
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert_eq!(
        cited(&outcome)
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [
            "agent.rs",
            "nested.rs",
            "root.rs",
            "rule.rs",
            "skill.rs",
            "style.rs"
        ],
        "{:#?}",
        outcome.findings
    );
}

#[test]
fn a_claude_md_the_project_ignores_is_not_its_own_and_one_it_tracks_is() {
    // A vendored package ships a CLAUDE.md whose paths mean nothing here; the
    // project's ignore rules are what say it is not the project's. Committing
    // one anyway makes it the project's, and its claims resolve like any
    // other from the project root — that is the boundary, and it is not a
    // heuristic about directory names.
    let tmp = project();
    write(&tmp.path().join("harness.toml"), &evidence_config());
    write(&tmp.path().join(".gitignore"), "vendor/\n");
    write(&tmp.path().join("CLAUDE.md"), "root\n");
    write(
        &tmp.path().join("vendor/pkg/CLAUDE.md"),
        "Owner: [file: no/such/ignored.rs:1].\n",
    );
    write(
        &tmp.path().join("vendor/kept/CLAUDE.md"),
        "Owner: [file: no/such/tracked.rs:1].\n",
    );
    let status = common::git(tmp.path())
        .args(["add", "-f", "vendor/kept/CLAUDE.md"])
        .status()
        .unwrap();
    assert!(status.success());
    let cfg = Config::load_from(&tmp.path().join("harness.toml")).unwrap();
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert_eq!(cited(&outcome), ["tracked.rs"], "{:#?}", outcome.findings);
}

#[test]
fn a_changed_file_named_outside_ascii_is_still_in_the_since_window() {
    // `git diff --name-only` quotes a path outside ASCII as octal escapes
    // unless asked not to, so a changed `한글.md` never equalled the candidate
    // the gate discovered: a windowed run scanned nothing and reported clean.
    let tmp = project();
    write(&tmp.path().join("harness.toml"), &evidence_config());
    write(&tmp.path().join("CLAUDE.md"), "root\n");
    let rule = tmp.path().join(".claude/rules/한글.md");
    write(&rule, "---\npaths: [\"src/**\"]\n---\n\nbase\n");
    for args in [
        vec!["add", "harness.toml", "CLAUDE.md", ".claude"],
        vec![
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "commit",
            "-qm",
            "base",
        ],
    ] {
        assert!(
            common::git(tmp.path())
                .args(&args)
                .status()
                .unwrap()
                .success()
        );
    }
    write(
        &rule,
        "---\npaths: false\n---\n\nOwner: [file: no/such/korean.rs:1].\n",
    );
    let cfg = Config::load_from(&tmp.path().join("harness.toml")).unwrap();
    let outcome = ProjectChecker::new(&cfg, tmp.path())
        .with_since("HEAD")
        .run()
        .unwrap();
    assert!(
        outcome
            .findings
            .iter()
            .any(|finding| finding.slug == "rule-paths-invalid"),
        "{outcome:?}"
    );
    assert_eq!(cited(&outcome), ["korean.rs"], "{:#?}", outcome.findings);
}

/// A script nobody can produce again is a defect, whether its deletion is
/// committed or not, and one an install makes is no defect before the install.
#[test]
fn a_hook_whose_script_is_lost_or_cannot_start_is_named() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = project();
    let root = tmp.path();
    let hook = |matcher: &str, command: &str| serde_json::json!({ "matcher": matcher, "hooks": [{ "type": "command", "command": command }] });
    let on_bash = |command: &str| hook("Bash", command);
    let settings = serde_json::json!({ "hooks": {
        "PreToolUse": [
            on_bash("${CLAUDE_PROJECT_DIR}/hooks"),
            on_bash("${CLAUDE_PROJECT_DIR}/hooks/lost.sh"),
            on_bash("${CLAUDE_PROJECT_DIR}/hooks/lost-kept.sh"),
            on_bash("${CLAUDE_PROJECT_DIR}/hooks/lost-personal.sh"),
            on_bash("${CLAUDE_PROJECT_DIR}/hooks/plain.sh"),
            on_bash("${CLAUDE_PROJECT_DIR}/hooks/ready.sh"),
            on_bash("bash ${CLAUDE_PROJECT_DIR}/hooks/read.sh"),
            on_bash("${CLAUDE_PROJECT_DIR}/node_modules/.bin/fmt"),
        ],
        "Stop": [hook("", "${CLAUDE_PROJECT_DIR}/hooks/lost.sh")],
    } });
    write(&root.join(".claude/settings.json"), &settings.to_string());
    write(
        &root.join(".gitignore"),
        "node_modules/\nlost-k*\n!lost-kept.sh\n",
    );
    write(&root.join(".git/info/exclude"), "lost.sh\n");
    let personal = root.join(".git/.gitignore");
    write(&personal, "lost-personal.sh\n");
    run_git(
        root,
        &["config", "core.excludesFile", personal.to_str().unwrap()],
    );
    let lost =
        ["lost.sh", "lost-kept.sh", "lost-personal.sh"].map(|name| root.join("hooks").join(name));
    for script in &lost {
        write(script, "exit 0\n");
    }
    for (name, mode) in [("plain.sh", 0o655), ("read.sh", 0o644), ("ready.sh", 0o755)] {
        let script = root.join("hooks").join(name);
        write(&script, "exit 0\n");
        fs::set_permissions(&script, fs::Permissions::from_mode(mode)).unwrap();
    }
    let cfg = load_cfg(&tmp, &common::pinned(""));
    run_git(root, &["add", "--all", "--force"]);
    run_git(root, &["commit", "-qm", "base"]);
    for script in &lost {
        fs::remove_file(script).unwrap();
    }

    let judged = |checker: ProjectChecker| {
        let outcome = checker.run().unwrap();
        let scripts = outcome.findings.into_iter();
        let mut named: Vec<(String, String)> = scripts
            .filter(|f| f.slug.starts_with("hook-script"))
            .inspect(|f| assert!(f.severity.fails_gate(), "{f:?}"))
            .map(|f| {
                let script = f.message.split('`').nth(1).unwrap();
                let is_run_twice = script == "hooks/lost.sh";
                let hooks = "PreToolUse (Bash), Stop";
                assert_eq!(f.message.ends_with(hooks), is_run_twice, "{f:?}");
                (script.into(), f.slug)
            })
            .collect();
        named.sort();
        let is_unanswered = outcome.skipped.iter().any(|s| s.slug == "hook-scripts");
        (named, is_unanswered)
    };
    let changed = || judged(ProjectChecker::new(&cfg, root).with_since("HEAD"));
    let missing = "hook-script-missing";
    let not_executable = ("hooks/plain.sh", "hook-script-not-executable");
    let named = |scripts: &[(&str, &str)]| -> Vec<(String, String)> {
        let scripts = scripts.iter();
        scripts
            .map(|&(at, slug)| (at.into(), slug.into()))
            .collect()
    };
    let expected = named(&[
        ("hooks", missing),
        ("hooks/lost-kept.sh", missing),
        ("hooks/lost-personal.sh", missing),
        ("hooks/lost.sh", missing),
        not_executable,
    ]);
    assert_eq!(changed(), (expected.clone(), false), "not committed");
    run_git(root, &["commit", "-qam", "drop"]);
    assert_eq!(changed(), (expected, false), "committed");

    // Without git nothing says an absent script is not one a build makes.
    fs::remove_dir_all(root.join(".git")).unwrap();
    let without_git = judged(ProjectChecker::new(&cfg, root));
    assert_eq!(without_git, (named(&[not_executable]), true));
}

#[test]
fn personal_git_excludes_do_not_decide_what_the_project_owns() {
    // A global gitignore listing `CLAUDE.md` is a common habit, and
    // `--exclude-standard` read it: an untracked memory file vanished from
    // the set on one machine and not another, for the same commit. Only the
    // project's own ignore files decide; `.git/info/exclude` stands in for
    // the personal layer here because it is per-clone and not per-project.
    let tmp = project();
    write(&tmp.path().join("harness.toml"), &evidence_config());
    write(&tmp.path().join(".git/info/exclude"), "CLAUDE.md\n");
    write(
        &tmp.path().join("CLAUDE.md"),
        "Owner: [file: no/such/root.rs:1].\n",
    );
    write(
        &tmp.path().join("crates/x/CLAUDE.md"),
        "Owner: [file: no/such/nested.rs:1].\n",
    );
    let cfg = Config::load_from(&tmp.path().join("harness.toml")).unwrap();
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert_eq!(
        cited(&outcome),
        ["nested.rs", "root.rs"],
        "{:#?}",
        outcome.findings
    );
}

#[test]
fn a_config_below_the_git_top_level_still_sees_its_changed_files() {
    // A monorepo keeps `apps/web/harness.toml`. `git diff --name-only` spells
    // a change from the repository root and the candidates are spelled from
    // the config's directory, so a windowed run matched nothing and reported
    // clean over two broken claims.
    let tmp = project();
    let web = tmp.path().join("apps/web");
    write(&web.join("harness.toml"), &evidence_config());
    write(&web.join("CLAUDE.md"), "base\n");
    write(
        &web.join(".claude/rules/r.md"),
        "---\npaths: [\"src/**\"]\n---\n\nbase\n",
    );
    for args in [
        vec!["add", "apps"],
        vec![
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "commit",
            "-qm",
            "base",
        ],
    ] {
        assert!(
            common::git(tmp.path())
                .args(&args)
                .status()
                .unwrap()
                .success()
        );
    }
    write(
        &web.join("CLAUDE.md"),
        "Owner: [file: no/such/root.rs:1].\n",
    );
    write(
        &web.join(".claude/rules/r.md"),
        "---\npaths: false\n---\n\nOwner: [file: no/such/rule.rs:1].\n",
    );
    let cfg = Config::load_from(&web.join("harness.toml")).unwrap();
    let outcome = ProjectChecker::new(&cfg, &web)
        .with_since("HEAD")
        .run()
        .unwrap();
    assert!(
        outcome
            .findings
            .iter()
            .any(|finding| finding.slug == "rule-paths-invalid"),
        "{outcome:?}"
    );
    assert_eq!(
        cited(&outcome),
        ["root.rs", "rule.rs"],
        "{:#?}",
        outcome.findings
    );
}

#[test]
fn the_runtimes_own_exclude_list_is_honored() {
    // `claudeMdExcludes` is the runtime's list of memory files it never loads,
    // matched against the absolute path — a vendored example's paths would
    // otherwise be a Blocker about a file the runtime never reads, and a
    // relative pattern excludes nothing, so the file it names still loads and
    // its claims still count. A developer's local settings are theirs: the
    // same tree gets the same verdict wherever it is checked.
    let tmp = project();
    write(&tmp.path().join("harness.toml"), &evidence_config());
    write(
        &tmp.path().join(".claude/settings.json"),
        "{\"claudeMdExcludes\": [\"examples/**/CLAUDE.md\", \"**/vendor/**/CLAUDE.md\", \
         \"**/.claude/rules/generated.md\"]}\n",
    );
    write(
        &tmp.path().join(".claude/settings.local.json"),
        "{\"claudeMdExcludes\": [\"**/crates/**/CLAUDE.md\"]}\n",
    );
    write(
        &tmp.path().join("CLAUDE.md"),
        "Owner: [file: no/such/root.rs:1].\n",
    );
    write(
        &tmp.path().join("examples/demo/CLAUDE.md"),
        "Owner: [file: no/such/example.rs:1].\n",
    );
    write(
        &tmp.path().join("vendor/pkg/CLAUDE.md"),
        "Owner: [file: no/such/vendor.rs:1].\n",
    );
    write(
        &tmp.path().join(".claude/rules/generated.md"),
        "Owner: [file: no/such/generated.rs:1].\n",
    );
    write(
        &tmp.path().join("crates/x/CLAUDE.md"),
        "Owner: [file: no/such/nested.rs:1].\n",
    );
    let cfg = Config::load_from(&tmp.path().join("harness.toml")).unwrap();
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert_eq!(
        cited(&outcome),
        ["example.rs", "nested.rs", "root.rs"],
        "{:#?}",
        outcome.findings
    );
}

#[test]
fn an_agents_md_is_read_where_the_runtime_reads_it() {
    let tmp = project();
    write(&tmp.path().join("harness.toml"), &evidence_config());
    write(
        &tmp.path().join("AGENTS.md"),
        "Owner: [file: no/such/agents.rs:1].\n",
    );
    write(
        &tmp.path().join("pkg/AGENTS.md"),
        "Owner: [file: no/such/nested.rs:1].\n",
    );
    // A directory holding a CLAUDE file of its own loads that in place of
    // its `AGENTS.md`, under either name.
    for (dir, claude) in [("lib", "CLAUDE.md"), ("tool", ".claude/CLAUDE.md")] {
        write(
            &tmp.path().join(dir).join(claude),
            &format!("Owner: [file: no/such/{dir}.rs:1].\n"),
        );
        for agents in ["AGENTS.md", ".claude/AGENTS.md"] {
            write(
                &tmp.path().join(dir).join(agents),
                "Owner: [file: no/such/shadowed.rs:1].\n",
            );
        }
    }
    let cfg = Config::load_from(&tmp.path().join("harness.toml")).unwrap();
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert_eq!(
        cited(&outcome),
        ["agents.rs", "lib.rs", "nested.rs", "tool.rs"],
        "{:#?}",
        outcome.findings
    );

    write(
        &tmp.path().join("CLAUDE.md"),
        "Owner: [file: no/such/root.rs:1].\n",
    );
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert_eq!(
        cited(&outcome),
        ["lib.rs", "root.rs", "tool.rs"],
        "{:#?}",
        outcome.findings
    );
}

#[test]
fn a_file_in_two_candidate_sources_is_read_once() {
    // `.claude/rules/CLAUDE.md` is a rule and a memory file; both sources
    // listed it, and the same Blocker was emitted twice at the same line.
    let tmp = project();
    write(&tmp.path().join("harness.toml"), &evidence_config());
    write(&tmp.path().join("CLAUDE.md"), "root\n");
    write(
        &tmp.path().join(".claude/rules/CLAUDE.md"),
        "---\npaths: [\"src/**\"]\n---\n\nOwner: [file: no/such/dup.rs:1].\n",
    );
    let cfg = Config::load_from(&tmp.path().join("harness.toml")).unwrap();
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert_eq!(cited(&outcome), ["dup.rs"], "{:#?}", outcome.findings);
    // `files_scanned` counts every validator's pass: the rule validator reads
    // the file once, and evidence reads root and rule once each — four is the
    // count that meant evidence read the rule twice.
    assert_eq!(outcome.files_scanned, 3);
}

#[test]
fn without_git_the_nested_set_is_declared_unmeasured_and_the_rest_is_read() {
    // A tarball export or a container whose checkout git refuses to read still
    // has a root memory file and rules. The nested set is what git answers
    // for, so that set is what is declared unmeasured — and nothing else
    // goes unread because of it.
    let tmp = TempDir::new().unwrap();
    write(&tmp.path().join("harness.toml"), &evidence_config());
    write(
        &tmp.path().join("CLAUDE.md"),
        "Owner: [file: no/such/root.rs:1].\n",
    );
    write(
        &tmp.path().join(".claude/rules/r.md"),
        "---\npaths: [\"src/**\"]\n---\n\nOwner: [file: no/such/rule.rs:1].\n",
    );
    let cfg = Config::load_from(&tmp.path().join("harness.toml")).unwrap();
    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert_eq!(
        cited(&outcome),
        ["root.rs", "rule.rs"],
        "{:#?}",
        outcome.findings
    );
    assert!(
        outcome
            .skipped
            .iter()
            .any(|s| s.slug == "evidence.nested-memory"),
        "the nested set must be declared unmeasured: {:#?}",
        outcome.skipped
    );
}

/// Every glob `check` enumerates, with a path under it. A file the gate
/// discovers and cannot read is a fact about the project, so the run reports
/// it and reaches the arms behind it — the alternative is one bad file
/// deciding what every other arm was allowed to say.
const GLOB_SURFACES: [(&str, &str); 4] = [
    (".claude/rules/**/*.md", ".claude/rules/unreadable.md"),
    (
        ".claude/skills/*/SKILL.md",
        ".claude/skills/unreadable/SKILL.md",
    ),
    (".claude/agents/**/*.md", ".claude/agents/unreadable.md"),
    (
        ".claude/output-styles/*.md",
        ".claude/output-styles/unreadable.md",
    ),
];

/// Not discovered by a glob, and read by two arms rather than one.
const SETTINGS: &str = ".claude/settings.json";

fn write_unreadable(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"\xff\xfe\x00not utf-8\n").unwrap();
}

#[test]
fn an_unreadable_file_is_reported_and_the_run_continues_past_it() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());

    // The control: a readable defect behind every unreadable file. Its absence
    // from the findings is what a run that gave up looks like.
    write(
        &tmp.path().join(".claude/rules/api.md"),
        "# Rule without paths frontmatter\n",
    );
    let planted: Vec<std::path::PathBuf> = GLOB_SURFACES
        .iter()
        .map(|(_, path)| *path)
        .chain(std::iter::once(SETTINGS))
        .map(|rel| tmp.path().join(rel))
        .collect();
    for path in &planted {
        write_unreadable(path);
    }

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();

    let slugs: Vec<&str> = outcome.findings.iter().map(|f| f.slug.as_str()).collect();
    assert!(
        slugs.contains(&"rule-missing-paths-frontmatter"),
        "the run stopped at an unreadable file instead of reporting it: {slugs:?}"
    );
    for path in &planted {
        let named = outcome
            .findings
            .iter()
            .filter(|f| f.slug == "file-unreadable" && f.location.path == *path)
            .count();
        assert_eq!(named, 1, "{} reported {named} times", path.display());
    }
    assert_eq!(
        outcome
            .skipped
            .iter()
            .filter(|s| s.slug == "policy.permissions")
            .count(),
        1,
        "an arm that could not read its input says so where a reader looks: {:?}",
        outcome.skipped
    );
}

#[test]
fn the_covered_surfaces_are_every_surface_a_validator_declares() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/validate");
    let mut declared: Vec<String> = Vec::new();
    for entry in fs::read_dir(&dir).unwrap() {
        let body = fs::read_to_string(entry.unwrap().path()).unwrap();
        for line in body.lines() {
            if let Some(rest) = line.trim().strip_prefix("const GLOB: &'static str = ")
                && let Some(glob) = rest.trim_end_matches(';').trim().strip_prefix('"')
            {
                declared.push(glob.trim_end_matches('"').to_string());
            }
        }
    }
    declared.sort();
    let mut covered: Vec<String> = GLOB_SURFACES
        .iter()
        .map(|(glob, _)| (*glob).to_string())
        .collect();
    covered.sort();
    assert_eq!(
        declared, covered,
        "a validator declares a surface the unreadable-file case does not plant a file under"
    );
}

#[test]
fn an_unreadable_file_is_reported_where_its_own_validator_is_disabled() {
    // Which arms a project enables is its own choice, and the evidence arm
    // reads the union of the surface globs whatever that choice was. Leaving
    // the file to "the validator that covers it" leaves it to nobody here.
    let tmp = project();
    let cfg = load_cfg(
        &tmp,
        &common::pinned(
            r#"
[evidence]
"#,
        ),
    );
    let skill = tmp.path().join(".claude/skills/deploy/SKILL.md");
    write(&skill, "---\nname: deploy\ndescription: d\n---\nbody\n");
    write_unreadable(&skill);

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    assert!(
        outcome
            .skipped
            .iter()
            .any(|s| s.slug == "validate.skills" && s.reason.contains("no [validate.skills]")),
        "this case is only the case while the covering validator is off: {:?}",
        outcome.skipped
    );
    assert_eq!(
        outcome
            .findings
            .iter()
            .filter(|f| f.slug == "file-unreadable" && f.location.path == skill)
            .count(),
        1,
        "an unreadable file reached no reporter: {:?}",
        outcome.findings
    );
}

#[test]
fn a_path_that_is_not_a_regular_file_is_named_rather_than_opened() {
    // What the path names is settled before it is opened, because opening the
    // wrong kind of thing does not fail — reading a fifo waits for a writer
    // and the gate never returns. A directory reaches the same branch without
    // a case that hangs when the branch is gone.
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    let path = tmp.path().join(".claude/rules/a-directory.md");
    fs::create_dir_all(&path).unwrap();

    let outcome = ProjectChecker::new(&cfg, tmp.path()).run().unwrap();
    let finding = outcome
        .findings
        .iter()
        .find(|f| f.location.path == path)
        .unwrap_or_else(|| panic!("nothing reported: {:?}", outcome.findings));
    assert_eq!(finding.slug, "file-unreadable");
    assert!(
        finding.message.contains("not a regular file"),
        "the kind is what was wrong, and the message says so: {}",
        finding.message
    );
}

/// When a rule loads is declared in two places, and the costly direction is the
/// one a number does not show: a rule the project pinned as always-loaded that
/// scopes itself stops reaching the sessions everything else was written for.
#[test]
fn a_rule_both_pinned_always_loaded_and_scoped_is_a_contradiction() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &minimal_config_toml());
    let rule = tmp.path().join(".claude/rules/constitution.md");

    write(&rule, "---\npaths:\n- src/**\n---\n# Constitution\n");
    let scoped: Vec<String> = ProjectChecker::new(&cfg, tmp.path())
        .run()
        .unwrap()
        .findings
        .iter()
        .map(|f| f.slug.clone())
        .collect();
    assert!(
        scoped.iter().any(|s| s == "rule-always-loaded-but-scoped"),
        "a pinned rule that scoped itself passed: {scoped:?}"
    );

    write(&rule, "# Constitution\n");
    let unscoped: Vec<String> = ProjectChecker::new(&cfg, tmp.path())
        .run()
        .unwrap()
        .findings
        .iter()
        .map(|f| f.slug.clone())
        .collect();
    assert!(
        !unscoped
            .iter()
            .any(|s| s == "rule-always-loaded-but-scoped" || s == "rule-missing-paths-frontmatter"),
        "the pin is what makes an unscoped rule correct: {unscoped:?}"
    );
}

/// The agent and the skill it preloads are two files, and a change to the
/// skill alone is what makes the agent's preload fail — so the arm reads
/// every agent whatever `--since` holds.
#[test]
fn a_preloaded_skill_changed_alone_is_caught_under_since() {
    let tmp = project();
    let cfg = load_cfg(&tmp, &common::pinned("[validate.agents]\n"));
    write(
        &tmp.path().join(".claude/agents/reviewer.md"),
        "---\nname: reviewer\ndescription: d\nskills: [lenses]\n---\nBody\n",
    );
    let skill = tmp.path().join(".claude/skills/lenses/SKILL.md");
    write(
        &skill,
        "---\ndescription: d\nuser-invocable: false\n---\nBody\n",
    );
    for args in [
        &["add", "."][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-qm",
            "base",
        ],
    ] {
        assert!(
            common::git(tmp.path())
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let check = ProjectChecker::new(&cfg, tmp.path()).with_since("HEAD");
    assert!(check.run().unwrap().findings.is_empty());

    write(
        &skill,
        "---\ndescription: d\ndisable-model-invocation: true\n---\nBody\n",
    );
    let slugs: Vec<String> = check
        .run()
        .unwrap()
        .findings
        .into_iter()
        .map(|f| f.slug)
        .collect();
    assert!(
        slugs.contains(&"agent-skill-not-preloadable".to_string()),
        "{slugs:?}"
    );
}
