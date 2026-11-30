//! Portable offline Rust plan-preview and consent-validation library.
//!
//! Pure in-memory evaluation APIs independent of CLI or subprocesses.
//! Preview readiness and controller eligibility never trigger execution.

pub mod json;
pub mod json_fmt;
pub mod sha256;
pub mod validate;

use crate::json::JsonValue;
use crate::validate::{sanitize_alias, validate_consent, validate_envelope, ValidatedStep};

pub const CARD_SCHEMA: &str = "plan_preview_card_v1";
pub const CONTRACT_SCHEMA: &str = "plan_controller_input_v1";
pub const CONTRACT_VERSION: i64 = 1;

const ALLOWED_REASONS: &[&str] = &[
    "none",
    "envelope_refused",
    "invalid_envelope",
    "stale_consent",
    "plan_order_or_content_mismatch",
    "live_action_forbidden",
    "invalid_consent_type",
    "missing_consent_field",
    "extra_consent_field",
    "invalid_consent_schema",
    "invalid_revision",
    "unknown_demo",
    "invalid_argument",
];

fn safe_reason(reason: &str) -> &'static str {
    ALLOWED_REASONS
        .iter()
        .copied()
        .find(|&r| r == reason)
        .unwrap_or("invalid_argument")
}

fn steps_to_json(steps: &[ValidatedStep]) -> JsonValue {
    JsonValue::Array(
        steps
            .iter()
            .map(|s| {
                JsonValue::Object(vec![
                    ("order".to_owned(), JsonValue::Int(s.order)),
                    ("step_id".to_owned(), JsonValue::Str(s.step_id.clone())),
                    ("kind".to_owned(), JsonValue::Str(s.kind.clone())),
                    ("target".to_owned(), JsonValue::Str(s.target.clone())),
                    ("mode".to_owned(), JsonValue::Str(s.mode.clone())),
                ])
            })
            .collect(),
    )
}

/// Build a fixed refusal preview card with zero admitted steps and zero raw echo.
pub fn refuse_preview_card(reason: &str, alias: Option<&str>) -> (JsonValue, i32) {
    let alias_val = sanitize_alias(alias).map_or(JsonValue::Null, JsonValue::Str);
    let card = JsonValue::Object(vec![
        ("schema".to_owned(), JsonValue::Str(CARD_SCHEMA.to_owned())),
        ("status".to_owned(), JsonValue::Str("refused".to_owned())),
        ("exit_code".to_owned(), JsonValue::Int(2)),
        ("simulated".to_owned(), JsonValue::Bool(true)),
        ("executed".to_owned(), JsonValue::Bool(false)),
        ("execution_triggered".to_owned(), JsonValue::Bool(false)),
        ("live_action_authorized".to_owned(), JsonValue::Bool(false)),
        (
            "advisory".to_owned(),
            JsonValue::Str("do_not_proceed_inspect_reason".to_owned()),
        ),
        ("alias".to_owned(), alias_val),
        ("skill_id".to_owned(), JsonValue::Null),
        ("step_count".to_owned(), JsonValue::Int(0)),
        (
            "reason".to_owned(),
            JsonValue::Str(safe_reason(reason).to_owned()),
        ),
        ("steps".to_owned(), JsonValue::Array(Vec::new())),
    ]);
    (card, 2)
}

/// Evaluate synthetic envelope + consent into a read-only preview card.
pub fn evaluate_preview_card(
    envelope: &JsonValue,
    consent: &JsonValue,
    current_revision: &JsonValue,
) -> (JsonValue, i32) {
    let env = match validate_envelope(envelope) {
        Ok(v) => v,
        Err((reason, alias)) => return refuse_preview_card(reason, alias.as_deref()),
    };
    if let Err(reason) = validate_consent(&env, consent, current_revision) {
        return refuse_preview_card(reason, Some(&env.alias));
    }
    let card = JsonValue::Object(vec![
        ("schema".to_owned(), JsonValue::Str(CARD_SCHEMA.to_owned())),
        (
            "status".to_owned(),
            JsonValue::Str("preview_ready".to_owned()),
        ),
        ("exit_code".to_owned(), JsonValue::Int(0)),
        ("simulated".to_owned(), JsonValue::Bool(true)),
        ("executed".to_owned(), JsonValue::Bool(false)),
        ("execution_triggered".to_owned(), JsonValue::Bool(false)),
        ("live_action_authorized".to_owned(), JsonValue::Bool(false)),
        (
            "advisory".to_owned(),
            JsonValue::Str("review_simulated_steps_only".to_owned()),
        ),
        ("alias".to_owned(), JsonValue::Str(env.alias)),
        ("skill_id".to_owned(), JsonValue::Str(env.skill_id)),
        (
            "step_count".to_owned(),
            JsonValue::Int(env.steps.len() as i64),
        ),
        ("reason".to_owned(), JsonValue::Str("none".to_owned())),
        ("steps".to_owned(), steps_to_json(&env.steps)),
    ]);
    (card, 0)
}

/// Build a fixed rejected controller input contract with zero admitted steps and zero raw echo.
pub fn reject_controller_input(reason: &str, alias: Option<&str>) -> (JsonValue, i32) {
    let alias_val = sanitize_alias(alias).map_or(JsonValue::Null, JsonValue::Str);
    let payload = JsonValue::Object(vec![
        (
            "schema".to_owned(),
            JsonValue::Str(CONTRACT_SCHEMA.to_owned()),
        ),
        (
            "schema_version".to_owned(),
            JsonValue::Int(CONTRACT_VERSION),
        ),
        ("status".to_owned(), JsonValue::Str("rejected".to_owned())),
        ("exit_code".to_owned(), JsonValue::Int(2)),
        ("controller_eligible".to_owned(), JsonValue::Bool(false)),
        ("simulated".to_owned(), JsonValue::Bool(true)),
        ("executed".to_owned(), JsonValue::Bool(false)),
        ("execution_triggered".to_owned(), JsonValue::Bool(false)),
        ("live_action_authorized".to_owned(), JsonValue::Bool(false)),
        (
            "advisory".to_owned(),
            JsonValue::Str("do_not_dispatch".to_owned()),
        ),
        ("alias".to_owned(), alias_val),
        ("skill_id".to_owned(), JsonValue::Null),
        ("approved_revision".to_owned(), JsonValue::Null),
        ("plan_fingerprint".to_owned(), JsonValue::Null),
        (
            "reason".to_owned(),
            JsonValue::Str(safe_reason(reason).to_owned()),
        ),
        ("steps".to_owned(), JsonValue::Array(Vec::new())),
    ]);
    (payload, 2)
}

/// Evaluate synthetic envelope + consent into a dry-run-only controller input contract.
pub fn evaluate_controller_input(
    envelope: &JsonValue,
    consent: &JsonValue,
    current_revision: &JsonValue,
) -> (JsonValue, i32) {
    let env = match validate_envelope(envelope) {
        Ok(v) => v,
        Err((reason, alias)) => return reject_controller_input(reason, alias.as_deref()),
    };
    let rev = match validate_consent(&env, consent, current_revision) {
        Ok(r) => r,
        Err(reason) => return reject_controller_input(reason, Some(&env.alias)),
    };
    let payload = JsonValue::Object(vec![
        (
            "schema".to_owned(),
            JsonValue::Str(CONTRACT_SCHEMA.to_owned()),
        ),
        (
            "schema_version".to_owned(),
            JsonValue::Int(CONTRACT_VERSION),
        ),
        (
            "status".to_owned(),
            JsonValue::Str("accepted_simulated".to_owned()),
        ),
        ("exit_code".to_owned(), JsonValue::Int(0)),
        ("controller_eligible".to_owned(), JsonValue::Bool(true)),
        ("simulated".to_owned(), JsonValue::Bool(true)),
        ("executed".to_owned(), JsonValue::Bool(false)),
        ("execution_triggered".to_owned(), JsonValue::Bool(false)),
        ("live_action_authorized".to_owned(), JsonValue::Bool(false)),
        (
            "advisory".to_owned(),
            JsonValue::Str("simulated_dryrun_input_only".to_owned()),
        ),
        ("alias".to_owned(), JsonValue::Str(env.alias)),
        ("skill_id".to_owned(), JsonValue::Str(env.skill_id)),
        ("approved_revision".to_owned(), JsonValue::Int(rev)),
        (
            "plan_fingerprint".to_owned(),
            JsonValue::Str(env.fingerprint),
        ),
        ("reason".to_owned(), JsonValue::Str("none".to_owned())),
        ("steps".to_owned(), steps_to_json(&env.steps)),
    ]);
    (payload, 0)
}

/// Render a deterministic fixed-label plain-text preview card (LF endings).
pub fn render_preview_text(card: &JsonValue) -> String {
    if card.get("status").and_then(JsonValue::as_str) != Some("preview_ready") {
        let reason = card
            .get("reason")
            .and_then(JsonValue::as_str)
            .unwrap_or("invalid_argument");
        return [
            "Plan Preview Card (plan_preview_card_v1)".to_owned(),
            "Status: Preview unavailable (refused)".to_owned(),
            "Execution: Not triggered (live actions not authorized)".to_owned(),
            "Recommendation: Do not proceed; inspect refusal reason code".to_owned(),
            format!("Reason: {reason}"),
            "Step Count: 0".to_owned(),
        ]
        .join("\n");
    }
    let skill = card
        .get("skill_id")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    let alias = card.get("alias").and_then(JsonValue::as_str).unwrap_or("");
    let count = card
        .get("step_count")
        .and_then(JsonValue::as_i64)
        .unwrap_or(0);
    let mut lines = vec![
        "Plan Preview Card (plan_preview_card_v1)".to_owned(),
        "Status: Preview ready (simulated only, not executed)".to_owned(),
        "Execution: Not triggered (live actions not authorized)".to_owned(),
        "Recommendation: Review simulated read-only steps before any separate approval".to_owned(),
        format!("Skill: {skill}"),
        format!("Alias: {alias}"),
        format!("Step Count: {count}"),
        "Steps:".to_owned(),
    ];
    if let Some(steps) = card.get("steps").and_then(JsonValue::as_array) {
        for s in steps {
            let order = s.get("order").and_then(JsonValue::as_i64).unwrap_or(0);
            let sid = s.get("step_id").and_then(JsonValue::as_str).unwrap_or("");
            let kind = s.get("kind").and_then(JsonValue::as_str).unwrap_or("");
            let target = s.get("target").and_then(JsonValue::as_str).unwrap_or("");
            let mode = s.get("mode").and_then(JsonValue::as_str).unwrap_or("");
            lines.push(format!("  {order}. {sid} | {kind} | {target} [{mode}]"));
        }
    }
    lines.join("\n")
}
