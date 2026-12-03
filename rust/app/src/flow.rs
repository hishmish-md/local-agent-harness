use pw_lifecycle::{
    native_stop::{AckOutcome, NativeStopAdapter, StopAck, StopRequestToken, StopSnapshot},
    ContactState, QueueState,
};
use serde_json::{json, Value};
pub const DIGEST: &str = "9228b8a0a4de3277e36046df88878de83ad9aef6f60a710862f4b9bdc33a3aea";
const STEPS: [&str; 2] = ["first", "second"];
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanBinding {
    pub generation: usize,
    pub digest: String,
    pub mode: &'static str,
}
#[derive(Default, Debug)]
pub enum Flow {
    #[default]
    Idle,
    Generating(usize),
    Preview(PlanBinding),
    Started {
        queue: Box<NativeStopAdapter>,
        last_epoch: u64,
    },
    Dispatched,
}
#[cfg(test)]
#[test]
fn next_tick_obeys_stop_and_records_observed_dispatches() {
    for stop_early in [false, true] {
        let mut f = Flow::default();
        assert_eq!(f.dispatch_next(), None);
        assert!(f.begin(1) && f.finish(1, DIGEST));
        assert_eq!(f.dispatch_next(), None);
        assert!(f.approve(&f.preview_binding().unwrap().clone()));
        if !stop_early {
            assert_eq!(f.dispatch_next().as_deref(), Some("second"));
        }
        let receipt = if stop_early {
            f.stop()
        } else {
            f.take_dispatched_receipt()
        }
        .unwrap();
        let expected = if stop_early {
            vec!["first"]
        } else {
            vec!["first", "second"]
        };
        assert_eq!(receipt["dispatches"], json!(expected));
        assert_eq!(
            receipt["status"],
            if stop_early {
                "stop_requested"
            } else {
                "dispatched"
            }
        );
        assert!(receipt["completed"].is_null());
        assert_eq!(f.dispatch_next(), None);
    }
}
impl Flow {
    pub fn begin(&mut self, generation: usize) -> bool {
        if !matches!(self, Self::Idle) || generation == 0 {
            return false;
        }
        *self = Self::Generating(generation);
        true
    }
    pub fn finish(&mut self, generation: usize, digest: &str) -> bool {
        if !matches!(self, Self::Generating(active) if *active == generation) {
            return false;
        }
        if digest != DIGEST {
            *self = Self::Idle;
            return false;
        }
        *self = Self::Preview(PlanBinding {
            generation,
            digest: digest.to_owned(),
            mode: "pending",
        });
        true
    }
    pub fn preview_binding(&self) -> Option<&PlanBinding> {
        match self {
            Self::Preview(binding) => Some(binding),
            _ => None,
        }
    }
    pub fn approve(&mut self, consent: &PlanBinding) -> bool {
        if self.preview_binding() != Some(consent) {
            return false;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let run_id = format!("run-{}-{stamp}-{}", std::process::id(), consent.generation);
        let Ok(queue) = NativeStopAdapter::new(run_id, "epoch-0") else {
            return false;
        };
        *self = Self::Started {
            queue: Box::new(queue),
            last_epoch: 0,
        };
        self.dispatch_next().is_some()
    }
    pub fn discard_preview(&mut self) -> bool {
        if !matches!(self, Self::Preview(_)) {
            return false;
        }
        *self = Self::Idle;
        true
    }
    /// Advance the fixture simulator by one step. Does not execute host actions.
    pub fn dispatch_next(&mut self) -> Option<String> {
        let Self::Started { queue, .. } = self else {
            return None;
        };
        queue.dispatch_next()
    }
    pub fn stop(&mut self) -> Option<Value> {
        let Self::Started { queue, .. } = self else {
            return None;
        };
        let current = queue.snapshot();
        if current.dispatches != ["first"] || current.status != QueueState::Dispatched {
            return None;
        }
        queue
            .request_stop(format!("stop-{}", current.run_id))
            .ok()?;
        base_receipt(&queue.snapshot())
    }

    pub fn take_dispatched_receipt(&mut self) -> Option<Value> {
        let Self::Started { queue, .. } = self else {
            return None;
        };
        let current = queue.snapshot();
        if current.dispatches != STEPS || current.status != QueueState::Dispatched {
            return None;
        }
        *self = Self::Dispatched;
        base_receipt(&current)
    }

    pub fn snapshot(&self) -> Option<StopSnapshot> {
        let Self::Started { queue, .. } = self else {
            return None;
        };
        Some(queue.snapshot())
    }

    pub fn lose_contact(&mut self) -> Option<StopSnapshot> {
        let Self::Started { queue, .. } = self else {
            return None;
        };
        let snapshot = queue.snapshot();
        // When contact drops in the active two-step fixture, fail closed: cancel the pending
        // item now, not on reconnect. Preserve any earlier confirmed Stop.
        if snapshot.status == QueueState::Dispatched && snapshot.dispatches == ["first"] {
            queue
                .request_stop(format!("stop-{}", snapshot.run_id))
                .ok()?;
        } else if !matches!(
            snapshot.status,
            QueueState::StopRequested | QueueState::StopConfirmed
        ) {
            return None;
        }
        queue.lose_contact();
        Some(queue.snapshot())
    }

    pub fn reconnect(&mut self) -> Option<StopSnapshot> {
        let Self::Started { queue, last_epoch } = self else {
            return None;
        };
        if queue.snapshot().contact == ContactState::Lost {
            let next = last_epoch.checked_add(1)?;
            queue.reconnect(format!("epoch-{next}")).ok()?;
            *last_epoch = next;
        }
        Some(queue.snapshot())
    }

    pub fn report_activity(&mut self, count: u64) -> bool {
        let Self::Started { queue, .. } = self else {
            return false;
        };
        queue.record_activity(count)
    }

    pub fn request_token(&self) -> Option<StopRequestToken> {
        let Self::Started { queue, .. } = self else {
            return None;
        };
        queue.active_request_token()
    }

    pub fn acknowledge(&mut self, ack: &StopAck) -> Option<AckOutcome> {
        let Self::Started { queue, .. } = self else {
            return None;
        };
        Some(queue.acknowledge(ack))
    }
}

pub fn base_receipt(snapshot: &StopSnapshot) -> Option<Value> {
    let status = match (snapshot.status, snapshot.dispatches.as_slice()) {
        (QueueState::Dispatched, [first, second]) if first == "first" && second == "second" => {
            "dispatched"
        }
        (QueueState::StopRequested | QueueState::StopConfirmed, [first]) if first == "first" => {
            snapshot.status.as_str()
        }
        _ => return None,
    };
    Some(
        json!({"simulated":true,"status":status,"initial_queued":STEPS.len(),"dispatches":snapshot.dispatches,"completed":null}),
    )
}
/// Encode only states supported by the existing receipt contract.
pub fn contact_receipt(snapshot: &StopSnapshot, stale: Option<&StopSnapshot>) -> Option<Value> {
    let mut receipt = base_receipt(snapshot)?;
    match (snapshot.contact, snapshot.status) {
        (ContactState::Lost, QueueState::StopRequested) => receipt["contact"] = json!("lost"),
        (ContactState::Connected, QueueState::StopRequested | QueueState::StopConfirmed)
            if snapshot.contact_epoch != "epoch-0"
                && snapshot.last_reported_in_flight == Some(1) =>
        {
            receipt["contact"] = json!("connected");
        }
        _ => return None,
    }
    receipt["last_reported_in_flight"] = json!(snapshot.last_reported_in_flight);
    receipt["current_in_flight"] = json!(snapshot.current_in_flight);
    if let Some(previous) = stale.filter(|previous| {
        receipt["contact"] == "connected"
            && snapshot.status == QueueState::StopConfirmed
            && previous.status == QueueState::StopRequested
            && previous.contact == ContactState::Connected
            && previous.run_id == snapshot.run_id
            && previous.request_id == snapshot.request_id
            && previous.contact_epoch == snapshot.contact_epoch
    }) {
        let frame = |event: &str, observed: &StopSnapshot| {
            json!({"event":event,"status":observed.status.as_str(),"dispatches":observed.dispatches,
                "current_in_flight":observed.current_in_flight,"completed":observed.completed})
        };
        receipt["observations"] =
            json!([frame("preloss_ack", previous), frame("fresh_ack", snapshot)]);
    }
    Some(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stop_receipt_replays_actual_loss_and_ack_evidence() {
        let mut f = Flow::default();
        assert!(f.begin(1) && f.finish(1, DIGEST));
        assert!(f.approve(&f.preview_binding().unwrap().clone()));
        assert!(f.report_activity(1));
        assert!(f.stop().is_some());
        let old = f.request_token().unwrap();
        let old_ack = StopAck::new(old.run_id, old.request_id, old.contact_epoch).unwrap();
        assert_eq!(f.lose_contact().unwrap().current_in_flight, None);
        assert!(matches!(
            f.acknowledge(&old_ack),
            Some(AckOutcome::Ignored { .. })
        ));
        let restored = f.reconnect().unwrap();
        let preview = contact_receipt(&restored, None).unwrap();
        assert!(pw_receipt::parse_and_project_receipt(&preview.to_string())
            .unwrap()
            .summary
            .contains("Contact restored. Stop requested; not confirmed."));
        let Some(AckOutcome::Ignored {
            snapshot: stale, ..
        }) = f.acknowledge(&old_ack)
        else {
            panic!("stale ACK not refused")
        };
        let live = f.request_token().unwrap();
        let live_ack = StopAck::new(live.run_id, live.request_id, live.contact_epoch).unwrap();
        let Some(AckOutcome::Confirmed(confirmed)) = f.acknowledge(&live_ack) else {
            panic!("matching ACK refused")
        };
        let saved = contact_receipt(&confirmed, Some(&stale)).unwrap();
        assert!(pw_receipt::parse_and_project_receipt(&saved.to_string()).is_ok());
        assert_eq!(saved["observations"][0]["status"], "stop_requested");
        assert_eq!(saved["observations"][1]["status"], "stop_confirmed");
        assert_eq!(f.dispatch_next(), None);
        let lost_after_confirmation = f.lose_contact().unwrap();
        assert_eq!(lost_after_confirmation.status, QueueState::StopConfirmed);
        assert_eq!(lost_after_confirmation.current_in_flight, None);
    }
    #[test]
    fn stop_after_both_steps_cannot_create_a_first_only_stop_claim() {
        let mut f = Flow::default();
        assert!(f.begin(1) && f.finish(1, DIGEST));
        assert!(f.approve(&f.preview_binding().unwrap().clone()));
        assert_eq!(f.dispatch_next().as_deref(), Some("second"));
        assert!(
            f.stop().is_none(),
            "after both steps there is no pending dispatch to stop"
        );
    }

    #[test]
    fn recycled_digest_does_not_authorize_a_different_generation_or_mode() {
        let mut flow = Flow::default();
        let stale = PlanBinding {
            generation: 41,
            digest: DIGEST.to_owned(),
            mode: "pending",
        };
        assert!(flow.begin(42));
        assert!(
            !flow.finish(41, DIGEST),
            "late generation must not replace the current request"
        );
        assert!(flow.finish(42, DIGEST));
        assert!(
            !flow.approve(&stale),
            "the same digest from a retired request is not consent"
        );
        let mut wrong = flow.preview_binding().expect("current binding").clone();
        wrong.mode = "continue";
        assert!(!flow.approve(&wrong));
        let current = flow.preview_binding().expect("current binding").clone();
        assert!(flow.approve(&current));
        assert!(!flow.approve(&current));
    }

    #[test]
    fn consent_order_stop() {
        let mut f = Flow::default();
        let expected = PlanBinding {
            generation: 2,
            digest: DIGEST.to_owned(),
            mode: "pending",
        };
        assert!(!f.approve(&expected));
        assert!(f.stop().is_none());
        assert!(f.begin(1));
        assert!(!f.finish(1, "bad"));
        assert!(f.begin(2));
        assert!(f.finish(2, DIGEST));
        let wrong = PlanBinding {
            digest: "wrong digest".into(),
            ..expected.clone()
        };
        assert!(!f.approve(&wrong));
        assert!(f.approve(&expected));
        let r = f.stop().unwrap();
        assert_eq!(r["dispatches"], json!(["first"]));
        assert!(r["completed"].is_null());
        assert!(!f.approve(&expected));
        assert!(!f.begin(3));
        assert!(f.stop().is_none());
    }
}
