//! Whether each hook a template ships still runs for every name its matcher
//! lists.
//!
//! A template that came to cover another tool reaches no existing
//! `settings.json`, and the hook stays quiet there for that tool.
//!
//! ## What this module refuses to do
//!
//! - Never call a matcher narrower than it can tell. One that is not a list of
//!   names, on either side, is not compared. A handler the project holds
//!   otherwise than as shipped, by more than its `timeout`, is the project's: an
//!   `if` of its own, say, decides what it runs for, and no tool it is wired for
//!   counts as left out.

use std::path::Path;

use serde_json::Value;

use crate::audit::AuditFindingSlug;
use crate::envelope::{Finding, Location, Severity};
use crate::error::{Error, Result};
use crate::scaffold::{Content, ScaffoldManifest};
use crate::validate::settings::exact_matcher_tokens;

pub(crate) struct HookWiringAuditor<'a> {
    /// Each hook template, as the settings document it merges into.
    shipped: &'a [Value],
}

impl<'a> HookWiringAuditor<'a> {
    pub(crate) fn new(shipped: &'a [Value]) -> Self {
        Self { shipped }
    }

    pub(crate) fn audit_file(&self, path: &Path) -> Result<Vec<Finding>> {
        let raw = std::fs::read_to_string(path).map_err(|e| Error::IoFailure {
            path: path.to_path_buf(),
            source: e,
        })?;
        let value: Value = serde_json::from_str(&raw).map_err(|e| Error::ConfigInvalid {
            message: format!("settings.json parse: {e}"),
            location: Some(Location::file(path.to_path_buf())),
        })?;
        Ok(self.audit_value(&value, path))
    }

    fn audit_value(&self, value: &Value, path: &Path) -> Vec<Finding> {
        let shipped = self.shipped.iter();
        shipped
            .flat_map(|template| narrower_than(template, value, path))
            .collect()
    }
}

/// Each hook fragment the manifest merges, under the keys it lands at.
pub(super) fn shipped_hooks(manifest: &ScaffoldManifest, templates: &Path) -> Result<Vec<Value>> {
    let mut shipped = Vec::new();
    for artifact in manifest.artifacts() {
        let Content::Merge { key } = &artifact.content else {
            continue;
        };
        if key.split('.').next() != Some("hooks") {
            continue;
        }
        for template in artifact.resolved_templates() {
            let path = templates.join(template);
            let raw = std::fs::read_to_string(&path).map_err(|source| Error::IoFailure {
                path: path.clone(),
                source,
            })?;
            let fragment = serde_json::from_str(&raw).map_err(|e| Error::ConfigInvalid {
                message: format!("hook template parse: {e}"),
                location: Some(Location::file(path)),
            })?;
            shipped.push(key.rsplit('.').fold(
                fragment,
                |inner, segment| serde_json::json!({ segment: inner }),
            ));
        }
    }
    Ok(shipped)
}

/// The matcher entries `document` holds at each hook event.
fn entries(document: &Value) -> impl Iterator<Item = (&String, &Value)> {
    let events = document.get("hooks").and_then(Value::as_object);
    events.into_iter().flatten().flat_map(|(event, entries)| {
        let entries = entries.as_array().into_iter().flatten();
        entries.map(move |entry| (event, entry))
    })
}

fn handlers(entry: &Value) -> impl Iterator<Item = &Value> {
    let handlers = entry.get("hooks").and_then(Value::as_array);
    handlers.into_iter().flatten()
}

/// A handler without its `timeout`, which says how long it may run and not for
/// what.
fn untimed(handler: &Value) -> Value {
    let mut handler = handler.clone();
    if let Some(fields) = handler.as_object_mut() {
        fields.remove("timeout");
    }
    handler
}

/// What a handler runs: its command and each argument.
fn spelled(handler: &Value) -> String {
    let args = handler.get("args").and_then(Value::as_array);
    let args = args.into_iter().flatten();
    let words: Vec<&str> = handler
        .get("command")
        .into_iter()
        .chain(args)
        .filter_map(Value::as_str)
        .collect();
    words.join(" ")
}

/// The names an entry's matcher lists; `None` where it lists none, matching
/// every name or those a regular expression does.
fn names<'v>(event: &str, entry: &'v Value) -> Option<Vec<&'v str>> {
    let matcher = entry.get("matcher").and_then(Value::as_str)?;
    exact_matcher_tokens(event, matcher)
}

/// Those of `names` not in `others`.
fn beyond<'v>(names: &[&'v str], others: &[&str]) -> Vec<&'v str> {
    let beyond = names.iter().filter(|name| !others.contains(name));
    beyond.copied().collect()
}

/// A finding for each handler `settings` holds as `template` ships it and runs
/// for fewer names, the names the project runs the same command for in a
/// handler of its own counted with them.
fn narrower_than(template: &Value, settings: &Value, path: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (event, entry) in entries(template) {
        let Some(shipped) = names(event, entry) else {
            continue;
        };
        for handler in handlers(entry) {
            // The names the project runs for, over each entry holding a handler
            // `same` accepts; `None` where one of them lists no names.
            let wired = |same: &dyn Fn(&Value) -> bool| -> Option<Vec<&str>> {
                entries(settings)
                    .filter(|(at, entry)| *at == event && handlers(entry).any(same))
                    .map(|(_, entry)| names(event, entry))
                    .collect::<Option<Vec<_>>>()
                    .map(|names| names.concat())
            };
            let runs = |handler: &Value| ["command", "args"].map(|key| handler.get(key).cloned());
            let Some(held) = wired(&|held| untimed(held) == untimed(handler)) else {
                continue;
            };
            let Some(all) = wired(&|held| runs(held) == runs(handler)) else {
                continue;
            };
            let left_out = beyond(&shipped, &all);
            if held.is_empty() || left_out.is_empty() {
                continue;
            }
            let by_its_own = beyond(&all, &held);
            let whole = [beyond(&shipped, &by_its_own), beyond(&held, &shipped)].concat();
            findings.push(Finding {
                slug: AuditFindingSlug::HookMatcherNarrower.as_str().into(),
                severity: Severity::Minor,
                location: Location::file(path.to_path_buf()),
                message: format!(
                    "hook '{event}' runs '{}' for {}, and harnex's template runs it for {} too",
                    spelled(handler),
                    all.join("|"),
                    left_out.join("|")
                ),
                hint: Some(format!(
                    "run this handler, and no other its entry holds, for `{}`; or leave it if the \
                     project narrowed it",
                    whole.join("|")
                )),
            });
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hook template, as the document it merges into.
    fn shipped() -> Value {
        serde_json::json!({ "hooks": { "PreToolUse": [{
            "matcher": "Bash|Read|Edit",
            "hooks": [{ "type": "command", "command": "deliver", "args": [] }],
        }] } })
    }

    #[test]
    fn names_the_tools_a_shipped_handler_is_not_wired_for() {
        let left_out = |entries: &[(&str, &str)]| -> Vec<String> {
            let entries: Vec<Value> = entries
                .iter()
                .map(|(matcher, command)| {
                    let handler =
                        serde_json::json!({ "type": "command", "command": command, "args": [] });
                    serde_json::json!({ "matcher": matcher, "hooks": [handler] })
                })
                .collect();
            let settings = serde_json::json!({ "hooks": { "PreToolUse": entries } });
            let findings = audit(&settings.to_string()).into_iter();
            findings
                .inspect(|f| assert!(!f.severity.fails_gate(), "{f:?}"))
                .map(|finding| finding.message)
                .collect()
        };
        let narrower = left_out(&[("Read|Edit", "deliver")]);
        assert_eq!(narrower.len(), 1, "{narrower:?}");
        assert!(narrower[0].contains("for Bash too"), "{narrower:?}");
        let hint = |settings: &str| audit(settings).pop().and_then(|f| f.hint);
        let shipped = r#"{"type":"command","command":"deliver","args":[]}"#;
        let own = r#"{"type":"command","command":"deliver","args":[],"if":"Bash(git *)"}"#;
        let entry = |matcher: &str, handler: &str| {
            format!(r#"{{"matcher":"{matcher}","hooks":[{handler}]}}"#)
        };
        let wired =
            |entries: &[String]| format!(r#"{{"hooks":{{"PreToolUse":[{}]}}}}"#, entries.join(","));
        for left_to_the_project in [
            wired(&[entry("Read", own)]),
            wired(&[entry("Read|Edit", shipped), entry("Bash", own)]),
        ] {
            assert_eq!(hint(&left_to_the_project), None, "{left_to_the_project}");
        }
        for (entries, whole) in [
            (
                vec![entry("Read|Own|Edit", shipped)],
                "`Bash|Read|Edit|Own`",
            ),
            (
                vec![entry("Read", shipped), entry("Bash", own)],
                "`Read|Edit`",
            ),
        ] {
            let hint = hint(&wired(&entries)).expect("a hint");
            assert!(hint.contains(whole), "{hint}");
        }
        for covered in [
            &[("Edit|Bash|Read|Write", "deliver")][..],
            &[("Read|Edit", "deliver"), ("Bash", "deliver")],
            &[("*", "deliver")],
            &[("Read|Edit.*", "deliver")],
            &[("Read", "my-own")],
            &[],
        ] {
            assert!(left_out(covered).is_empty(), "{covered:?}");
        }
    }

    fn audit(json: &str) -> Vec<Finding> {
        let value: Value = serde_json::from_str(json).expect("test json parses");
        HookWiringAuditor::new(&[shipped()]).audit_value(&value, Path::new(".claude/settings.json"))
    }
}
