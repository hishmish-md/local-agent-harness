//! Independent, inert driver of the native flow and its existing parsers.
#[path = "../../../../app/src/flow.rs"]
mod flow;

use flow::{contact_receipt, Flow, DIGEST};
use pw_lifecycle::{
    native_stop::{AckOutcome, NativeStopAdapter, StopAck, StopRequestToken},
    ContactState, QueueState,
};
use pw_receipt::{parse_and_project_receipt, ReceiptProjection, ReceiptStatus, MAX_RECEIPT_BYTES};
use serde_json::{json, Value};
use std::io::{self, Read};
use std::process::ExitCode;

const REPLY: &str = r#"{"steps":[{"label":"first","action":"select","target":"fixture:button"},{"label":"second","action":"select","target":"fixture:button"}]}"#;
const REORDERED: &str = r#"{"steps":[{"label":"second","action":"select","target":"fixture:button"},{"label":"first","action":"select","target":"fixture:button"}]}"#;
const CANARY: &str = "INVENTED_PRIVATE_INPUT_SOL_1";
type Check<T> = Result<T, &'static str>;

fn ensure(ok: bool, reason: &'static str) -> Check<()> {
    ok.then_some(()).ok_or(reason)
}

fn preview(f: &mut Flow, generation: usize, reply: &str) -> Check<bool> {
    ensure(f.begin(generation), "generation_transition")?;
    let value = if gemma_fixture_gate::accepts_reply(reply) {
        DIGEST
    } else {
        ""
    };
    Ok(f.finish(generation, value))
}

fn validated() -> Check<Flow> {
    let mut f = Flow::default();
    ensure(preview(&mut f, 1, REPLY)?, "preview_missing")?;
    ensure(f.dispatch_next().is_none(), "before_consent")?;
    Ok(f)
}

fn approved() -> Check<Flow> {
    let mut f = validated()?;
    let binding = f.preview_binding().cloned().ok_or("preview_missing")?;
    ensure(f.approve(&binding), "approval_missing")?;
    let snap = f.snapshot().ok_or("snapshot_missing")?;
    ensure(snap.dispatches == ["first"], "dispatch_order")?;
    ensure(!f.approve(&binding), "approval_replayed")?;
    Ok(f)
}

fn ack(token: StopRequestToken) -> Check<StopAck> {
    StopAck::new(token.run_id, token.request_id, token.contact_epoch).map_err(|_| "ack_binding")
}

fn project(bytes: &[u8]) -> Check<ReceiptProjection> {
    let text = std::str::from_utf8(bytes).map_err(|_| "receipt_refused")?;
    parse_and_project_receipt(text).map_err(|_| "receipt_refused")
}

fn projection_fields(p: &ReceiptProjection) -> Value {
    let status = match p.status {
        ReceiptStatus::Blocked => "blocked",
        ReceiptStatus::Dispatched => "dispatched",
        ReceiptStatus::StopRequested => "stop_requested",
        ReceiptStatus::StopConfirmed => "stop_confirmed",
    };
    json!({"status": status, "dispatch_count": p.dispatches.len(),
        "completed": p.completed, "current_in_flight": p.current_in_flight,
        "last_reported_in_flight": p.last_reported_in_flight})
}

fn saved_bytes(v: &Value) -> Check<Vec<u8>> {
    let raw = serde_json::to_vec(v).map_err(|_| "receipt_refused")?;
    let p = project(&raw)?;
    ensure(p.completed.is_none(), "invented_completion")?;
    Ok(raw)
}

fn consent_cases() -> Check<usize> {
    let binding = pw_consent::preview("continue").map_err(|_| "consent_contract")?;
    ensure(
        binding
            .steps
            .iter()
            .map(|r| (r.label, r.action, r.target))
            .eq(pw_consent::FIXTURE_STEPS.iter().copied()),
        "consent_contract",
    )?;
    ensure(
        pw_consent::permits("continue", &binding.preview_sha256, true)
            && !pw_consent::permits("continue", &binding.preview_sha256, false)
            && !pw_consent::permits("continue", &"a".repeat(64), true),
        "consent_contract",
    )?;
    for reply in [CANARY, REORDERED, r#"{"steps":[],"steps":[]}"#] {
        let mut f = Flow::default();
        ensure(
            !preview(&mut f, 1, reply)?
                && f.preview_binding().is_none()
                && f.dispatch_next().is_none()
                && f.snapshot().is_none(),
            "invalid_preview_dispatch",
        )?;
    }
    let mut f = validated()?;
    let binding = f.preview_binding().cloned().ok_or("preview_missing")?;
    ensure(
        f.dispatch_next().is_none() && f.snapshot().is_none(),
        "before_consent",
    )?;
    let mut wrong_seat = Flow::default();
    ensure(preview(&mut wrong_seat, 2, REPLY)?, "preview_missing")?;
    ensure(
        !wrong_seat.approve(&binding) && wrong_seat.dispatch_next().is_none(),
        "wrong_seat",
    )?;
    let mut stale = binding.clone();
    stale.generation = 3;
    ensure(
        !f.approve(&stale) && f.dispatch_next().is_none(),
        "stale_generation",
    )?;
    let mut altered = binding.clone();
    altered.digest = "a".repeat(64);
    ensure(
        !f.approve(&altered) && f.dispatch_next().is_none(),
        "altered_plan",
    )?;
    ensure(
        f.discard_preview() && !f.approve(&binding) && f.dispatch_next().is_none(),
        "revoked_preview",
    )?;
    Ok(8)
}

fn loss_and_stop_cases() -> Check<(usize, String)> {
    let mut disconnected =
        NativeStopAdapter::new("invented-run", "epoch-a").map_err(|_| "queue")?;
    disconnected.lose_contact();
    ensure(
        disconnected.dispatch_next().is_none() && disconnected.snapshot().dispatches.is_empty(),
        "loss_before_send",
    )?;
    let mut f = approved()?;
    ensure(f.report_activity(1), "activity_missing")?;
    let lost = f.lose_contact().ok_or("loss_missing")?;
    ensure(
        lost.contact == ContactState::Lost
            && lost.dispatches == ["first"]
            && lost.current_in_flight.is_none()
            && lost.completed.is_none()
            && f.dispatch_next().is_none(),
        "loss_after_send",
    )?;
    let raw = saved_bytes(&contact_receipt(&lost, None).ok_or("receipt_missing")?)?;
    ensure(
        project(&raw)?.last_reported_in_flight == Some(1),
        "retained_count",
    )?;

    let mut f = approved()?;
    ensure(f.report_activity(1), "activity_missing")?;
    let stop = f.stop().ok_or("stop_missing")?;
    ensure(
        project(&saved_bytes(&stop)?)?.status == ReceiptStatus::StopRequested
            && f.dispatch_next().is_none(),
        "premature_stop",
    )?;
    let old = ack(f.request_token().ok_or("request_missing")?)?;
    f.lose_contact().ok_or("loss_missing")?;
    f.reconnect().ok_or("reconnect_missing")?;
    let ignored = match f.acknowledge(&old) {
        Some(AckOutcome::Ignored { snapshot, .. }) => snapshot,
        _ => return Err("stale_ack"),
    };
    ensure(
        ignored.status == QueueState::StopRequested && f.dispatch_next().is_none(),
        "stale_ack",
    )?;
    let live = ack(f.request_token().ok_or("request_missing")?)?;
    for wrong in [
        StopAck {
            run_id: "wrong-run".into(),
            ..live.clone()
        },
        StopAck {
            request_id: "wrong-request".into(),
            ..live.clone()
        },
    ] {
        ensure(
            matches!(f.acknowledge(&wrong), Some(AckOutcome::Ignored { .. }))
                && f.dispatch_next().is_none(),
            "ack_binding",
        )?;
    }
    let confirmed = match f.acknowledge(&live) {
        Some(AckOutcome::Confirmed(s)) => s,
        _ => return Err("fresh_ack"),
    };
    let result =
        saved_bytes(&contact_receipt(&confirmed, Some(&ignored)).ok_or("receipt_missing")?)?;
    ensure(
        project(&result)?.status == ReceiptStatus::StopConfirmed && f.dispatch_next().is_none(),
        "fresh_ack",
    )?;
    let later = f.lose_contact().ok_or("loss_missing")?;
    ensure(
        later.status == QueueState::StopConfirmed && later.current_in_flight.is_none(),
        "lost_prior_ack",
    )?;
    Ok((8, "write_sent_result_unknown".into()))
}

// The fixture sink changes only this in-memory state. A dispatch or Stop ACK is
// not itself evidence that an external effect happened.
fn record_effect(sink: &mut [bool; 2], dispatch: &str) -> Check<()> {
    match (dispatch, *sink) {
        ("first", [false, false]) => sink[0] = true,
        ("second", [true, false]) => sink[1] = true,
        _ => return Err("fixture_effect_order"),
    }
    Ok(())
}

fn normal_receipt() -> Check<(Vec<u8>, usize, usize)> {
    let before = [false, false];
    let mut after = before;
    let mut f = approved()?;
    let first = f.snapshot().ok_or("snapshot_missing")?;
    record_effect(
        &mut after,
        first.dispatches.first().ok_or("dispatch_order")?,
    )?;
    let second = f.dispatch_next().ok_or("dispatch_order")?;
    ensure(second == "second", "dispatch_order")?;
    record_effect(&mut after, &second)?;
    let observed = before.iter().zip(after).filter(|(a, b)| **a != *b).count();
    ensure(observed == 2, "fixture_effect_missing")?;
    let receipt = f.take_dispatched_receipt().ok_or("receipt_missing")?;
    ensure(f.dispatch_next().is_none(), "extra_dispatch")?;
    let bytes = saved_bytes(&receipt)?;
    let p = project(&bytes)?;
    ensure(
        p.dispatches == ["first", "second"] && p.completed.is_none(),
        "receipt_projection",
    )?;
    Ok((bytes, p.dispatches.len(), observed))
}

fn self_test() -> Check<Value> {
    let consent = consent_cases()?;
    let (lifecycle, loss_outcome) = loss_and_stop_cases()?;
    let (raw, dispatch_count, observed) = normal_receipt()?;
    let reopened = project(&raw)?;
    ensure(project(&raw)? == reopened, "receipt_reopen")?;
    let blocked = format!(
        r#"{{"simulated":true,"status":"blocked","initial_queued":0,"dispatches":[],"completed":null,"code":"{CANARY}"}}"#
    );
    let redacted = project(blocked.as_bytes())?;
    ensure(
        !redacted.summary.contains(CANARY) && redacted.dispatches.is_empty(),
        "redaction",
    )?;
    Ok(
        json!({"mode":"synthetic", "verdict":"fixture_checks_passed", "consent_checks":consent,
        "lifecycle_checks":lifecycle, "actual_qat":"not_evaluated", "native_reopen":"not_evaluated",
        "guest_isolation":"not_evaluated", "before_send":"no_write", "after_loss":loss_outcome,
        "normal_projection":projection_fields(&reopened), "observed_fixture_dispatches":dispatch_count,
        "fixture_outcome":"observed_effect", "in_memory_effects":observed}),
    )
}

fn run() -> Check<Value> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => Ok(json!({"verdict":"not_evaluated","reason":"missing_prerequisites"})),
        [flag] if flag == "--self-test" => self_test(),
        [flag] if flag == "--project" => {
            let mut buf = Vec::new();
            io::stdin()
                .take(MAX_RECEIPT_BYTES as u64 + 1)
                .read_to_end(&mut buf)
                .map_err(|_| "receipt_refused")?;
            ensure(buf.len() <= MAX_RECEIPT_BYTES, "receipt_refused")?;
            Ok(projection_fields(&project(&buf)?))
        }
        _ => Err("arguments"),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(report) => {
            println!("{report}");
            if report["verdict"] == "not_evaluated" {
                ExitCode::from(3)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(reason) => {
            println!("{}", json!({"verdict":"refused", "reason":reason}));
            ExitCode::from(2)
        }
    }
}
