//! Envelope validation, canonical plan fingerprinting, and synthetic consent verification.

use crate::json::JsonValue;
use crate::json_fmt::to_compact_json;
use crate::sha256::{constant_time_eq, sha256_hex};
use std::collections::HashSet;

pub const ENVELOPE_SCHEMA: &str = "dryrun_plan_envelope_v1";
pub const PLAN_SCHEMA: &str = "offline_dryrun_plan_v1";
pub const EXECUTION_MODE: &str = "simulated_not_executed";
pub const CONSENT_RECORD_SCHEMA: &str = "synthetic_plan_consent_v1";
pub const ALLOWED_CONSENT_SCOPE: &str = "simulated_dryrun_only";

pub const DEMO_ALIASES: &[&str] = &[
    "valid",
    "reordered",
    "refused_unknown_target",
    "refused_duplicate_step",
    "refused_empty_steps",
    "refused_extra_field",
];

const ALLOWED_STEP_KINDS: &[&str] = &["inspect_manifest", "validate_schema", "preview_output"];
const ALLOWED_TARGETS: &[&str] = &[
    "fixture://skill/manifest",
    "fixture://skill/schema",
    "fixture://skill/preview",
];
const ENVELOPE_KEYS: &[&str] = &[
    "schema",
    "schema_version",
    "planner_schema",
    "alias",
    "status",
    "exit_code",
    "simulated",
    "executed",
    "execution_mode",
    "skill_id",
    "reason",
    "steps",
];
const STEP_KEYS: &[&str] = &["order", "step_id", "kind", "target", "mode"];
const CONSENT_KEYS: &[&str] = &[
    "consent_schema",
    "approved_fingerprint",
    "approved_revision",
    "scope",
    "live_actions_allowed",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedStep {
    pub order: i64,
    pub step_id: String,
    pub kind: String,
    pub target: String,
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedEnvelope {
    pub alias: String,
    pub skill_id: String,
    pub steps: Vec<ValidatedStep>,
    pub fingerprint: String,
}

pub fn sanitize_alias(raw: Option<&str>) -> Option<String> {
    raw.filter(|a| DEMO_ALIASES.contains(a))
        .map(ToOwned::to_owned)
}

fn check_exact_keys(entries: &[(String, JsonValue)], required: &[&str]) -> (bool, bool) {
    let keys: HashSet<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
    let req: HashSet<&str> = required.iter().copied().collect();
    let has_extra = keys.iter().any(|k| !req.contains(k));
    let has_missing = req.iter().any(|k| !keys.contains(k));
    (has_extra, has_missing)
}

fn validate_steps(raw_steps: &JsonValue) -> Option<Vec<ValidatedStep>> {
    let items = raw_steps.as_array()?;
    if items.is_empty() {
        return None;
    }
    let mut prev_order: i64 = 0;
    let mut seen_ids: HashSet<&str> = HashSet::new();
    let mut seen_actions: HashSet<(&str, &str)> = HashSet::new();
    let mut out = Vec::with_capacity(items.len());

    for item in items {
        let entries = item.as_object()?;
        if check_exact_keys(entries, STEP_KEYS) != (false, false) {
            return None;
        }
        let order = item.get("order")?.as_i64()?;
        let step_id = item.get("step_id")?.as_str()?;
        let kind = item.get("kind")?.as_str()?;
        let target = item.get("target")?.as_str()?;
        let mode = item.get("mode")?.as_str()?;
        if order <= prev_order || step_id.is_empty() || !seen_ids.insert(step_id) {
            return None;
        }
        if !ALLOWED_STEP_KINDS.contains(&kind)
            || !ALLOWED_TARGETS.contains(&target)
            || mode != "read_only"
        {
            return None;
        }
        if !seen_actions.insert((kind, target)) {
            return None;
        }
        prev_order = order;
        out.push(ValidatedStep {
            order,
            step_id: step_id.to_owned(),
            kind: kind.to_owned(),
            target: target.to_owned(),
            mode: mode.to_owned(),
        });
    }
    Some(out)
}

pub fn compute_plan_fingerprint(skill_id: &str, steps: &[ValidatedStep]) -> String {
    let step_rows: Vec<JsonValue> = steps
        .iter()
        .map(|s| {
            JsonValue::Array(vec![
                JsonValue::Int(s.order),
                JsonValue::Str(s.step_id.clone()),
                JsonValue::Str(s.kind.clone()),
                JsonValue::Str(s.target.clone()),
                JsonValue::Str(s.mode.clone()),
            ])
        })
        .collect();
    let canonical = JsonValue::Object(vec![
        (
            "schema".to_owned(),
            JsonValue::Str(ENVELOPE_SCHEMA.to_owned()),
        ),
        ("schema_version".to_owned(), JsonValue::Int(1)),
        (
            "planner_schema".to_owned(),
            JsonValue::Str(PLAN_SCHEMA.to_owned()),
        ),
        ("skill_id".to_owned(), JsonValue::Str(skill_id.to_owned())),
        ("simulated".to_owned(), JsonValue::Bool(true)),
        ("executed".to_owned(), JsonValue::Bool(false)),
        (
            "execution_mode".to_owned(),
            JsonValue::Str(EXECUTION_MODE.to_owned()),
        ),
        ("steps".to_owned(), JsonValue::Array(step_rows)),
    ]);
    sha256_hex(to_compact_json(&canonical).as_bytes())
}

pub fn validate_envelope(
    envelope: &JsonValue,
) -> Result<ValidatedEnvelope, (&'static str, Option<String>)> {
    let Some(entries) = envelope.as_object() else {
        return Err(("invalid_envelope", None));
    };
    let safe_alias = sanitize_alias(envelope.get("alias").and_then(JsonValue::as_str));
    if envelope.get("simulated").and_then(JsonValue::as_bool) != Some(true)
        || envelope.get("executed").and_then(JsonValue::as_bool) != Some(false)
        || envelope.get("execution_mode").and_then(JsonValue::as_str) != Some(EXECUTION_MODE)
    {
        return Err(("invalid_envelope", safe_alias));
    }
    if check_exact_keys(entries, ENVELOPE_KEYS) != (false, false) {
        return Err(("invalid_envelope", safe_alias));
    }
    if envelope.get("schema").and_then(JsonValue::as_str) != Some(ENVELOPE_SCHEMA)
        || envelope.get("schema_version").and_then(JsonValue::as_i64) != Some(1)
        || envelope.get("planner_schema").and_then(JsonValue::as_str) != Some(PLAN_SCHEMA)
    {
        return Err(("invalid_envelope", safe_alias));
    }
    let Some(alias) = safe_alias.clone() else {
        return Err(("invalid_envelope", None));
    };
    let status = envelope.get("status").and_then(JsonValue::as_str);
    let exit_code = envelope.get("exit_code").and_then(JsonValue::as_i64);
    if status == Some("refused") {
        let empty_steps = envelope
            .get("steps")
            .and_then(JsonValue::as_array)
            .is_some_and(<[JsonValue]>::is_empty);
        if exit_code == Some(2) && empty_steps {
            return Err(("envelope_refused", Some(alias)));
        }
        return Err(("invalid_envelope", Some(alias)));
    }
    if status != Some("ok")
        || exit_code != Some(0)
        || envelope.get("reason").and_then(JsonValue::as_str) != Some("none")
    {
        return Err(("invalid_envelope", Some(alias)));
    }
    let Some(skill_id) = envelope
        .get("skill_id")
        .and_then(JsonValue::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Err(("invalid_envelope", Some(alias)));
    };
    let Some(steps) = envelope.get("steps").and_then(validate_steps) else {
        return Err(("invalid_envelope", Some(alias)));
    };
    let fingerprint = compute_plan_fingerprint(skill_id, &steps);
    Ok(ValidatedEnvelope {
        alias,
        skill_id: skill_id.to_owned(),
        steps,
        fingerprint,
    })
}

pub fn validate_consent(
    env: &ValidatedEnvelope,
    consent: &JsonValue,
    current_revision: &JsonValue,
) -> Result<i64, &'static str> {
    let Some(cur_rev) = current_revision.as_i64().filter(|&r| r >= 1) else {
        return Err("invalid_revision");
    };
    let Some(entries) = consent.as_object() else {
        return Err("invalid_consent_type");
    };
    if consent
        .get("live_actions_allowed")
        .and_then(JsonValue::as_bool)
        != Some(false)
        || consent.get("scope").and_then(JsonValue::as_str) != Some(ALLOWED_CONSENT_SCOPE)
    {
        return Err("live_action_forbidden");
    }
    let (has_extra, has_missing) = check_exact_keys(entries, CONSENT_KEYS);
    if has_extra {
        return Err("extra_consent_field");
    }
    if has_missing {
        return Err("missing_consent_field");
    }
    if consent.get("consent_schema").and_then(JsonValue::as_str) != Some(CONSENT_RECORD_SCHEMA) {
        return Err("invalid_consent_schema");
    }
    let Some(approved_rev) = consent
        .get("approved_revision")
        .and_then(JsonValue::as_i64)
        .filter(|&r| r >= 1)
    else {
        return Err("invalid_revision");
    };
    if approved_rev != cur_rev {
        return Err("stale_consent");
    }
    let Some(fp) = consent
        .get("approved_fingerprint")
        .and_then(JsonValue::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Err("plan_order_or_content_mismatch");
    };
    if !constant_time_eq(fp, &env.fingerprint) {
        return Err("plan_order_or_content_mismatch");
    }
    Ok(cur_rev)
}
