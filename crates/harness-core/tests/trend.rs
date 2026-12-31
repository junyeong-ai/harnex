//! `harnex trend` over a history built for it.

use std::io::Write;
use std::path::Path;
use std::process::Stdio;

use harness_core::config::{TrendConfig, TrendGroupDecl};
use harness_core::error::ErrorCode;
use harness_core::trend::{Measured, measure};

mod common;

/// A commit named by its subject, onto `parents`, the first of them the one it
/// starts from, holding `files` in place of theirs.
struct Made<'a> {
    at: &'a str,
    parents: &'a [&'a str],
    message: &'a str,
    files: &'a [(&'a str, usize)],
}

/// Writes `history` to a new repository's `main`, whose tip is the last of it,
/// and gives the id of each commit by its subject. One `git fast-import` builds
/// it, since a process for each step makes a loaded machine wait.
fn import(root: &Path, history: &[Made]) -> impl Fn(&str) -> String + use<> {
    let subject = |message: &str| message.lines().next().unwrap().to_owned();
    let mark = |name: &str| {
        history
            .iter()
            .position(|c| subject(c.message) == name)
            .unwrap()
            + 1
    };
    let mut stream = String::new();
    for (place, made) in history.iter().enumerate() {
        let at = made.at.parse::<jiff::Timestamp>().unwrap().as_second();
        stream += &format!(
            "commit refs/heads/main\nmark :{}\ncommitter t <t@example.com> {at} +0000\ndata {}\n{}\n",
            place + 1,
            made.message.len(),
            made.message,
        );
        for (nth, parent) in made.parents.iter().enumerate() {
            let step = if nth == 0 { "from" } else { "merge" };
            stream += &format!("{step} :{}\n", mark(parent));
        }
        for (path, bytes) in made.files {
            let text = "x".repeat(*bytes);
            stream += &format!("M 100644 inline {path}\ndata {bytes}\n{text}\n");
        }
        stream += "M 120000 inline src/link.ts\ndata 4\na.ts\n\n";
    }
    let mut git = common::git(root)
        .args(["fast-import", "--quiet", "--force", "--export-marks=marks"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    git.stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    assert!(git.wait().unwrap().success());
    let marks = std::fs::read_to_string(root.join("marks")).unwrap();
    let names: Vec<String> = history.iter().map(|c| subject(c.message)).collect();
    move |name| {
        let mark = format!(":{} ", names.iter().position(|n| n == name).unwrap() + 1);
        let line = marks.lines().find_map(|line| line.strip_prefix(&mark));
        line.unwrap().to_owned()
    }
}

fn follows(groups: &[(&str, &str)]) -> TrendConfig {
    TrendConfig {
        branch: "main".into(),
        groups: groups
            .iter()
            .map(|(name, glob)| TrendGroupDecl {
                name: (*name).into(),
                globs: vec![(*glob).into()],
            })
            .collect(),
        review_trailer: Some("Review-Pass".into()),
    }
}

#[derive(Debug, PartialEq)]
struct Row {
    from: String,
    landings: u64,
    /// Each group's files and bytes.
    groups: Vec<(u64, u64)>,
    /// A number of passes and the landings that took it.
    passes: Vec<(u32, u64)>,
    unrecorded: u64,
    longest: Option<String>,
}

fn rows(measured: Measured) -> Vec<Row> {
    let row = |week: harness_core::trend::Week| {
        let reviews = week.reviews.unwrap();
        Row {
            from: week.from.to_string(),
            landings: week.landings,
            groups: week.groups.iter().map(|g| (g.files, g.bytes)).collect(),
            passes: reviews.passes.into_iter().collect(),
            unrecorded: reviews.unrecorded,
            longest: reviews.longest.map(|longest| longest.commit),
        }
    };
    measured.trend.weeks.into_iter().map(row).collect()
}

#[test]
fn each_week_holds_its_landings_their_passes_and_the_size_it_ends_at() {
    let made = |at, parents, message, files| Made {
        at,
        parents,
        message,
        files,
    };
    let tmp = common::project();
    let root = tmp.path();
    let id = import(
        root,
        &[
            made("2026-11-30T09:00:00Z", &[], "first", &[("src/a.ts", 100)]),
            // A branch that numbers its passes, the first before the window
            // opens, takes main in halfway: what landed there meanwhile stays
            // main's. It lands in one merge with another branch.
            made(
                "2026-12-01T09:00:00Z",
                &["first"],
                "build\n\nReview-Pass: 1",
                &[("src/b.ts", 10)],
            ),
            made(
                "2026-12-07T00:00:00Z",
                &["first"],
                "direct\n\nReview-Pass: 4",
                &[("src/a.test.ts", 7)],
            ),
            made(
                "2026-12-08T09:00:00Z",
                &["build", "direct"],
                "take",
                &[("src/a.test.ts", 7)],
            ),
            made(
                "2026-12-09T09:00:00Z",
                &["take"],
                "repair\n\nReview-Pass: 2",
                &[("src/b.ts", 20)],
            ),
            made(
                "2026-12-10T09:00:00Z",
                &["direct"],
                "other\n\nReview-Pass: 3",
                &[("src/c.ts", 5)],
            ),
            made(
                "2026-12-13T23:59:59Z",
                &["direct", "repair", "other"],
                "land both",
                &[("src/b.ts", 20), ("src/c.ts", 5)],
            ),
            // The branch lands again with one pass since, on a clock that had
            // stopped long before.
            made(
                "2026-12-11T09:00:00Z",
                &["repair"],
                "more\n\nReview-Pass: 1",
                &[("src/b.ts", 21)],
            ),
            made(
                "1999-01-01T00:00:00Z",
                &["land both", "more"],
                "land more",
                &[("src/b.ts", 21)],
            ),
            // Nothing lands for a week. One trailer is no number, and a squash,
            // on a clock running ahead, keeps what it joined in its middle.
            made(
                "2026-12-21T00:00:00Z",
                &["land more"],
                "odd\n\nReview-Pass: two",
                &[("src/a.test.ts", 9)],
            ),
            made(
                "2027-01-20T00:00:00Z",
                &["odd"],
                "squash\n\n* one\n\nReview-Pass: 1\n\n    review-pass: 2\n\nCo-authored-by: t",
                &[("src/a.ts", 1)],
            ),
            made("2026-12-23T09:00:00Z", &["squash"], "plain", &[]),
        ],
    );

    let groups = [
        ("tests", "**/*.test.ts"),
        ("code", "**/*.ts"),
        ("documents", "docs/**"),
    ];
    let measured = measure(root, &follows(&groups), 3).unwrap();
    assert_eq!(measured.unread_trailers, [id("odd")]);
    assert_eq!(
        measured.idle_globs,
        [("documents".into(), "docs/**".into())]
    );
    let landed = vec![(1, 7), (3, 126), (0, 0)];
    assert_eq!(
        rows(measured),
        [
            Row {
                from: "2026-12-07".into(),
                landings: 3,
                groups: landed.clone(),
                passes: vec![(1, 1), (3, 1), (4, 1)],
                unrecorded: 0,
                longest: Some(id("direct")),
            },
            Row {
                from: "2026-12-14".into(),
                landings: 0,
                groups: landed.clone(),
                passes: vec![],
                unrecorded: 0,
                longest: None,
            },
            Row {
                from: "2026-12-21".into(),
                landings: 3,
                groups: vec![(1, 9), (3, 27), (0, 0)],
                passes: vec![(2, 1)],
                unrecorded: 2,
                longest: Some(id("squash")),
            },
        ]
    );

    // No week stands before the history does.
    let whole = rows(measure(root, &follows(&groups), 500).unwrap());
    assert_eq!((whole.len(), &*whole[0].from), (4, "2026-11-30"));

    // A project below the top of its repository counts its own files alone, and
    // its globs start where it does.
    std::fs::create_dir(root.join("src")).unwrap();
    let below = measure(&root.join("src"), &follows(&[("code", "*.ts")]), 1).unwrap();
    assert_eq!(rows(below)[0].groups, [(4, 36)]);

    // A clone that lacks the history or the files answers nothing rather than
    // less.
    let from = format!("file://{}", root.display());
    for lacking in ["--depth=1", "--filter=blob:none"] {
        let clone = tempfile::TempDir::new().unwrap();
        let cloned = common::git(clone.path())
            .args(["-c", "protocol.version=2", "clone", "-q", "--no-checkout"])
            .args(["-u", "git -c uploadpack.allowFilter=true upload-pack"])
            .args(["-b", "main", lacking, &from, "."])
            .status()
            .unwrap();
        assert!(cloned.success());
        let refused = measure(clone.path(), &follows(&groups), 1).unwrap_err();
        assert_eq!(refused.code(), ErrorCode::TrendGitFailure, "{lacking}");
        assert!(refused.hint().is_some());
    }
}
