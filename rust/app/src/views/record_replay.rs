//! Stage 3 Record/Replay contract, restart reopen, fresh-consent gate, and Sol fixture interface.

use super::observer_consent::{
    authorize_enqueue, redact_private_inputs, validate_two_step_plan, ConsentToken, PlanPreview,
    PlanStep,
};
use serde_json::{json, Value};

pub const PREDECESSOR_CONTRACT_SHA: &str = "eb97f1a1d92ba28bb0ee27bb05006963af66d77c";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayOutcome {
    Completed,
    StoppedNoRollback,
    UnknownOutcome,
}

impl ReplayOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::StoppedNoRollback => "stopped_no_rollback",
            Self::UnknownOutcome => "unknown_outcome",
        }
    }

    pub fn parse(s: &str) -> Result<Self, &'static str> {
        match s {
            "completed" => Ok(Self::Completed),
            "stopped_no_rollback" => Ok(Self::StoppedNoRollback),
            "unknown_outcome" => Ok(Self::UnknownOutcome),
            _ => Err("invalid_outcome"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedRun {
    pub contract_sha: String,
    pub original_consent_id: String,
    pub plan: PlanPreview,
    pub recorded_count: Option<u32>,
    pub observed_count: Option<u32>,
    pub outcome: ReplayOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolFixtureInterface {
    pub contract_sha: String,
    pub run_id: String,
    pub seat: String,
    pub recorded_steps: Vec<PlanStep>,
    pub recorded_count: Option<u32>,
    pub observed_count: Option<u32>,
    pub outcome: ReplayOutcome,
    pub fresh_consent_required: bool,
}

pub fn format_count(count: Option<u32>) -> String {
    match count {
        None => "omitted".into(),
        Some(0) => "0".into(),
        Some(n) => n.to_string(),
    }
}

pub fn format_recorded_vs_observed(run: &RecordedRun) -> String {
    format!(
        "run={} seat={} recorded_count={} observed_count={} outcome={} source={} scope={}",
        redact_private_inputs(&run.plan.run_id),
        redact_private_inputs(&run.plan.seat),
        format_count(run.recorded_count),
        format_count(run.observed_count),
        run.outcome.as_str(),
        redact_private_inputs(&run.plan.source),
        redact_private_inputs(&run.plan.scope),
    )
}

pub fn serialize_run_json(run: &RecordedRun) -> String {
    let steps: Vec<Value> = run.plan.steps.iter().map(|s| json!({
        "id": s.id, "action": s.action, "target": redact_private_inputs(&s.target)
    })).collect();
    json!({
        "contract_sha": run.contract_sha,
        "original_consent_id": run.original_consent_id,
        "seat": run.plan.seat,
        "run_id": run.plan.run_id,
        "source": redact_private_inputs(&run.plan.source),
        "scope": redact_private_inputs(&run.plan.scope),
        "steps": steps,
        "recorded_count": run.recorded_count,
        "observed_count": run.observed_count,
        "outcome": run.outcome.as_str(),
    }).to_string()
}

pub fn reopen_run_json(raw: &str, expected_run_id: &str) -> Result<RecordedRun, &'static str> {
    let v: Value = serde_json::from_str(raw).map_err(|_| "malformed_receipt")?;
    let sha = v.get("contract_sha").and_then(Value::as_str).ok_or("missing_contract_sha")?;
    if sha != PREDECESSOR_CONTRACT_SHA {
        return Err("contract_sha_mismatch");
    }
    let seat = v.get("seat").and_then(Value::as_str).ok_or("missing_seat")?;
    let run_id = v.get("run_id").and_then(Value::as_str).ok_or("missing_run_id")?;
    if run_id != expected_run_id {
        return Err("wrong_run");
    }
    let source = v.get("source").and_then(Value::as_str).unwrap_or("synthetic");
    let scope = v.get("scope").and_then(Value::as_str).unwrap_or("inert");
    let orig_cid = v.get("original_consent_id").and_then(Value::as_str).ok_or("missing_consent_id")?;
    let plan = validate_two_step_plan(raw, seat, run_id, source, scope)?;
    let recorded_count = v.get("recorded_count").and_then(Value::as_u64).map(|n| n as u32);
    let observed_count = v.get("observed_count").and_then(Value::as_u64).map(|n| n as u32);
    let outcome = ReplayOutcome::parse(v.get("outcome").and_then(Value::as_str).unwrap_or(""))?;
    Ok(RecordedRun {
        contract_sha: sha.into(), original_consent_id: orig_cid.into(),
        plan, recorded_count, observed_count, outcome,
    })
}

pub fn authorize_replay(
    reopened: &RecordedRun,
    candidate_plan: &PlanPreview,
    fresh_consent: &ConsentToken,
    fresh_consent_id: &str,
) -> Result<ReplayOutcome, &'static str> {
    if fresh_consent_id.trim().is_empty() || fresh_consent_id == reopened.original_consent_id {
        return Err("stale_consent_reuse_rejected");
    }
    if candidate_plan.run_id != reopened.plan.run_id {
        return Err("wrong_run");
    }
    if candidate_plan.steps.len() == reopened.plan.steps.len() && candidate_plan.steps != reopened.plan.steps {
        let mut sorted_a: Vec<_> = reopened.plan.steps.iter().map(|s| &s.id).collect();
        let mut sorted_b: Vec<_> = candidate_plan.steps.iter().map(|s| &s.id).collect();
        sorted_a.sort();
        sorted_b.sort();
        return Err(if sorted_a == sorted_b { "plan_changed_or_reordered" } else { "same_count_substitution_rejected" });
    }
    authorize_enqueue(candidate_plan, fresh_consent, &reopened.plan.seat, &reopened.plan.run_id)?;
    Ok(reopened.outcome)
}

pub fn export_sol_fixture_interface(run: &RecordedRun) -> SolFixtureInterface {
    SolFixtureInterface {
        contract_sha: run.contract_sha.clone(),
        run_id: run.plan.run_id.clone(),
        seat: run.plan.seat.clone(),
        recorded_steps: run.plan.steps.clone(),
        recorded_count: run.recorded_count,
        observed_count: run.observed_count,
        outcome: run.outcome,
        fresh_consent_required: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"steps":[{"id":"s1","action":"preview","target":"inert-a"},{"id":"s2","action":"record","target":"inert-b"}]}"#;

    fn sample_run(rec: Option<u32>, obs: Option<u32>, outcome: ReplayOutcome) -> RecordedRun {
        let plan = validate_two_step_plan(SAMPLE, "F-NEON-01", "run-301", "synthetic", "inert").unwrap();
        RecordedRun {
            contract_sha: PREDECESSOR_CONTRACT_SHA.into(),
            original_consent_id: "cid-orig-1".into(),
            plan, recorded_count: rec, observed_count: obs, outcome,
        }
    }

    #[test]
    fn omitted_vs_zero_and_unknown_outcome_preserved() {
        let r = sample_run(None, Some(0), ReplayOutcome::UnknownOutcome);
        let summary = format_recorded_vs_observed(&r);
        assert!(summary.contains("recorded_count=omitted"));
        assert!(summary.contains("observed_count=0"));
        assert!(summary.contains("outcome=unknown_outcome"));
    }

    #[test]
    fn restart_reopen_and_fresh_consent_replay_succeeds() {
        let orig = sample_run(Some(2), Some(2), ReplayOutcome::UnknownOutcome);
        let raw = serialize_run_json(&orig);
        let reopened = reopen_run_json(&raw, "run-301").unwrap();
        let fresh = ConsentToken { seat: "F-NEON-01".into(), run_id: "run-301".into(), digest: reopened.plan.digest.clone(), granted: true };
        assert_eq!(authorize_replay(&reopened, &reopened.plan, &fresh, "cid-fresh-2"), Ok(ReplayOutcome::UnknownOutcome));
    }

    #[test]
    fn wrong_run_reorder_same_count_sub_and_stale_consent_refuse() {
        let orig = sample_run(Some(2), Some(2), ReplayOutcome::Completed);
        let raw = serialize_run_json(&orig);
        assert_eq!(reopen_run_json(&raw, "run-999"), Err("wrong_run"));
        let reopened = reopen_run_json(&raw, "run-301").unwrap();
        let fresh = ConsentToken { seat: "F-NEON-01".into(), run_id: "run-301".into(), digest: reopened.plan.digest.clone(), granted: true };
        assert_eq!(authorize_replay(&reopened, &reopened.plan, &fresh, "cid-orig-1"), Err("stale_consent_reuse_rejected"));
        let reordered = validate_two_step_plan(r#"{"steps":[{"id":"s2","action":"record","target":"inert-b"},{"id":"s1","action":"preview","target":"inert-a"}]}"#, "F-NEON-01", "run-301", "synthetic", "inert").unwrap();
        assert_eq!(authorize_replay(&reopened, &reordered, &fresh, "cid-fresh-2"), Err("plan_changed_or_reordered"));
        let sub = validate_two_step_plan(r#"{"steps":[{"id":"s1","action":"preview","target":"inert-a"},{"id":"s9","action":"record","target":"inert-z"}]}"#, "F-NEON-01", "run-301", "synthetic", "inert").unwrap();
        assert_eq!(authorize_replay(&reopened, &sub, &fresh, "cid-fresh-2"), Err("same_count_substitution_rejected"));
    }

    #[test]
    fn sol_fixture_interface_pins_contract_without_sol_verdicts() {
        let orig = sample_run(Some(2), None, ReplayOutcome::StoppedNoRollback);
        let iface = export_sol_fixture_interface(&orig);
        assert_eq!(iface.contract_sha, PREDECESSOR_CONTRACT_SHA);
        assert!(iface.fresh_consent_required);
        assert_eq!(iface.recorded_count, Some(2));
        assert_eq!(iface.observed_count, None);
    }
}
