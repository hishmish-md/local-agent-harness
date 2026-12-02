//! Pinned observer, ordered two-step plan preview, consent gate, and Stop/ACK legibility.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStep {
    pub id: String,
    pub action: String,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanPreview {
    pub seat: String,
    pub run_id: String,
    pub source: String,
    pub scope: String,
    pub steps: Vec<PlanStep>,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentToken {
    pub seat: String,
    pub run_id: String,
    pub digest: String,
    pub granted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AckState {
    Pending,
    StopConfirmedNoRollback,
    ContactLostUnknownOutcome,
    StaleAckRejected,
}

pub fn redact_private_inputs(raw: &str) -> String {
    let mut out = String::new();
    for tok in raw.split_whitespace() {
        let lower = tok.to_ascii_lowercase();
        let sensitive = lower.contains("c:\\users\\")
            || lower.contains("/users/")
            || lower.contains("appdata")
            || lower.starts_with("sk-")
            || lower.starts_with("ghp_")
            || (tok.contains('@') && tok.contains('.'));
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(if sensitive { "[REDACTED]" } else { tok });
    }
    out
}

fn plan_digest(seat: &str, run_id: &str, steps: &[PlanStep]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for s in [seat, run_id] {
        for b in s.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    for (idx, st) in steps.iter().enumerate() {
        for s in [&idx.to_string(), &st.id, &st.action, &st.target] {
            for b in s.as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
        }
    }
    format!("{h:016x}")
}

pub fn validate_two_step_plan(
    raw_json: &str,
    seat: &str,
    run_id: &str,
    source: &str,
    scope: &str,
) -> Result<PlanPreview, &'static str> {
    let v: Value = serde_json::from_str(raw_json).map_err(|_| "malformed_model_suggestion")?;
    let arr = v.get("steps").and_then(Value::as_array).ok_or("malformed_model_suggestion")?;
    if arr.len() != 2 {
        return Err("invalid_step_count");
    }
    let mut steps = Vec::with_capacity(2);
    for item in arr {
        let id = item.get("id").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or("malformed_model_suggestion")?;
        let action = item.get("action").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or("malformed_model_suggestion")?;
        let target = item.get("target").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or("malformed_model_suggestion")?;
        steps.push(PlanStep { id: id.into(), action: action.into(), target: redact_private_inputs(target) });
    }
    let digest = plan_digest(seat, run_id, &steps);
    Ok(PlanPreview {
        seat: seat.into(),
        run_id: run_id.into(),
        source: redact_private_inputs(source),
        scope: redact_private_inputs(scope),
        steps,
        digest,
    })
}

pub fn authorize_enqueue(
    plan: &PlanPreview,
    consent: &ConsentToken,
    active_seat: &str,
    active_run_id: &str,
) -> Result<(), &'static str> {
    if !consent.granted {
        return Err("consent_revoked_or_missing");
    }
    if plan.seat != active_seat || consent.seat != active_seat {
        return Err("wrong_seat");
    }
    if plan.run_id != active_run_id || consent.run_id != active_run_id {
        return Err("wrong_run");
    }
    if plan.digest != consent.digest {
        return Err("plan_changed_or_reordered");
    }
    Ok(())
}

pub fn apply_stop_and_ack(
    in_flight_step: usize,
    contact_lost: bool,
    ack_step: Option<usize>,
) -> (AckState, &'static str) {
    if contact_lost {
        return (
            AckState::ContactLostUnknownOutcome,
            "Contact lost: in-flight outcome is unknown. No automatic retry; no rollback implied.",
        );
    }
    match ack_step {
        None => (AckState::Pending, "Stop requested: waiting for matching acknowledgment; no rollback implied."),
        Some(s) if s == in_flight_step => (
            AckState::StopConfirmedNoRollback,
            "Stop acknowledged for current step. Earlier effects were not rolled back; no automatic retry.",
        ),
        Some(_) => (
            AckState::StaleAckRejected,
            "Stale acknowledgment ignored: does not match active step; no rollback implied.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_PLAN: &str = r#"{"steps":[{"id":"s1","action":"preview","target":"fixture-a"},{"id":"s2","action":"commit","target":"fixture-b"}]}"#;
    const REORDERED_PLAN: &str = r#"{"steps":[{"id":"s2","action":"commit","target":"fixture-b"},{"id":"s1","action":"preview","target":"fixture-a"}]}"#;

    #[test]
    fn normal_ordered_two_step_plan_and_matching_consent_authorizes() {
        let p = validate_two_step_plan(SAMPLE_PLAN, "F-NEON-01", "run-1", "fixture-observer", "synthetic-only").unwrap();
        let c = ConsentToken { seat: "F-NEON-01".into(), run_id: "run-1".into(), digest: p.digest.clone(), granted: true };
        assert_eq!(authorize_enqueue(&p, &c, "F-NEON-01", "run-1"), Ok(()));
    }

    #[test]
    fn changed_payload_reordered_steps_wrong_seat_run_revoked_and_malformed_refuse() {
        let p = validate_two_step_plan(SAMPLE_PLAN, "F-NEON-01", "run-1", "src", "scope").unwrap();
        let p_reord = validate_two_step_plan(REORDERED_PLAN, "F-NEON-01", "run-1", "src", "scope").unwrap();
        assert_ne!(p.digest, p_reord.digest);
        let c = ConsentToken { seat: "F-NEON-01".into(), run_id: "run-1".into(), digest: p.digest.clone(), granted: true };
        assert_eq!(authorize_enqueue(&p_reord, &c, "F-NEON-01", "run-1"), Err("plan_changed_or_reordered"));
        assert_eq!(authorize_enqueue(&p, &c, "F-SOL-01", "run-1"), Err("wrong_seat"));
        assert_eq!(authorize_enqueue(&p, &c, "F-NEON-01", "run-2"), Err("wrong_run"));
        let revoked = ConsentToken { granted: false, ..c };
        assert_eq!(authorize_enqueue(&p, &revoked, "F-NEON-01", "run-1"), Err("consent_revoked_or_missing"));
        assert_eq!(validate_two_step_plan("{bad json", "F-NEON-01", "run-1", "s", "sc"), Err("malformed_model_suggestion"));
    }

    #[test]
    fn stop_contact_loss_unknown_and_stale_vs_matching_ack_never_imply_rollback() {
        let (st1, m1) = apply_stop_and_ack(2, true, Some(2));
        assert_eq!(st1, AckState::ContactLostUnknownOutcome);
        assert!(m1.contains("unknown") && m1.contains("no rollback"));
        let (st2, m2) = apply_stop_and_ack(2, false, Some(1));
        assert_eq!(st2, AckState::StaleAckRejected);
        assert!(m2.contains("Stale"));
        let (st3, m3) = apply_stop_and_ack(2, false, Some(2));
        assert_eq!(st3, AckState::StopConfirmedNoRollback);
        assert!(m3.contains("not rolled back") && m3.contains("no automatic retry"));
    }

    #[test]
    fn private_input_redaction_strips_paths_and_secrets() {
        let out = redact_private_inputs("read C:\\Users\\alice\\secret.txt token sk-12345 user@example.com");
        assert!(!out.contains("alice") && !out.contains("sk-12345") && !out.contains("user@example.com"));
        assert!(out.contains("[REDACTED]"));
    }
}
