//! YAML frontmatter extraction, and how the runtime reads a value from it.
//! Frontmatter is the optional block a markdown file opens with. A file Claude
//! Code loads is split where [`split`] says ([`parse`]); a document whose
//! grammar harnex owns is read by YAML's own fences ([`parse_owned`]).

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use yaml_serde::Value;

use crate::error::{Error, Result};

/// What a JavaScript `\s` matches. Rust's own `\s` differs at U+0085 and
/// U+FEFF.
const JS_SPACE: &str = r"[\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]";

/// Whether `c` is in [`JS_SPACE`], which is also what JavaScript's `trim`
/// removes: Unicode's `White_Space` with U+FEFF added and U+0085 left out.
pub(crate) fn is_js_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

/// A block as harnex reads one: `---` and whitespace through a line break open
/// it, and the next `---` closes it wherever that falls, inside a value too,
/// with the whitespace after it. The pages put the block between `---` markers
/// at the top of the file and say nothing of where it closes. No close errs
/// safe for every check: a mid-line one counts more body and a shorter listed
/// description than a line fence does.
static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"\A---{JS_SPACE}*\n((?s:.*?))---{JS_SPACE}*\n?"))
        .expect("frontmatter block regex")
});

/// The opening of a block, closed or not.
static OPENING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"\A---{JS_SPACE}*\n")).expect("frontmatter opening regex")
});

/// A file's text split at [`BLOCK`], past a leading byte-order mark: the
/// frontmatter's YAML and the body after it, or no frontmatter and the whole
/// text as body.
pub fn split(content: &str) -> (Option<&str>, &str) {
    let text = content.strip_prefix('\u{feff}').unwrap_or(content);
    match BLOCK.captures(text) {
        None => (None, text),
        Some(block) => {
            let yaml = block.get(1).expect("group 1 is the block").as_str();
            let end = block.get(0).expect("group 0 is the match").end();
            (Some(yaml), &text[end..])
        }
    }
}

pub struct Frontmatter {
    pub begin_line: u32,
    pub yaml_text: String,
}

/// The frontmatter a file opens with, as [`split`] finds it. `Ok(None)` when
/// the file opens none. `Err` when it opens one and never closes it, which
/// [`split`] reads as a file with no frontmatter at all.
pub fn parse(content: &str, source: &Path) -> Result<Option<Frontmatter>> {
    match split(content) {
        (Some(yaml), _) => Ok(Some(Frontmatter {
            begin_line: 1,
            yaml_text: yaml.to_string(),
        })),
        (None, text) if OPENING.is_match(text) => Err(Error::ValidateFrontmatterMalformed {
            path: source.to_path_buf(),
            message: "frontmatter `---` is not terminated".into(),
        }),
        (None, _) => Ok(None),
    }
}

/// The frontmatter of a document whose grammar harnex owns, fenced as YAML
/// marks a document: past a leading byte-order mark, the lines between a first
/// line `---` and the next, either trailed by YAML's blanks (space, tab) only,
/// so a `---` inside a block scalar stays the scalar's text. `Ok(None)` and
/// `Err` as for [`parse`].
pub fn parse_owned(content: &str, source: &Path) -> Result<Option<Frontmatter>> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut lines = content.lines();
    let fence = |line: &str| line.trim_end_matches([' ', '\t']) == "---";
    if !lines.next().is_some_and(fence) {
        return Ok(None);
    }
    let mut yaml = Vec::new();
    for line in lines {
        if fence(line) {
            return Ok(Some(Frontmatter {
                begin_line: 1,
                yaml_text: yaml.join("\n"),
            }));
        }
        yaml.push(line);
    }
    Err(Error::ValidateFrontmatterMalformed {
        path: source.to_path_buf(),
        message: "frontmatter `---` is not terminated".into(),
    })
}

/// `String(value)` as the runtime spells a frontmatter value, `None` for null.
/// A number is spelled as the value the YAML parser yields prints: an integer
/// in decimal whatever base or sign wrote it (`0x1` is `1`), a float with its
/// fraction (`1.0` stays `1.0`, `1.50` is `1.5`). No page says how the runtime
/// spells one.
pub fn js_string(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => Some(s.clone()),
        Value::Sequence(items) => Some(
            items
                .iter()
                .map(|item| js_string(item).unwrap_or_default())
                .collect::<Vec<_>>()
                .join(","),
        ),
        Value::Mapping(_) => Some("[object Object]".to_string()),
        Value::Tagged(tagged) => js_string(&tagged.value),
    }
}

/// The spellings [`flag`] reads, as a finding names them.
pub const FLAG_SPELLINGS: &str = "true/false, yes/no, on/off or 1/0";

/// A flag as the skills page documents it: `true`, `1`, `yes` and `on` set
/// it, and `false`, `0`, `no` and `off` clear it, in any letter case. A
/// number is read by its spelling ([`js_string`]), so `1.0` is neither, while
/// an integer written `+1`, `0x1` or `0o1` parses to the value the documented
/// `1` does and reads as it does: no page says which YAML version the runtime
/// parses, and under YAML 1.1 `0o1` would be text. `None`
/// is a value read as neither, which leaves the flag unset.
pub fn flag(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(set) => Some(*set),
        spelled @ (Value::String(_) | Value::Number(_)) => {
            match js_string(spelled)?
                .trim_matches(is_js_space)
                .to_ascii_lowercase()
                .as_str()
            {
                "1" | "true" | "yes" | "on" => Some(true),
                "0" | "false" | "no" | "off" => Some(false),
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn js_space_is_what_javascript_trims() {
        // ECMAScript's `String.prototype.trim` set: WhiteSpace (every `Zs`
        // code point, tab, VT, FF and U+FEFF) and LineTerminator.
        const TRIMMED: &[u32] = &[
            0x9, 0xa, 0xb, 0xc, 0xd, 0x20, 0xa0, 0x1680, 0x2000, 0x2001, 0x2002, 0x2003, 0x2004,
            0x2005, 0x2006, 0x2007, 0x2008, 0x2009, 0x200a, 0x2028, 0x2029, 0x202f, 0x205f, 0x3000,
            0xfeff,
        ];
        let class = Regex::new(&format!(r"\A{JS_SPACE}\z")).unwrap();
        let every = || (0..=u32::from(char::MAX)).filter_map(char::from_u32);
        let predicate: Vec<u32> = every().filter(|&c| is_js_space(c)).map(u32::from).collect();
        let matched: Vec<u32> = every()
            .filter(|&c| class.is_match(c.encode_utf8(&mut [0; 4])))
            .map(u32::from)
            .collect();
        assert_eq!(predicate, TRIMMED);
        assert_eq!(matched, TRIMMED);
    }

    #[test]
    fn no_frontmatter_returns_none() {
        let content = "# Just markdown\n\nSome content.";
        assert!(parse(content, &PathBuf::from("x.md")).unwrap().is_none());
    }

    fn block(content: &str) -> Option<String> {
        parse(content, &PathBuf::from("x.md"))
            .unwrap()
            .map(|fm| fm.yaml_text)
    }

    #[test]
    fn parses_well_formed() {
        assert_eq!(
            block("---\nkey: value\n---\n# Body\n").as_deref(),
            Some("key: value\n")
        );
    }

    #[test]
    fn a_fence_takes_trailing_whitespace_a_bom_and_crlf() {
        for content in [
            "--- \nkey: value\n---  \n# Body\n",
            "\u{feff}---\r\nkey: value\r\n---\r\n# Body\r\n",
            "---\t\n\nkey: value\n---",
            "---\u{feff}\nkey: value\n---\n",
        ] {
            assert_eq!(
                block(content).as_deref().map(str::trim),
                Some("key: value"),
                "{content:?}"
            );
        }
        for content in [
            "----\nkey: value\n---\n",
            "--- x\nkey: value\n---\n",
            "---",
            "---\u{85}\nkey: value\n---\n",
        ] {
            assert_eq!(block(content), None, "{content:?}");
        }
    }

    #[test]
    fn closes_at_the_first_fence_even_inside_a_value() {
        assert_eq!(
            block("---\na: x --- y\nb: 1\n---\n").as_deref(),
            Some("a: x ")
        );
    }

    #[test]
    fn rejects_unterminated() {
        let content = "---\nkey: value\nno-end";
        assert!(parse(content, &PathBuf::from("x.md")).is_err());
    }

    #[test]
    fn a_number_flag_is_read_from_the_value_it_parses_to() {
        for (text, expected) in [
            ("1", Some(true)),
            ("0", Some(false)),
            ("+1", Some(true)),
            ("0x1", Some(true)),
            ("0o0", Some(false)),
            ("1.0", None),
            ("0.0", None),
            ("1e0", None),
            ("2", None),
        ] {
            let value: Value = yaml_serde::from_str(text).unwrap();
            assert_eq!(flag(&value), expected, "{text}");
        }
    }

    #[test]
    fn a_number_is_spelled_as_the_value_it_parses_to_prints() {
        for (text, spelled) in [
            ("42", "42"),
            ("-7", "-7"),
            ("0x2A", "42"),
            ("1.0", "1.0"),
            ("1.50", "1.5"),
        ] {
            let value: Value = yaml_serde::from_str(text).unwrap();
            assert_eq!(js_string(&value).as_deref(), Some(spelled), "{text}");
        }
    }

    #[test]
    fn a_text_flag_is_trimmed_as_javascript_trims() {
        for (text, expected) in [
            ("\u{feff}true", Some(true)),
            (" off\u{3000}", Some(false)),
            ("true\u{85}", None),
        ] {
            assert_eq!(flag(&Value::String(text.into())), expected, "{text:?}");
        }
    }

    #[test]
    fn every_spelling_a_finding_names_is_one_the_flag_reads() {
        for pair in FLAG_SPELLINGS.split([',', ' ']).filter(|w| w.contains('/')) {
            let (set, unset) = pair.split_once('/').expect("set/unset");
            for (word, expected) in [(set, true), (unset, false)] {
                for spelled in [word.to_string(), word.to_ascii_uppercase()] {
                    assert_eq!(
                        flag(&Value::String(spelled.clone())),
                        Some(expected),
                        "{spelled}"
                    );
                }
            }
        }
    }
}
