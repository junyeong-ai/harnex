//! # export — JSON Schema emission for downstream codegen
//!
//! Emits JSON Schema (draft 2020-12) for every [`SchemaTarget`] — `harness.toml`
//! for IDE autocomplete, the envelope and each payload a command emits for
//! typed clients — from the types themselves.
//!
//! ## What this module refuses to do
//!
//! - Never invent schema content — every emitted schema either comes from
//!   `schemars::schema_for!` on a `JsonSchema`-deriving type or from a
//!   hand-rolled function whose vocabulary is asserted by a test.
//! - Never make network calls or load remote schemas.

use std::borrow::Cow;

use serde::Serialize;
use serde_json::Value;

use crate::ask::answers::Outcome;
use crate::ask::asks::Asks;
use crate::ask::current::Current;
use crate::ask::words::Words;
use crate::config::Config;
use crate::envelope::{EnvelopeShape, Finding, ListResponse};
use crate::error::ErrorCode;
use crate::policy::PermissionsBlock;
use crate::session::{BaselineDiff, BaselineTrend, SessionFacts, SubmissionWindow};
use crate::trend::Trend;
use crate::wire_enum::wire_enum;

wire_enum! {
    /// Closed enum of schema targets `harnex export schema <target>` understands.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum SchemaTarget {
        Config => "config",
        Envelope => "envelope",
        Finding => "finding",
        Permissions => "permissions",
        ErrorCodes => "error-codes",
        Session => "session",
        SessionSubmissions => "session-submissions",
        SessionBaseline => "session-baseline",
        SessionTrend => "session-trend",
        Asks => "asks",
        AskOutcome => "ask-outcome",
        AskCurrent => "ask-current",
        AskWords => "ask-words",
        Trend => "trend",
        All => "all",
    }
}

/// Emit the JSON Schema for `target` as a serde_json::Value (already shaped
/// as a `$schema`-tagged object).
pub fn schema_for(target: SchemaTarget) -> Value {
    match target {
        SchemaTarget::Config => to_value(schemars::schema_for!(Config)),
        SchemaTarget::Envelope => to_value(schemars::schema_for!(EnvelopeShape)),
        SchemaTarget::Finding => to_value(schemars::schema_for!(ListResponse<Finding>)),
        SchemaTarget::Permissions => to_value(schemars::schema_for!(PermissionsBlock)),
        SchemaTarget::ErrorCodes => error_codes_schema(),
        SchemaTarget::Session => to_value(schemars::schema_for!(SessionFacts)),
        SchemaTarget::SessionSubmissions => to_value(schemars::schema_for!(SubmissionWindow)),
        SchemaTarget::SessionBaseline => to_value(schemars::schema_for!(BaselineDiff)),
        SchemaTarget::SessionTrend => to_value(schemars::schema_for!(BaselineTrend)),
        SchemaTarget::Asks => to_value(schemars::schema_for!(Asks)),
        SchemaTarget::AskOutcome => to_value(schemars::schema_for!(Outcome)),
        SchemaTarget::AskCurrent => to_value(schemars::schema_for!(Current)),
        SchemaTarget::AskWords => to_value(schemars::schema_for!(Words)),
        SchemaTarget::Trend => to_value(schemars::schema_for!(Trend)),
        SchemaTarget::All => all_schemas(),
    }
}

fn to_value<T: Serialize>(s: T) -> Value {
    serde_json::to_value(s).expect("schema serialisation is infallible")
}

/// The schema a `jiff::Timestamp` field takes, named by
/// `#[schemars(with = "crate::export::TimestampSchema")]`: jiff writes a
/// timestamp as an RFC 3339 string, the `date-time` format. schemars
/// implements `JsonSchema` for jiff 0.2 alone.
pub(crate) struct TimestampSchema;

impl schemars::JsonSchema for TimestampSchema {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "Timestamp".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "format": "date-time" })
    }
}

/// Hand-rolled schema for the closed `ErrorCode` enum. The test
/// `every_error_code_is_in_schema` keeps this in lock-step with the enum.
fn error_codes_schema() -> Value {
    let codes = error_code_strings();
    serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "harness ErrorCode",
        "description": "Closed set of error.code strings appearing in harness JSON envelopes.",
        "type": "string",
        "enum": codes,
    })
}

/// Every named target, keyed by its own [`SchemaTarget::as_str`].
///
/// Derived from [`SchemaTarget::ALL`] rather than listed again: a hand-written
/// bundle silently omits the next target, and so does a test that checks the
/// bundle against a second hand-written list.
fn all_schemas() -> Value {
    let bundle: serde_json::Map<String, Value> = SchemaTarget::ALL
        .iter()
        .filter(|t| !matches!(t, SchemaTarget::All))
        .map(|t| (t.as_str().to_string(), schema_for(*t)))
        .collect();
    Value::Object(bundle)
}

/// Every known ErrorCode string, derived from the single list the schema
/// uses — [`ErrorCode::ALL`] — so the exported vocabulary never diverges from
/// a second hand-maintained copy (Constitution IX). `ALL` is itself
/// hand-listed; the exhaustive `ErrorCode::as_str` match forces a new variant
/// to touch that file, and the add-variant checklist (crates/harness-core/
/// CLAUDE.md) names the `ALL` step.
fn error_code_strings() -> Vec<&'static str> {
    ErrorCode::ALL.iter().map(|c| c.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_schema_is_object_with_meta() {
        let v = schema_for(SchemaTarget::Config);
        assert_eq!(v.get("type").and_then(|t| t.as_str()), Some("object"));
        let props = v.pointer("/properties").expect("has properties");
        assert!(
            props.get("meta").is_some(),
            "Config schema must expose meta"
        );
    }

    #[test]
    fn envelope_schema_has_ok_data_error_warnings() {
        let v = schema_for(SchemaTarget::Envelope);
        let props = v.pointer("/properties").expect("has properties");
        for key in ["ok", "data", "error", "warnings"] {
            assert!(
                props.get(key).is_some(),
                "envelope schema must expose '{key}'"
            );
        }
    }

    #[test]
    fn finding_schema_emits_severity_enum() {
        let v = schema_for(SchemaTarget::Finding);
        // ListResponse<Finding> → items: array of Finding which has severity enum
        let json = serde_json::to_string(&v).unwrap();
        for sev in ["blocker", "major", "minor", "info"] {
            assert!(
                json.contains(sev),
                "finding schema missing severity '{sev}'"
            );
        }
    }

    #[test]
    fn permissions_schema_lists_allow_ask_deny() {
        let v = schema_for(SchemaTarget::Permissions);
        let props = v.pointer("/properties").expect("has properties");
        for k in ["allow", "ask", "deny"] {
            assert!(props.get(k).is_some(), "permissions schema missing '{k}'");
        }
    }

    #[test]
    fn error_codes_schema_lists_all_variants() {
        let v = schema_for(SchemaTarget::ErrorCodes);
        let enums = v
            .get("enum")
            .and_then(|e| e.as_array())
            .expect("enum array");
        assert!(enums.contains(&Value::String("CONFIG_INVALID".into())));
        assert!(enums.contains(&Value::String("CHECK_GIT_FAILURE".into())));
        // No accidental empties.
        assert!(!enums.is_empty());
    }

    #[test]
    fn a_timestamp_is_described_as_the_string_jiff_writes_and_its_null_is_admitted() {
        let written = serde_json::to_value(jiff::Timestamp::UNIX_EPOCH).unwrap();
        assert_eq!(written, "1970-01-01T00:00:00Z");
        let citation = to_value(schemars::schema_for!(crate::session::Citation));
        assert_eq!(
            citation["properties"]["timestamp"],
            serde_json::json!({ "type": "string", "format": "date-time" })
        );

        let coverage = serde_json::to_value(crate::session::Coverage::default()).unwrap();
        let schema = to_value(schemars::schema_for!(crate::session::Coverage));
        let nulls: Vec<&String> = coverage
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, value)| value.is_null())
            .map(|(name, _)| name)
            .collect();
        assert!(!nulls.is_empty());
        for name in nulls {
            let admits = &schema["properties"][name]["type"];
            assert!(
                admits
                    .as_array()
                    .is_some_and(|t| t.contains(&Value::from("null"))),
                "{name} is written as null but described as {admits}"
            );
        }
    }

    #[test]
    fn all_schemas_emits_every_named_target() {
        let v = schema_for(SchemaTarget::All);
        for target in SchemaTarget::ALL {
            if matches!(target, SchemaTarget::All) {
                continue;
            }
            assert!(
                v.get(target.as_str()).is_some(),
                "all-bundle missing '{}'",
                target.as_str()
            );
        }
    }
}
