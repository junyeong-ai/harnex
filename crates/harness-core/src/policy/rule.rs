//! # rule — the Claude Code permission rule grammar
//!
//! A permission rule is `Tool` or `Tool(specifier)`, and Claude Code does not
//! apply every rule a settings file holds. It skips some as it loads the file:
//! text in neither form, an allow whose tool name is a wildcard, an MCP rule
//! with parentheses that is not a deny or an ask on one parameter of one tool,
//! and a `WebFetch` specifier that is no `domain:`. It accepts others and never
//! reads them: a path rule for a tool the file permission checks skip, and a
//! specifier naming a tool's primary content field. Each reads as a guardrail
//! and enforces nothing, which is the worst failure a deny rule has — the
//! operator believes a path is closed.
//!
//! A second failure reads: a `Bash` body whose reach differs from what its
//! spelling reads as to a person. The legacy `:*` suffix reads as a
//! namespace glob and matches as a word-boundary prefix, and a wildcard
//! matches across whitespace so literal text after one anchors only the
//! command's end (spec-facts § Bash matching, /en/permissions). Both function —
//! the operator just holds a different rule than the one they wrote.
//!
//! Every surface that writes, generates, or inspects a rule asks
//! [`PermissionRule::effect`] and [`PermissionRule::misleading`] rather
//! than matching on the string, so the grammar has one owner and a rule
//! that cannot be honored — or reads as one it is not — is refused where
//! it is declared instead of shipping into a settings file.
//!
//! ## What this module refuses to do
//!
//! - Never guess at an undocumented shape. The closed sets below are exactly
//!   what /en/permissions enumerates; a tool absent from them is consulted as
//!   far as this crate is concerned, because a false "your rule does nothing"
//!   costs more than a missed one.
//! - Never infer a rewrite that is not mechanical. A file-tool path rule maps
//!   onto its consulted tool unchanged; a content-field rule does not, so it
//!   is reported without one.

/// File-editing tools whose path rules the permission checks never consult,
/// because `Edit(path)` already covers every built-in tool that edits files.
pub const COVERED_BY_EDIT_RULES: &[&str] = &["MultiEdit", "NotebookEdit", "Write"];

/// File-searching tools whose path rules the permission checks never consult,
/// because `Read(path)` already covers them.
pub const COVERED_BY_READ_RULES: &[&str] = &["Glob", "Grep"];

/// Each tool's primary content field, `Tool:field`. `Tool(param:value)`
/// matching refuses exactly these — a content match is bypassable by a
/// compound command — so a rule naming one is ignored.
pub const PRIMARY_CONTENT_FIELDS: &[&str] = &[
    "Bash:command",
    "Edit:file_path",
    "Glob:path",
    "Grep:path",
    "NotebookEdit:notebook_path",
    "PowerShell:command",
    "Read:file_path",
    "WebFetch:url",
    "Write:file_path",
];

/// Every closed set this module reads from the permissions page, labelled.
/// The measurement stamp digests exactly this list.
pub const SPEC_SETS: &[(&str, &[&str])] = &[
    ("covered-by-edit-rules", COVERED_BY_EDIT_RULES),
    ("covered-by-read-rules", COVERED_BY_READ_RULES),
    ("primary-content-fields", PRIMARY_CONTENT_FIELDS),
];

/// Whether Claude Code applies a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleEffect {
    /// A permission check consults the rule.
    Consulted,
    /// No permission check ever reads the rule.
    Inert(InertRule),
}

/// A rule Claude Code never applies, and what to write instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InertRule {
    pub reason: InertReason,
    /// The same intent spelled where a check reads it, when the rewrite is
    /// mechanical. `None` when only the tool's own specifier syntax can
    /// express it and this module would have to invent the translation.
    pub rewrite_as: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InertReason {
    /// Neither `Tool` nor `Tool(specifier)`: a parenthesis is missing, or text
    /// follows the closing one.
    Malformed,
    /// An allow whose tool name is a wildcard, other than over the tools of one
    /// MCP server it names.
    WildcardAllow,
    /// Parentheses on an MCP rule that are not a deny's or an ask's around one
    /// parameter of one tool.
    McpParentheses,
    /// A `WebFetch` specifier that names no host after `domain:`.
    WebFetchHost,
    /// File permission checks consult `Read(path)` and `Edit(path)` only.
    UnconsultedFileTool { consulted: &'static str },
    /// The specifier names the tool's primary content field. `consulted` is
    /// the tool whose path rules cover this one, for a tool whose own are
    /// never read.
    PrimaryContentField {
        field: &'static str,
        consulted: Option<&'static str>,
    },
}

impl InertRule {
    /// Why no check reads the rule.
    pub fn reason_text(&self) -> String {
        match self.reason {
            InertReason::Malformed => "it is neither `Tool` nor `Tool(specifier)`, so Claude Code \
                 skips it as it loads the settings"
                .to_string(),
            InertReason::WildcardAllow => "Claude Code skips an allow whose tool name is a \
                 wildcard, unless it stands after a literal `mcp__<server>__`"
                .to_string(),
            InertReason::McpParentheses => "Claude Code skips an MCP rule with parentheses, \
                 unless it is a deny or an ask on one parameter of one tool"
                .to_string(),
            InertReason::WebFetchHost => {
                "a `WebFetch` rule matches a host name after `domain:` and nothing else".to_string()
            }
            InertReason::UnconsultedFileTool { consulted } => format!(
                "file permission checks consult `Read(path)` and `Edit(path)` only, and \
                 `{consulted}` already covers this tool"
            ),
            InertReason::PrimaryContentField { field, .. } => format!(
                "`{field}` is the tool's primary content field, which parameter matching refuses"
            ),
        }
    }

    /// What to write in its place.
    pub fn hint(&self) -> String {
        match (&self.reason, &self.rewrite_as) {
            (_, Some(rewrite)) => format!("state it as `{rewrite}`"),
            (InertReason::Malformed, None) => {
                "write it as `Tool(specifier)`, ending at the closing parenthesis; parentheses \
                 inside the specifier are literal"
                    .to_string()
            }
            (InertReason::WildcardAllow, None) => {
                "allow each tool in a rule of its own, or some of one server's as \
                 `mcp__<server>__<pattern>`, where `*` alone allows them all"
                    .to_string()
            }
            (InertReason::McpParentheses, None) => {
                "deny or ask as `mcp__<server>__<tool>(<parameter>:<value>)`, or drop the \
                 parentheses to match every call"
                    .to_string()
            }
            (InertReason::WebFetchHost, None) => {
                "write it as `WebFetch(domain:<host>)`".to_string()
            }
            (
                InertReason::PrimaryContentField {
                    field,
                    consulted: Some(consulted),
                },
                None,
            ) => {
                format!("drop the `{field}:` parameter and write the path as `{consulted}(<path>)`")
            }
            (
                InertReason::PrimaryContentField {
                    field,
                    consulted: None,
                },
                None,
            ) => {
                format!("drop the `{field}:` parameter and use the tool's own specifier syntax")
            }
            (InertReason::UnconsultedFileTool { consulted }, None) => {
                format!("write the path as `{consulted}(<path>)`")
            }
        }
    }
}

/// Which permissions array a rule was authored in. A spelling can be a
/// defect in one direction and the fail-safe idiom in another: an allow
/// that reaches further than it reads grants silently, while a deny that
/// reaches further still refuses — which is the direction the baseline
/// profile writes deliberately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleDirection {
    Allow,
    Ask,
    Deny,
}

/// A rule a permission check reads, whose reach differs from what the
/// spelling reads as to a person. Both shapes are documented behaviour of the
/// matcher (spec-facts § Bash matching, /en/permissions): the rule functions, so
/// [`RuleEffect`] calls it consulted — this is the second question, asked
/// beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MisleadingRule {
    pub reason: MisleadingReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MisleadingReason {
    /// The body ends in `:*`, which reads as a namespace glob and matches as
    /// a word-boundary prefix: `Bash(pnpm gate:*)` grants `pnpm gate` and
    /// `pnpm gate <args>`, never `pnpm gate:fast`.
    LegacyColonWildcard { prefix: String },
    /// Literal text follows a wildcard. The wildcard matches across
    /// whitespace, so that text anchors the end of the command and nothing
    /// else — the middle takes any arguments, options included.
    TailAfterWildcard { tail: String },
}

impl MisleadingRule {
    /// How the rule's reach differs from its reading.
    pub fn reason_text(&self) -> String {
        match &self.reason {
            MisleadingReason::LegacyColonWildcard { prefix } => format!(
                "the legacy `:*` suffix is a word-boundary prefix, not a namespace glob — it \
                 grants `{prefix}` and `{prefix} <args>`, never `{prefix}:<suffix>`"
            ),
            MisleadingReason::TailAfterWildcard { tail } => format!(
                "the wildcard matches across whitespace, so `{tail}` anchors the end of the \
                 command and nothing else — the middle takes any arguments, options included"
            ),
        }
    }

    /// What to write in its place.
    pub fn hint(&self) -> String {
        match &self.reason {
            MisleadingReason::LegacyColonWildcard { prefix } => format!(
                "write `{prefix} *` for the word-boundary prefix it matches as, or `{prefix}*` \
                 for the namespace glob it reads as"
            ),
            MisleadingReason::TailAfterWildcard { .. } => {
                "state the command exactly, or drop the rule so it prompts".to_string()
            }
        }
    }
}

/// A run of literal text, or a wildcard operator between runs, in a Bash
/// rule body. `**/` runs collapse into the `/` that opens them and a lone
/// `*` stands alone, mirroring the matcher's compiler — a character-wise
/// reader would count the second star of `**` as text placed after a
/// wildcard, which is exactly the misreading this tokenizer exists to avoid.
enum BodyToken {
    Literal(String),
    Wildcard,
}

fn tokenize_bash_body(body: &str) -> Vec<BodyToken> {
    let collapsed: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = collapsed.chars().collect();
    let mut tokens = Vec::new();
    let mut literal = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && matches!(chars.get(i + 1), Some('*') | Some('\\')) {
            literal.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if chars[i] == '/' {
            let mut end = i + 1;
            while chars[end..].starts_with(&['*', '*', '/']) {
                end += 3;
            }
            if end > i + 1 {
                if !literal.is_empty() {
                    tokens.push(BodyToken::Literal(std::mem::take(&mut literal)));
                }
                tokens.push(BodyToken::Wildcard);
                i = end;
                continue;
            }
        }
        if chars[i] == '*' {
            if !literal.is_empty() {
                tokens.push(BodyToken::Literal(std::mem::take(&mut literal)));
            }
            tokens.push(BodyToken::Wildcard);
            i += 1;
            continue;
        }
        literal.push(chars[i]);
        i += 1;
    }
    if !literal.is_empty() {
        tokens.push(BodyToken::Literal(literal));
    }
    tokens
}

/// The visible text a body places after its first wildcard, if any does.
/// A literal that trims to nothing anchors nothing a reader can see, so it
/// does not count as a tail.
fn tail_after_wildcard(body: &str) -> Option<String> {
    let tokens = tokenize_bash_body(body);
    let first = tokens
        .iter()
        .position(|t| matches!(t, BodyToken::Wildcard))?;
    tokens[first + 1..].iter().find_map(|t| match t {
        BodyToken::Literal(text) => {
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        BodyToken::Wildcard => None,
    })
}

/// A parsed permission rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionRule<'a> {
    tool: &'a str,
    /// What the parentheses hold, as written.
    parenthesized: Option<&'a str>,
}

impl<'a> PermissionRule<'a> {
    /// Split a rule into its tool and what its parentheses hold.
    ///
    /// Total by construction: text in neither documented form keeps its stray
    /// parenthesis in the tool, which [`Self::effect`] reports.
    pub fn parse(rule: &'a str) -> Self {
        match rule.strip_suffix(')').and_then(|r| r.split_once('(')) {
            Some((tool, parenthesized)) => Self {
                tool,
                parenthesized: Some(parenthesized),
            },
            None => Self {
                tool: rule,
                parenthesized: None,
            },
        }
    }

    pub fn tool(&self) -> &'a str {
        self.tool
    }

    /// `None` for `Tool(*)` too, which is equivalent to `Tool`.
    pub fn specifier(&self) -> Option<&'a str> {
        self.parenthesized.filter(|text| *text != "*")
    }

    /// Whether a permission check reads this rule, written in `direction`.
    pub fn effect(&self, direction: RuleDirection) -> RuleEffect {
        if let Some(reason) = self.skipped(direction) {
            return RuleEffect::Inert(InertRule {
                reason,
                rewrite_as: None,
            });
        }
        let Some(specifier) = self.specifier() else {
            return RuleEffect::Consulted;
        };
        if let Some(field) = self.primary_content_field(specifier) {
            return RuleEffect::Inert(InertRule {
                reason: InertReason::PrimaryContentField {
                    field,
                    consulted: self.consulted_file_tool(),
                },
                rewrite_as: None,
            });
        }
        if self.tool == "WebFetch"
            && (!specifier.starts_with("domain:") || specifier.contains("://"))
        {
            return RuleEffect::Inert(InertRule {
                reason: InertReason::WebFetchHost,
                rewrite_as: None,
            });
        }
        // A deny or an ask rule on another of the tool's parameters is read
        // on any built-in tool, a file tool too. An allow rule keeps the
        // tool's own specifier syntax, which for a file tool is a path.
        let names_parameter = direction != RuleDirection::Allow && parameter(specifier).is_some();
        if let Some(consulted) = self.consulted_file_tool()
            && !names_parameter
        {
            // An allow rule naming a parameter asked for a match no allow makes,
            // so it holds no path to carry over.
            return RuleEffect::Inert(InertRule {
                reason: InertReason::UnconsultedFileTool { consulted },
                rewrite_as: parameter(specifier)
                    .is_none()
                    .then(|| format!("{consulted}({specifier})")),
            });
        }
        RuleEffect::Consulted
    }

    /// Why Claude Code skips the rule as it loads the settings, if it does.
    fn skipped(&self, direction: RuleDirection) -> Option<InertReason> {
        if self.tool.contains(['(', ')']) {
            return Some(InertReason::Malformed);
        }
        let mcp = self.tool.strip_prefix("mcp__");
        // An MCP server, and what stands for its tools.
        let server_tool = mcp.and_then(|name| name.split_once("__"));
        let wildcard = self.tool.contains('*');
        if direction == RuleDirection::Allow
            && wildcard
            && server_tool.is_none_or(|(server, _)| server.contains('*'))
        {
            return Some(InertReason::WildcardAllow);
        }
        let parenthesized = mcp.and(self.parenthesized)?;
        let one_tool = server_tool.is_some() && !wildcard;
        let one_parameter = parenthesized.split_once(':').is_some_and(|(name, value)| {
            let url = value.starts_with("//")
                && matches!(name.to_ascii_lowercase().as_str(), "http" | "https");
            names_a_field(name.trim(), &['_', '-', '.']) && !value.trim().is_empty() && !url
        });
        (direction == RuleDirection::Allow || !one_tool || !one_parameter)
            .then_some(InertReason::McpParentheses)
    }

    /// Whether the rule's reach differs from what its spelling reads as.
    ///
    /// Asked beside [`Self::effect`], never instead of it: a rule no check
    /// reads has nothing to mislead about, so an inert rule answers `None`
    /// here and the caller surfaces the inertness. Only `Bash` bodies carry
    /// the two shapes. The tail check runs on `Allow` only — a
    /// deny or an ask that reaches further than it reads still refuses or
    /// still asks, and the baseline deny writes that shape deliberately.
    pub fn misleading(&self, direction: RuleDirection) -> Option<MisleadingRule> {
        if self.tool != "Bash" || self.effect(direction) != RuleEffect::Consulted {
            return None;
        }
        let body = self.specifier()?;
        if let Some(prefix) = body.strip_suffix(":*") {
            // A bare `:*` has no prefix to be legacy for, and a prefix
            // spanning a line terminator is one the matcher's own legacy
            // pattern cannot reach — both read as an exact command,
            // misleading nobody. The suffix still shadows the wildcard
            // reading either way.
            if prefix.is_empty() || prefix.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
                return None;
            }
            return Some(MisleadingRule {
                reason: MisleadingReason::LegacyColonWildcard {
                    prefix: prefix.to_string(),
                },
            });
        }
        if direction == RuleDirection::Allow
            && let Some(tail) = tail_after_wildcard(body)
        {
            return Some(MisleadingRule {
                reason: MisleadingReason::TailAfterWildcard { tail },
            });
        }
        None
    }

    /// The `Bash` command this rule governs, stripped of the equivalent
    /// trailing wildcard spellings so `Bash(rm *)`, `Bash(rm:*)` and
    /// `Bash(rm)` reduce alike. `None` for every other tool.
    pub fn bash_base(&self) -> Option<String> {
        (self.tool == "Bash").then_some(())?;
        Some(
            self.specifier()?
                .trim_end_matches('*')
                .trim_end_matches(':')
                .trim()
                .to_string(),
        )
    }

    fn consulted_file_tool(&self) -> Option<&'static str> {
        if COVERED_BY_EDIT_RULES.contains(&self.tool) {
            return Some("Edit");
        }
        if COVERED_BY_READ_RULES.contains(&self.tool) {
            return Some("Read");
        }
        None
    }

    fn primary_content_field(&self, specifier: &str) -> Option<&'static str> {
        let named = parameter(specifier)?;
        PRIMARY_CONTENT_FIELDS
            .iter()
            .copied()
            .filter_map(|entry| entry.split_once(':'))
            .find(|(tool, field)| *tool == self.tool && *field == named)
            .map(|(_, field)| field)
    }
}

/// The input parameter a `Tool(param:value)` specifier names: the text before
/// its first `:`, trimmed, where that reads as a field name — letters, digits,
/// `_` and `-`, as in Grep's `-i`. A path names none. A path that happens to
/// read as one is taken for a parameter, which can only leave an inert rule
/// unreported.
fn parameter(specifier: &str) -> Option<&str> {
    let name = specifier.split_once(':')?.0.trim();
    names_a_field(name, &['_', '-']).then_some(name)
}

/// Whether `name` holds letters, digits and `punctuation` alone.
fn names_a_field(name: &str, punctuation: &[char]) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || punctuation.contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rule's effect as a deny, the direction a guardrail is written in.
    fn effect(rule: &str) -> RuleEffect {
        PermissionRule::parse(rule).effect(RuleDirection::Deny)
    }

    fn inert(rule: &str) -> InertRule {
        match effect(rule) {
            RuleEffect::Inert(i) => i,
            RuleEffect::Consulted => panic!("'{rule}' should be inert"),
        }
    }

    #[test]
    fn a_bare_tool_name_parses_without_a_specifier() {
        let r = PermissionRule::parse("Bash");
        assert_eq!(r.tool(), "Bash");
        assert_eq!(r.specifier(), None);
    }

    #[test]
    fn a_specifier_is_split_from_its_tool() {
        let r = PermissionRule::parse("Bash(npm run *)");
        assert_eq!(r.tool(), "Bash");
        assert_eq!(r.specifier(), Some("npm run *"));
    }

    #[test]
    fn an_mcp_rule_carries_no_specifier() {
        for rule in ["mcp__server", "mcp__server__tool", "mcp__server__*"] {
            let r = PermissionRule::parse(rule);
            assert_eq!(r.tool(), rule);
            assert_eq!(r.specifier(), None);
        }
    }

    #[test]
    fn a_star_specifier_is_the_bare_tool_form() {
        // `Bash(*)` is documented as equivalent to `Bash`. Reading it as a
        // path would make `Write(*)` — a tool-level rule someone reasonably
        // writes — report as a rule that does nothing.
        assert_eq!(PermissionRule::parse("Write(*)").specifier(), None);
        assert_eq!(effect("Write(*)"), RuleEffect::Consulted);
        assert_eq!(effect("Bash(*)"), RuleEffect::Consulted);
    }

    #[test]
    fn a_rule_claude_code_skips_is_inert_and_its_valid_neighbour_is_not() {
        use RuleDirection::{Allow, Ask, Deny};
        for (reason, directions, skipped, neighbours) in [
            (
                InertReason::Malformed,
                &[Allow, Ask, Deny][..],
                &["Read(.env", "Read .env)", "Bash(ls) x", "Read(.env) "][..],
                &["Read(.env)", "Edit(./Finance (2024)/**)", "Read(a(b)"][..],
            ),
            (
                InertReason::WildcardAllow,
                &[Allow],
                &["*", "B*", "mcp__*", "mcp__github*", "mcp__git*__get"],
                &["mcp__github__*", "mcp__github__get_*", "Bash(ls *)"],
            ),
            (
                InertReason::McpParentheses,
                &[Allow],
                &["mcp__github__create(repo:x)", "mcp__github__create(*)"],
                &["mcp__github", "mcp__github__create"],
            ),
            (
                InertReason::McpParentheses,
                &[Ask, Deny],
                &[
                    "mcp__github(repo:x)",
                    "mcp__github__*(repo:x)",
                    "mcp__github__create(repo)",
                    "mcp__github__create(repo:)",
                    "mcp__github__create(:*)",
                    "mcp__github__create(*)",
                    "mcp__fetch__get(https://example.com/*)",
                    "mcp__fs__read(~/.ssh/a:b)",
                ],
                &[
                    "mcp__github__create(repo:acme-private*)",
                    "mcp__fetch__get(page.url:https://example.com/*)",
                    "mcp__fs__read(path://server/share/**)",
                    "mcp__*",
                    "B*",
                ],
            ),
            (
                InertReason::WebFetchHost,
                &[Allow, Ask, Deny],
                &[
                    "WebFetch(example.com)",
                    "WebFetch(https://example.com)",
                    "WebFetch(domain:https://example.com)",
                    "WebFetch(domain://example.com)",
                ],
                &["WebFetch(domain:*.example.com)", "WebFetch(*)", "WebFetch"],
            ),
        ] {
            for &direction in directions {
                let reason_of = |rule| match PermissionRule::parse(rule).effect(direction) {
                    RuleEffect::Inert(inert) => Some(inert.reason),
                    RuleEffect::Consulted => None,
                };
                for rule in skipped {
                    assert_eq!(reason_of(rule), Some(reason), "{direction:?} {rule}");
                }
                for rule in neighbours {
                    assert_eq!(reason_of(rule), None, "{direction:?} {rule}");
                }
            }
        }
    }

    #[test]
    fn a_path_rule_for_an_unconsulted_file_tool_is_inert() {
        // The page's own example: a `Grep(docs/**)` deny does not stop Grep.
        assert_eq!(
            inert("Grep(docs/**)").rewrite_as.as_deref(),
            Some("Read(docs/**)")
        );
        // A colon after no field name is part of a path.
        for rule in ["Write(:x)", "Write(dir/name:x)"] {
            assert!(
                matches!(
                    effect(rule),
                    RuleEffect::Inert(InertRule {
                        reason: InertReason::UnconsultedFileTool { consulted: "Edit" },
                        ..
                    })
                ),
                "{rule}"
            );
        }
        for tool in COVERED_BY_EDIT_RULES {
            let rule = format!("{tool}(/secrets/**)");
            assert_eq!(
                inert(&rule).rewrite_as.as_deref(),
                Some("Edit(/secrets/**)"),
                "{rule}"
            );
        }
        for tool in COVERED_BY_READ_RULES {
            let rule = format!("{tool}(/secrets/**)");
            assert_eq!(
                inert(&rule).rewrite_as.as_deref(),
                Some("Read(/secrets/**)"),
                "{rule}"
            );
        }
    }

    #[test]
    fn the_consulted_file_tools_are_consulted() {
        for rule in ["Read(.env)", "Edit(*.pem)", "Edit(~/.ssh/*)"] {
            assert_eq!(effect(rule), RuleEffect::Consulted, "{rule}");
        }
    }

    #[test]
    fn a_primary_content_field_rule_is_inert_without_a_rewrite() {
        let i = inert("Bash(command:rm *)");
        assert_eq!(
            i.reason,
            InertReason::PrimaryContentField {
                field: "command",
                consulted: None
            }
        );
        assert_eq!(
            i.rewrite_as, None,
            "no mechanical rewrite exists — inventing one risks widening the rule"
        );
        for rule in [
            "Read(file_path:.env)",
            "Edit(file_path:.env)",
            "Grep(path:src)",
            "Write(file_path:.env)",
            "Glob(path:src)",
            "NotebookEdit(notebook_path:a.ipynb)",
            "PowerShell(command:Remove-Item *)",
            "WebFetch(url:https://example.com)",
        ] {
            assert!(matches!(
                effect(rule),
                RuleEffect::Inert(InertRule {
                    reason: InertReason::PrimaryContentField { .. },
                    ..
                })
            ));
        }
        // A file tool's path rules are another tool's, so the hint names it.
        for (rule, says) in [
            ("Write(file_path:.env)", "`Edit(<path>)`"),
            ("Grep(path:src)", "`Read(<path>)`"),
            ("Bash(command:rm *)", "the tool's own specifier syntax"),
        ] {
            assert!(
                inert(rule).hint().contains(says),
                "{rule}: {}",
                inert(rule).hint()
            );
        }
    }

    #[test]
    fn a_parameter_rule_on_any_other_field_is_consulted() {
        // `Tool(param:value)` is the documented deny/ask matcher. Only the
        // primary content field is refused, so flagging the rest would call
        // a working guardrail dead.
        for rule in [
            "Agent(model:opus)",
            "Agent(isolation:worktree)",
            "Bash(run_in_background:true)",
            "WebFetch(domain:github.com)",
            "Write(content:*PRIVATE KEY*)",
            "Grep(pattern:password)",
            "Glob(pattern:*.pem)",
            "Grep(-i:true)",
        ] {
            assert_eq!(effect(rule), RuleEffect::Consulted, "{rule}");
        }
        assert_eq!(
            PermissionRule::parse("Grep(pattern:password)").effect(RuleDirection::Ask),
            RuleEffect::Consulted
        );
        // An allow rule keeps each tool's own specifier syntax, which on a
        // file tool is a path.
        for rule in ["Write(content:*PRIVATE KEY*)", "Glob(pattern:*.pem)"] {
            assert!(
                matches!(
                    PermissionRule::parse(rule).effect(RuleDirection::Allow),
                    RuleEffect::Inert(InertRule {
                        reason: InertReason::UnconsultedFileTool { .. },
                        rewrite_as: None,
                    })
                ),
                "{rule}"
            );
        }
        assert_eq!(
            PermissionRule::parse("Agent(model:opus)").effect(RuleDirection::Allow),
            RuleEffect::Consulted
        );
    }

    #[test]
    fn a_trailing_colon_wildcard_is_not_a_parameter_rule() {
        // `Bash(ls:*)` ≡ `Bash(ls *)`; the field check reads the name before
        // the colon, and `ls` is not a Bash input field.
        assert_eq!(effect("Bash(ls:*)"), RuleEffect::Consulted);
        assert_eq!(effect("Bash(git push:*)"), RuleEffect::Consulted);
    }

    #[test]
    fn whitespace_around_the_parameter_colon_is_ignored() {
        assert!(matches!(
            effect("Bash(command :rm *)"),
            RuleEffect::Inert(_)
        ));
    }

    #[test]
    fn bash_base_collapses_the_equivalent_wildcard_spellings() {
        for rule in ["Bash(rm *)", "Bash(rm:*)", "Bash(rm)"] {
            assert_eq!(
                PermissionRule::parse(rule).bash_base().as_deref(),
                Some("rm"),
                "{rule}"
            );
        }
        assert_eq!(PermissionRule::parse("Read(.env)").bash_base(), None);
        assert_eq!(PermissionRule::parse("Bash").bash_base(), None);
    }

    #[test]
    fn a_scoped_bash_rule_keeps_its_longer_base() {
        assert_eq!(
            PermissionRule::parse("Bash(curl https://api *)")
                .bash_base()
                .as_deref(),
            Some("curl https://api")
        );
    }

    fn misleads(rule: &str, direction: RuleDirection) -> Option<MisleadingReason> {
        PermissionRule::parse(rule)
            .misleading(direction)
            .map(|m| m.reason)
    }

    #[test]
    fn the_legacy_colon_wildcard_misleads_in_every_direction() {
        // The permissions page: `Bash(ls:*)` "matches the same commands as
        // `Bash(ls *)`", so `X:*` is a word-boundary prefix — `Bash(pnpm gate:*)`
        // grants `pnpm gate <args>` and never reaches `pnpm gate:fast`. The
        // spelling misreads whichever array carries it: an allow grants other
        // than it says, a deny leaves open what it reads as closing.
        for direction in [
            RuleDirection::Allow,
            RuleDirection::Ask,
            RuleDirection::Deny,
        ] {
            assert_eq!(
                misleads("Bash(pnpm gate:*)", direction),
                Some(MisleadingReason::LegacyColonWildcard {
                    prefix: "pnpm gate".into()
                }),
                "{direction:?}"
            );
        }
        let m = PermissionRule::parse("Bash(pnpm gate:*)")
            .misleading(RuleDirection::Allow)
            .unwrap();
        assert!(m.reason_text().contains("never `pnpm gate:<suffix>`"));
        assert!(m.hint().contains("`pnpm gate *`") && m.hint().contains("`pnpm gate*`"));
    }

    #[test]
    fn a_tail_after_a_wildcard_misleads_only_where_it_grants() {
        // The permissions page: a `*` "matches any text, including spaces", so the literal
        // after one anchors only the end — `Bash(pnpm --filter * dev)` reads
        // as one package name and grants `pnpm --filter x exec … dev`. A deny
        // spelled that way reaches further and still refuses, which is the
        // fail-safe direction the baseline writes deliberately.
        assert_eq!(
            misleads("Bash(pnpm --filter * dev)", RuleDirection::Allow),
            Some(MisleadingReason::TailAfterWildcard { tail: "dev".into() })
        );
        assert_eq!(
            misleads("Bash(pnpm --filter * dev)", RuleDirection::Deny),
            None
        );
        assert_eq!(
            misleads("Bash(pnpm --filter * dev)", RuleDirection::Ask),
            None
        );
        assert_eq!(
            misleads("Bash(gcloud * projects delete *)", RuleDirection::Deny),
            None
        );
    }

    #[test]
    fn the_sanctioned_spellings_mislead_nowhere() {
        // Trailing star (the prefix-plus-arguments idiom), an exact command,
        // a leading wildcard whose tail is its whole point of reference on
        // the deny side, and an escaped star that is literal text.
        for rule in [
            "Bash(git commit -m *)",
            "Bash(npm run build)",
            "Bash(curl https://api *)",
            "Bash(echo \\* rest)",
        ] {
            assert_eq!(misleads(rule, RuleDirection::Allow), None, "{rule}");
        }
        assert_eq!(misleads("Read(.env)", RuleDirection::Allow), None);
        assert_eq!(misleads("Bash", RuleDirection::Allow), None);
    }

    #[test]
    fn an_inert_rule_is_inert_before_it_is_misleading() {
        // `Bash(command:*)` ends in `:*` AND names the primary content
        // field; the check no reader consults is the finding, and reporting
        // both would prescribe two rewrites for one rule.
        assert!(matches!(effect("Bash(command:*)"), RuleEffect::Inert(_)));
        assert_eq!(misleads("Bash(command:*)", RuleDirection::Allow), None);
    }

    #[test]
    fn a_bare_colon_star_is_exact_and_an_invisible_tail_is_no_tail() {
        // `:*` strips to an empty prefix — the matcher reads it as an exact
        // command, and a finding about it would prescribe rewrites of
        // nothing. A tail that trims to whitespace anchors nothing a reader
        // can see; the next visible literal, if any, is the tail.
        assert_eq!(misleads("Bash(:*)", RuleDirection::Allow), None);
        assert_eq!(misleads("Bash(foo\nbar:*)", RuleDirection::Allow), None);
        assert_eq!(
            misleads("Bash(foo\u{2028}bar:*)", RuleDirection::Allow),
            None
        );
        assert_eq!(misleads("Bash(a * *)", RuleDirection::Allow), None);
        assert_eq!(
            misleads("Bash(a * * b)", RuleDirection::Allow),
            Some(MisleadingReason::TailAfterWildcard { tail: "b".into() })
        );
    }

    #[test]
    fn a_globstar_run_reads_as_one_wildcard() {
        // The second star of `**` and the slashes of a `/**/` run are the
        // operator's own spelling, not text placed after a wildcard — while
        // a literal beyond the run still anchors only the end.
        assert_eq!(misleads("Bash(cat /logs/**)", RuleDirection::Allow), None);
        assert_eq!(
            misleads("Bash(cat /logs/**/latest)", RuleDirection::Allow),
            Some(MisleadingReason::TailAfterWildcard {
                tail: "latest".into()
            })
        );
    }

    #[test]
    fn every_content_field_entry_names_a_tool_and_a_field() {
        for entry in PRIMARY_CONTENT_FIELDS {
            let (tool, field) = entry
                .split_once(':')
                .unwrap_or_else(|| panic!("'{entry}' must be spelled `Tool:field`"));
            assert!(!tool.is_empty() && !field.is_empty(), "{entry}");
        }
    }

    #[test]
    fn no_tool_is_covered_by_both_read_and_edit_rules() {
        for tool in COVERED_BY_EDIT_RULES {
            assert!(
                !COVERED_BY_READ_RULES.contains(tool),
                "'{tool}' cannot defer to two consulted tools"
            );
        }
    }
}
