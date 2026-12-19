//! Drift guard over the `[meta] harnex_version` pins this repository writes —
//! the plugin's `harness.toml` template, the examples, the README's copy, and
//! its own `harness.toml`, which no newer binary would report as stale.
//!
//! A shipped pin is a floor alone, at the release that ships it. Additions
//! ship in patches, so what a harness written from this release uses may be a
//! patch's addition: a lower floor admits a binary that refuses it as an
//! unknown key rather than as the version it is. A ceiling is a project's own
//! to add, since one shipped here would stop every repository on a machine at
//! each minor. The floor is written in full because it is also a tag: the
//! skill installs at least `v<floor>`, and no release is tagged `v0.36`.
//! Constitution IX.

mod common;

use std::path::PathBuf;

use pulldown_cmark::{Event, Parser, TagEnd};
use semver::{BuildMetadata, Comparator, Op, Version, VersionReq};

const TEMPLATE: &str = "plugins/harnex/templates/common/harness.toml";
const OWN: &str = "harness.toml";
const README: &str = "README.md";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn repo_path(rel: &str) -> PathBuf {
    repo_root().join(rel)
}

fn read(path: &PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn this_release() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("own version parses")
}

/// The version a comparator names, pre-release included: `>=0.36.0-rc.1`
/// admits the release candidate below `0.36.0`.
fn bound(c: &Comparator) -> Version {
    Version {
        major: c.major,
        minor: c.minor.unwrap_or(0),
        patch: c.patch.unwrap_or(0),
        pre: c.pre.clone(),
        build: BuildMetadata::EMPTY,
    }
}

/// Read as `Config::load_from` reads it, surrounding whitespace trimmed.
fn assert_starts_at_this_release(pin: &str, whose: &str) {
    let req = VersionReq::parse(pin.trim()).unwrap_or_else(|e| panic!("{whose}: '{pin}': {e}"));
    let [floor] = &req.comparators[..] else {
        panic!("{whose}: '{pin}' is not the one `>=floor` harnex ships");
    };
    assert_eq!(
        floor.op,
        Op::GreaterEq,
        "{whose}: '{pin}' is not the one `>=floor` harnex ships"
    );
    assert!(
        floor.minor.is_some() && floor.patch.is_some(),
        "{whose} pins '{pin}': the floor names a release tag, so it carries all three parts"
    );
    assert_eq!(
        bound(floor),
        this_release(),
        "{whose} pins '{pin}': a shipped pin starts at this release"
    );
}

fn toml_pin(path: &PathBuf) -> String {
    let table: toml::Table =
        toml::from_str(&read(path)).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    table["meta"]["harnex_version"]
        .as_str()
        .unwrap_or_else(|| panic!("{} declares no [meta] harnex_version", path.display()))
        .to_string()
}

#[test]
fn every_config_here_pins_from_this_release() {
    let mut configs = common::tracked(&repo_root(), "examples");
    configs.extend([TEMPLATE, OWN].map(repo_path));
    for path in configs {
        assert_starts_at_this_release(&toml_pin(&path), &path.display().to_string());
    }
}

/// The text a reader of the README sees, one string per block: a paragraph,
/// heading or list item as CommonMark renders it — a line break one space, a
/// quote marker gone, a code span's text in place — and a fenced block as
/// written. Raw HTML is passed through unrendered, so it is not read.
fn readme_text(readme: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut text = String::new();
    for event in Parser::new(readme) {
        match event {
            Event::Text(part) | Event::Code(part) => text.push_str(&part),
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            Event::End(
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::CodeBlock,
            ) => {
                blocks.push(std::mem::take(&mut text));
            }
            _ => {}
        }
    }
    blocks.push(text);
    blocks
}

/// Every value written as `<key> = "…"` or, as a TOML literal string,
/// `<key> = '…'` in that text. Each occurrence of the key is read where it
/// stands, so a value naming the key is not split there, and a quote left open
/// is reported as the typo it is.
fn assigned(blocks: &[String], key: &str) -> Vec<String> {
    blocks
        .iter()
        .flat_map(|text| {
            text.match_indices(key).filter_map(move |(at, _)| {
                let value = text[at + key.len()..].trim_start().strip_prefix('=')?;
                let value = value.trim_start();
                let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
                let (value, _) = value[1..].split_once(quote).unwrap_or_else(|| {
                    panic!("{README} leaves the quote after {key} open: `{text}`")
                });
                Some(value.to_string())
            })
        })
        .collect()
}

#[test]
fn the_readme_pins_from_this_release() {
    let text = readme_text(&read(&repo_path(README)));
    let pins = assigned(&text, "harnex_version");
    assert!(!pins.is_empty(), "{README} shows no harnex_version pin");
    for pin in &pins {
        assert_starts_at_this_release(pin, README);
    }
}
