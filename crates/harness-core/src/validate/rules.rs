//! Validator for `.claude/rules/**/*.md`.
//!
//! A rule's load scope is decided by one fact: a rule whose `paths:` scopes
//! something (`path_globs::declares_scope`) loads only when a matching file
//! is read, and any other loads unconditionally. Every check here reads that
//! fact rather than a filename.
//!
//! Rules are discovered recursively per the memory spec, so a rule nested in
//! `.claude/rules/backend/` is governed exactly like a top-level one.
//!
//! Checks:
//! - Frontmatter parses as YAML.
//! - `paths:` is a glob string or a list of glob strings.
//! - A `paths:` that scopes the rule, unless its slug is declared in
//!   `always_loaded_slugs` (e.g., constitution).
//! - A `governs:` declaration, wherever one is made, has the shape
//!   `harness_core::governs` reads; `require_governs` demands one of a
//!   path-scoped rule. Whether a declared truth exists is `check`'s to ask,
//!   which has the tree.
//! - Always-loaded rules stay within `max_lines` — the spec's target for a
//!   file that enters every session's context.
//! - Path-scoped rules stay within `max_scoped_lines` when the project opts
//!   in; unbounded by default.
//! - A path-scoped rule whose whole file is longer than the runtime delivers
//!   whole ([`ON_DEMAND_CUT`]) is reported as advisory: the runtime tells
//!   Claude to read the rest, and a session with a larger context window cuts
//!   later. The file is counted as the memory page counts it, with `wc -m`.
//!
//! ## What this module refuses to do
//!
//! - Never apply the always-loaded budget to a path-scoped rule. The 200-line
//!   target governs unconditional context cost; a rule that is read only
//!   alongside the files it governs does not spend it, and auto-failing a
//!   cohesive long rule is a false positive on a correct harness.
//! - Never assert a budget on a rule whose frontmatter will not parse. The
//!   runtime then loads it as if it had no `paths:` (`always_loaded` counts
//!   it so), which is not the scope the author wrote, and the parse error
//!   already reported is the one defect to fix.

use std::path::Path;

use serde::Deserialize;

use crate::config::RulesPolicy;
use crate::envelope::{Finding, Location, Severity};
use crate::validate::frontmatter;
use crate::validate::path_globs::{DeclaredPaths, declares_scope, is_glob_shaped};

pub struct RuleValidator<'a> {
    policy: &'a RulesPolicy,
}

pub(crate) const RULE_DIRECTORY: &str = ".claude/rules";

/// Characters past which Claude Code delivers only the start of a rule it
/// loads on demand: the cut the memory page gives for a 200K-token context
/// window, the smallest it lists.
pub(crate) const ON_DEMAND_CUT: usize = 40_000;

/// The rule's identity for `always_loaded_slugs`: its path below
/// `.claude/rules/`, extension removed. A bare file stem would let one entry
/// exempt `style.md` and `vendor/style.md` at once now that discovery is
/// recursive, and those are two different rules.
fn rule_slug(path: &Path) -> String {
    let parts: Vec<&str> = path
        .components()
        .filter_map(|c| c.as_os_str().to_str())
        .collect();
    let below = parts
        .windows(2)
        .position(|w| w == [".claude", "rules"])
        .map(|i| parts[i + 2..].join("/"))
        .unwrap_or_else(|| parts.last().copied().unwrap_or_default().to_string());
    below
        .strip_suffix(".md")
        .unwrap_or(&below)
        .trim_start_matches('/')
        .to_string()
}

#[derive(Debug, Deserialize)]
pub(crate) struct RuleFrontmatter {
    #[serde(default)]
    pub(crate) paths: Option<yaml_serde::Value>,
}

impl<'a> RuleValidator<'a> {
    pub fn new(policy: &'a RulesPolicy) -> Self {
        Self { policy }
    }

    pub fn validate_file(&self, path: &Path) -> Vec<Finding> {
        let contents = match super::read_text(path) {
            Ok(contents) => contents,
            Err(finding) => return vec![finding],
        };
        self.validate_text(&contents, path)
    }

    pub fn validate_text(&self, content: &str, path: &Path) -> Vec<Finding> {
        let mut findings = Vec::new();
        let slug = rule_slug(path);

        let fm = match frontmatter::parse(content, path) {
            Ok(v) => v,
            Err(e) => {
                let hint = e.hint().map(String::from);
                findings.push(Finding {
                    slug: "rule-frontmatter-malformed".into(),
                    severity: Severity::Blocker,
                    location: Location::line(path.to_path_buf(), 1),
                    message: e.to_string(),
                    hint,
                });
                return findings;
            }
        };

        let (declares_paths, declares_governs, frontmatter_line) = match &fm {
            None => (false, false, 1),
            Some(fm) => match yaml_serde::from_str::<RuleFrontmatter>(&fm.yaml_text) {
                Ok(parsed) => {
                    let declares_governs =
                        match crate::governs::GovernsDecl::from_yaml(&fm.yaml_text) {
                            Ok(decls) => !decls.is_empty(),
                            Err(shape) => {
                                findings.push(Finding {
                                    slug: "rule-governs-invalid".into(),
                                    severity: Severity::Major,
                                    location: Location::line(path.to_path_buf(), fm.begin_line),
                                    message: shape.to_string(),
                                    hint: Some(
                                        "a declaration is `concept:` plus `live_truth:` (literal \
                                     project-relative paths, no globs) plus an optional \
                                     `decision_record:`, and a rule carries one or a list of \
                                     them — a malformed one governs nothing"
                                            .into(),
                                    ),
                                });
                                // Declared, however badly — the missing-declaration
                                // finding on top would be two findings for one defect.
                                true
                            }
                        };
                    if let Some(value) = &parsed.paths {
                        if is_glob_shaped(value) {
                            for defect in DeclaredPaths::read(value).err().unwrap_or_default() {
                                findings.push(Finding {
                                    slug: "rule-paths-invalid".into(),
                                    severity: Severity::Major,
                                    location: Location::line(path.to_path_buf(), fm.begin_line),
                                    message: format!("`paths:` glob {defect}"),
                                    hint: Some(defect.hint().into()),
                                });
                            }
                        } else {
                            findings.push(Finding {
                                slug: "rule-paths-invalid".into(),
                                severity: Severity::Major,
                                location: Location::line(path.to_path_buf(), fm.begin_line),
                                message: "`paths:` must be a glob string or a list of glob strings"
                                    .into(),
                                hint: Some(
                                    "write `paths: [\"src/**/*.ts\"]`; a value Claude Code cannot \
                                     read as globs leaves the rule loading unconditionally"
                                        .into(),
                                ),
                            });
                        }
                    }
                    (
                        declares_scope(parsed.paths.as_ref()),
                        declares_governs,
                        fm.begin_line,
                    )
                }
                Err(e) => {
                    findings.push(Finding {
                        slug: "rule-frontmatter-yaml-invalid".into(),
                        severity: Severity::Blocker,
                        location: Location::line(path.to_path_buf(), fm.begin_line),
                        message: format!("yaml parse: {e}"),
                        hint: Some(
                            "fix the YAML between the `---` fences; common causes: \
                             unquoted strings with `:`, tab indentation, missing list `- ` prefix"
                                .into(),
                        ),
                    });
                    return findings;
                }
            },
        };

        if self.policy.require_governs && declares_paths && !declares_governs {
            findings.push(Finding {
                slug: "rule-missing-governs".into(),
                severity: Severity::Major,
                location: Location::line(path.to_path_buf(), frontmatter_line),
                message: "path-scoped rule declares no `governs:`".into(),
                hint: Some(
                    "declare `concept:` and `live_truth:` — what this rule is truth about — \
                     or turn off [validate.rules].require_governs"
                        .into(),
                ),
            });
        }

        // When a rule loads is declared twice — by the file's own `paths:` and
        // by the project's always-loaded list — and the two must agree. Each
        // direction of disagreement changes what every session carries, and
        // neither shows up in the file anyone edited.
        let declared_always_loaded = self.policy.always_loaded_slugs.iter().any(|s| s == &slug);
        if !declares_paths && !declared_always_loaded {
            findings.push(Finding {
                slug: "rule-missing-paths-frontmatter".into(),
                severity: Severity::Major,
                location: Location::line(path.to_path_buf(), frontmatter_line),
                message: "rule has no `paths:` that scopes it and is not declared always-loaded"
                    .into(),
                hint: Some(
                    "add `paths: [...]` naming the files it governs, or list the slug under \
                     [validate.rules].always_loaded_slugs"
                        .into(),
                ),
            });
        }
        if declares_paths && declared_always_loaded {
            findings.push(Finding {
                slug: "rule-always-loaded-but-scoped".into(),
                severity: Severity::Major,
                location: Location::line(path.to_path_buf(), frontmatter_line),
                message: format!(
                    "`{slug}` is declared always-loaded and scopes itself with `paths:`"
                ),
                hint: Some(
                    "a scoped rule stops loading where nothing matches, and what was written \
                     against it keeps assuming it — drop the `paths:` key, or remove the slug \
                     from [validate.rules].always_loaded_slugs"
                        .into(),
                ),
            });
        }

        let total_lines = content.lines().count();
        if declares_paths {
            let length = content.chars().count();
            if length > ON_DEMAND_CUT {
                findings.push(Finding {
                    slug: "rule-cut-when-loaded".into(),
                    severity: Severity::Minor,
                    location: Location::file(path.to_path_buf()),
                    message: format!(
                        "{length} characters, the whole file as `wc -m` counts it; a session \
                         with a 200K-token context window delivers the first {ON_DEMAND_CUT} \
                         and tells Claude to Read the rest"
                    ),
                    hint: Some(
                        "split it into rules scoped to the paths each part governs — each \
                         file is cut on its own"
                            .into(),
                    ),
                });
            }
            if let Some(cap) = self.policy.max_scoped_lines
                && total_lines > cap
            {
                findings.push(Finding {
                    slug: "rule-too-long".into(),
                    severity: Severity::Minor,
                    location: Location::file(path.to_path_buf()),
                    message: format!(
                        "{total_lines} lines exceeds max_scoped_lines={cap} for a path-scoped rule"
                    ),
                    hint: Some(
                        "review for domain mixing; split only if the rule covers separable topics"
                            .into(),
                    ),
                });
            }
        } else if total_lines > self.policy.max_lines {
            findings.push(Finding {
                slug: "rule-too-long".into(),
                severity: Severity::Major,
                location: Location::file(path.to_path_buf()),
                message: format!(
                    "{total_lines} lines exceeds max_lines={} for an always-loaded rule",
                    self.policy.max_lines
                ),
                hint: Some(
                    "scope the rule with `paths:`, or move detail to a referenced file — \
                     an always-loaded rule spends its length on every session"
                        .into(),
                ),
            });
        }

        findings
    }
}

impl<'p> crate::validate::SurfaceValidator<'p> for RuleValidator<'p> {
    type Policy = RulesPolicy;
    const SLUG: &'static str = "validate.rules";
    const GLOB: &'static str = ".claude/rules/**/*.md";

    fn policy(config: &'p crate::config::Config) -> Option<&'p Self::Policy> {
        config.validate.as_ref()?.rules.as_ref()
    }

    fn build(policy: &'p Self::Policy) -> Self {
        Self::new(policy)
    }

    fn validate_path(&self, path: &Path) -> Vec<Finding> {
        self.validate_file(path)
    }
}

#[cfg(test)]
mod scope_tests {
    use super::*;

    #[test]
    fn scope_directory_matches_validator_discovery() {
        assert_eq!(
            <RuleValidator as crate::validate::SurfaceValidator>::GLOB,
            format!("{RULE_DIRECTORY}/**/*.md")
        );
    }
}
