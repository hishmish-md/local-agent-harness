mod policy;
use super::{w, BODY};
use crate::views::seat_settings::runtime::{ReadinessWait, WaitState};
use std::time::{Duration, Instant};
use crate::{
    flow::{base_receipt, contact_receipt, Flow, PlanBinding},
    qat, receipt_file, receipt_view, trace,
};
use pw_lifecycle::{
    native_stop::{AckOutcome, StopAck, StopError, StopRequestToken, StopSnapshot},
    ContactState, QueueState,
};
use std::{
    cell::RefCell,
    fs, io,
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Mutex},
    thread,
};
use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

#[derive(Default)]
struct Operator {
    flow: Flow,
    generation: usize,
    presented: Option<PlanBinding>,
    policy: Option<policy::Policy>,
    waiting: Option<(PlanBinding, Instant, ReadinessWait)>,
    earliest_next: Option<Instant>,
    last_receipt: Option<receipt_view::Saved>,
    preloss_ack: Option<StopAck>,
    rejected_preloss: Option<StopSnapshot>,
    status: String,
}

#[derive(Default)]
struct CrewOperators {
    seats: [Operator; 4],
    selected: usize,
    sequence: usize,
}
impl Operator {
    fn arm(&mut self, now: Instant) -> bool {
        let Some(policy) = self.policy else {
            return false;
        };
        if self.waiting.is_some() {
            return false;
        }
        let Some(binding) = self.presented.take() else {
            return false;
        };
        if self.flow.preview_binding() != Some(&binding) {
            return false;
        }
        self.waiting = Some((
            binding,
            now,
            ReadinessWait::after_approval(policy.pace, policy.pace.interval_ms()),
        ));
        true
    }
    fn discard_wait(&mut self) -> bool {
        let Some((_, _, wait)) = self.waiting.take() else {
            return false;
        };
        wait.cancel();
        self.flow.discard_preview();
        true
    }
    fn tick(&mut self, now: Instant) -> bool {
        let Some((binding, start, wait)) = &self.waiting else {
            return false;
        };
        let elapsed = now
            .saturating_duration_since(*start)
            .as_millis()
            .min(u64::MAX as u128) as u64;
        let ready = self.flow.preview_binding() == Some(binding);
        let mut dispatched = false;
        wait.poll(
            elapsed,
            || ready,
            || dispatched = self.flow.approve(binding),
        );
        match wait.state() {
            WaitState::TimedOut => {
                self.discard_wait();
                self.status = "Readiness timed out. Nothing dispatched.".into();
                return false;
            }
            WaitState::Acted => {
                self.waiting = None;
            }
            _ => return false,
        }
        if !dispatched {
            return false;
        }
        self.earliest_next = self
            .policy
            .map(|policy| now + Duration::from_millis(policy.pace.interval_ms()));
        self.status="First simulated step dispatched. Step two is pending. Choose Stop or Advance simulation.".into();
        true
    }
}
pub(crate) fn poll_runtime() {
    CREW.with(|s| {
        let mut crew = s.borrow_mut();
        let selected = crew.selected;
        for (i, op) in crew.seats.iter_mut().enumerate() {
            let waiting = op.waiting.is_some();
            if op.tick(Instant::now()) {
                trace::event("first_simulated_dispatch");
            }
            if waiting && op.waiting.is_none() && i == selected {
                paint_status(&op.status);
            }
        }
    });
}
impl CrewOperators {
    fn current_mut(&mut self) -> &mut Operator {
        &mut self.seats[self.selected]
    }
}
thread_local! { static CREW: RefCell<CrewOperators> = RefCell::new(CrewOperators::default()); }

fn with_operator<T>(f: impl FnOnce(&mut Operator) -> T) -> T {
    CREW.with(|crew| f(crew.borrow_mut().current_mut()))
}

pub(crate) fn select_agent(index: usize) {
    let text = CREW.with(|state| {
        let mut crew = state.borrow_mut();
        if index < crew.seats.len() {
            crew.selected = index;
        }
        crew.current_mut().status.clone()
    });
    paint_status(if text.is_empty() {
        "Selected agent: no approved fixture run. Nothing dispatched."
    } else {
        &text
    });
}

pub(crate) fn agent_run(index: usize) -> Option<(&'static str, String)> {
    CREW.with(|state| {
        let crew = state.borrow();
        let op = crew.seats.get(index)?;
        let badge = match &op.flow {
            Flow::Idle => return None,
            Flow::Generating(_) => "Generating",
            Flow::Preview(_) => "Awaiting approval",
            Flow::Dispatched => "Dispatched",
            Flow::Started { .. } => match op.flow.snapshot()? {
                s if s.contact == ContactState::Lost => "Contact lost",
                s if s.status == QueueState::StopConfirmed => "Stop confirmed",
                s if s.status == QueueState::StopRequested => "Stop requested",
                _ => "Dispatched first",
            },
        };
        let detail = match op.flow.snapshot() {
            Some(snapshot) => format!(
                "Run ID: {}\n{}",
                snapshot.run_id,
                describe_contact(&snapshot)
            ),
            None => op.status.clone(),
        };
        Some((badge, detail))
    })
}
type WorkerResult = (usize, Result<String, &'static str>);
static RESULT: Mutex<Option<WorkerResult>> = Mutex::new(None);
pub const READY: u32 = WM_APP + 7;
pub const RECEIPT_INPUT: usize = 205;

fn acknowledgment(token: StopRequestToken) -> Option<StopAck> {
    StopAck::new(token.run_id, token.request_id, token.contact_epoch).ok()
}

fn describe_contact(snapshot: &StopSnapshot) -> String {
    let contact = if snapshot.contact == ContactState::Lost {
        "Contact lost."
    } else {
        "Contact connected."
    };
    let stop = match snapshot.status {
        QueueState::StopConfirmed => "Stop confirmed (simulated).",
        QueueState::StopRequested => "Stop requested; not confirmed.",
        _ => "No Stop request yet.",
    };
    let last = snapshot
        .last_reported_in_flight
        .map_or("No in-flight count reported.".into(), |n| {
            format!("Last reported in flight: {n}.")
        });
    format!("{contact} {stop} Current activity unknown. {last}\r\nSimulated dispatches: {}. Completion not reported.", snapshot.dispatches.join(", "))
}

/// Explicit synthetic transport controls; no worker or host action is performed.
pub(crate) fn fixture_contact(id: usize) {
    let (snapshot, receipt, notice) = with_operator(|op| match id {
        930 => {
            if op.discard_wait() {
                return (
                    None,
                    None,
                    "Contact lost during approved wait. Nothing dispatched.",
                );
            }
            let before = op.flow.snapshot();
            let ack = op.flow.request_token().and_then(acknowledgment);
            let snapshot = op.flow.lose_contact();
            let newly_lost =
                snapshot.is_some() && before.is_some_and(|s| s.contact == ContactState::Connected);
            if newly_lost {
                op.preloss_ack = ack;
                op.rejected_preloss = None;
            }
            let receipt = if newly_lost {
                snapshot.as_ref().and_then(|s| contact_receipt(s, None))
            } else {
                None
            };
            (snapshot, receipt, "Simulated contact loss.")
        }
        931 => {
            let lost = op
                .flow
                .snapshot()
                .is_some_and(|s| s.contact == ContactState::Lost);
            let snapshot = if lost {
                op.flow.reconnect()
            } else {
                op.flow.snapshot()
            };
            let receipt = if lost {
                snapshot.as_ref().and_then(|s| contact_receipt(s, None))
            } else {
                None
            };
            (
                snapshot,
                receipt,
                if lost {
                    "Contact restored; no restart."
                } else {
                    "No lost contact to restore."
                },
            )
        }
        932 => {
            let snapshot = op
                .preloss_ack
                .clone()
                .and_then(|ack| match op.flow.acknowledge(&ack) {
                    Some(AckOutcome::Ignored {
                        reason: StopError::StaleOrMismatchedAck,
                        snapshot,
                    }) => {
                        op.rejected_preloss = Some(snapshot.clone());
                        Some(snapshot)
                    }
                    Some(AckOutcome::Ignored { snapshot, .. }) => Some(snapshot),
                    _ => None,
                });
            let notice = if snapshot.is_some() {
                "Pre-loss ACK ignored."
            } else {
                "No pre-loss ACK to replay."
            };
            (snapshot.or_else(|| op.flow.snapshot()), None, notice)
        }
        933 => {
            let ack = op.flow.request_token().and_then(acknowledgment);
            if let Some(AckOutcome::Confirmed(snapshot)) =
                ack.as_ref().and_then(|ack| op.flow.acknowledge(ack))
            {
                let receipt = contact_receipt(&snapshot, op.rejected_preloss.as_ref())
                    .or_else(|| base_receipt(&snapshot));
                (Some(snapshot), receipt, "Matching simulated ACK accepted.")
            } else {
                (
                    op.flow.snapshot(),
                    None,
                    "No connected Stop request to acknowledge.",
                )
            }
        }
        934 | 935 => {
            let applied = op.flow.report_activity(u64::from(id == 935));
            (
                op.flow.snapshot(),
                None,
                if applied {
                    "Simulated count recorded."
                } else {
                    "No connected run to report to."
                },
            )
        }
        _ => (None, None, "Unknown simulation control."),
    });
    let summary = match snapshot {
        Some(snapshot) => format!("{notice}\r\n{}", describe_contact(&snapshot)),
        None => format!("{notice} No approved fixture run."),
    };
    if let Some(receipt) = receipt {
        store(receipt, &summary);
    } else {
        status(&summary);
    }
}

fn paint_status(text: &str) {
    // SAFETY: this runs on the UI thread, which owns the static control.
    unsafe {
        SetWindowTextW(BODY.load(Ordering::Relaxed), w(text).as_ptr());
    }
}

fn start(hwnd: HWND) {
    let policy = match CREW.with(|s| policy::current(s.borrow().selected)) {
        Ok(policy) => policy,
        Err(code) => {
            status(&format!("Runtime policy refused: {code}. Nothing queued."));
            trace::event(code);
            return;
        }
    };
    let generation = CREW.with(|state| {
        let mut crew = state.borrow_mut();
        if crew
            .seats
            .iter()
            .any(|op| matches!(op.flow, Flow::Generating(_)))
        {
            return None;
        }
        let generation = crew.sequence.checked_add(1)?;
        let op = crew.current_mut();
        if !op.flow.begin(generation) {
            return None;
        }
        op.generation = generation;
        op.policy = Some(policy);
        op.earliest_next = None;
        op.presented = None;
        crew.sequence = generation;
        Some(generation)
    });
    let Some(generation) = generation else {
        trace::event("duplicate_generation_refused");
        return;
    };
    qat::reset_cancel();
    trace::event("generation_started");
    status("Generating a fresh plan with local Gemma QAT GGUF. No steps have been queued.");
    let address = hwnd as usize;
    if thread::Builder::new()
        .name("crew-qat".into())
        .spawn(move || {
            let result = qat::generate(policy.cap).inspect_err(|code| trace::event(code));
            trace::event(if result.is_ok() {
                "worker_result_ok"
            } else {
                "worker_result_error"
            });
            if let Ok(mut slot) = RESULT.lock() {
                *slot = Some((generation, result));
            }
            // SAFETY: message contains only the generation number, not pointers.
            let posted = unsafe { PostMessageW(address as HWND, READY, generation, 0) };
            trace::event(if posted != 0 {
                "ready_posted"
            } else {
                "ready_post_failed"
            });
        })
        .is_err()
    {
        with_operator(|op| {
            op.flow.finish(generation, "");
        });
        status("Could not start the local generation worker. Nothing queued.");
    }
}

fn status(text: &str) {
    with_operator(|op| text.clone_into(&mut op.status));
    paint_status(text);
}

fn store(receipt: serde_json::Value, summary: &str) {
    let run_id = with_operator(|op| op.flow.snapshot().map(|snapshot| snapshot.run_id));
    store_for_run(receipt, summary, run_id);
}

fn store_for_run(receipt: serde_json::Value, summary: &str, run_id: Option<String>) {
    let seat = CREW.with(|c| c.borrow().selected);
    let save = || -> io::Result<receipt_view::Saved> {
        let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?);
        if !qat::local_disk(&base) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let dir = base.join("CrewNative/receipts");
        fs::create_dir_all(&dir)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = dir.join(format!("run-{}-{stamp}.json", std::process::id()));
        let (digest, id) = receipt_file::save_new(&path, &receipt)?;
        if let (Some(file_id), Some(run)) = (id, run_id.as_deref()) {
            if receipt_file::origin::record(&path, digest, file_id, seat, run).is_err() {
                trace::event("origin_not_saved");
            }
        }
        Ok(receipt_view::Saved {
            path,
            digest,
            run_id,
        })
    };
    with_operator(|op| op.last_receipt = None);
    match save() {
        Ok(saved) => {
            with_operator(|op| op.last_receipt = Some(saved));
            trace::event("receipt_saved");
            status(summary);
        }
        Err(_) => {
            trace::event("receipt_save_failed");
            status(&format!("{summary}\r\nCould not save receipt."));
        }
    }
}

pub fn act(hwnd: HWND, id: usize) {
    match id {
        200 => start(hwnd),
        201 => {
            if with_operator(|op| op.arm(Instant::now())) {
                trace::event("approved_wait_started");
                status("Approved. Waiting for the seat pace; Stop cancels before dispatch.");
            } else {
                trace::event("approval_refused");
                status("No validated preview to approve; nothing dispatched by this action.");
            }
        }
        202 => {
            if with_operator(Operator::discard_wait) {
                trace::event("approved_wait_cancelled");
                status("Approved wait cancelled. Nothing dispatched.");
                return;
            }
            if let Some(receipt) = with_operator(|op| op.flow.stop()) {
                trace::event("stop_requested");
                store(receipt, "Stop requested; not confirmed. Only the first step was dispatched. Completion not reported.");
            } else if with_operator(|op| matches!(op.flow, Flow::Generating(_))) {
                qat::cancel();
                status("Cancelling local generation. Nothing dispatched.");
            } else if discard_presented() {
                status("Plan discarded. Nothing dispatched.");
            }
        }
        receipt_view::SAVED_BUTTON => {
            // Snapshot provenance before opening the dialog; never mutate operator state on read.
            let input = unsafe { crate::views::get_text(hwnd, RECEIPT_INPUT) };
            let entered = (!input.trim().is_empty()).then(|| Path::new(input.trim()));
            let (seat, saved, foreign) = CREW.with(|cell| {
                let crew = cell.borrow();
                let seat = crew.selected;
                let saved = crew.seats[seat].last_receipt.clone();
                let foreign = entered.is_some_and(|path| {
                    crew.seats.iter().enumerate().any(|(i, op)| {
                        i != seat && op.last_receipt.as_ref().is_some_and(|r| r.path == path)
                    })
                });
                (seat, saved, foreign)
            });
            let path = if foreign {
                None
            } else {
                entered.or_else(|| saved.as_ref().map(|r| r.path.as_path()))
            };
            let origin = saved
                .as_ref()
                .filter(|r| path == Some(r.path.as_path()))
                .map(|r| (seat, r));
            unsafe { receipt_view::show_saved(hwnd, path, seat, origin) };
        }
        204 => {
            let completed = with_operator(|op| {
                if op.earliest_next.is_some_and(|due| Instant::now() < due) {
                    return None;
                }
                op.flow.dispatch_next()?;
                let run = op.flow.snapshot()?.run_id;
                Some((op.flow.take_dispatched_receipt()?, run))
            });
            if let Some((receipt, run)) = completed {
                trace::event("second_simulated_dispatch");
                store_for_run(receipt, "Second simulated step dispatched. Both steps dispatched in order. Completion not reported.", Some(run));
            } else {
                trace::event("advance_no_dispatch");
            }
        }
        _ => {}
    }
}

fn discard_presented() -> bool {
    with_operator(|op| {
        op.presented = None;
        op.flow.discard_preview()
    })
}

pub fn ready(generation: usize) {
    let owner = CREW.with(|state| {
        state.borrow().seats.iter().position(|op| {
            op.generation == generation
                && matches!(op.flow, Flow::Generating(active) if active == generation)
        })
    });
    let Some(owner) = owner else {
        trace::event("stale_result_refused");
        return;
    };
    let received = RESULT.lock().ok().and_then(|mut slot| {
        if slot.as_ref().is_some_and(|(id, _)| *id == generation) {
            slot.take()
        } else {
            None
        }
    });
    let Some((_, result)) = received else {
        return;
    };
    trace::event("ready_received");
    let cancelled = qat::is_cancelled();
    let digest = if cancelled {
        ""
    } else {
        result.as_deref().unwrap_or("")
    };
    let binding = CREW.with(|state| {
        let mut crew = state.borrow_mut();
        let op = &mut crew.seats[owner];
        op.flow.finish(generation, digest);
        op.flow.preview_binding().cloned()
    });
    let text = if let Some(binding) = binding {
        let text = format!("Local Gemma QAT plan — 1. Select fixture:button (first); 2. Select fixture:button (second).\r\nPlan ID: {}\r\nNothing dispatched until you approve. Simulation: {}.", binding.digest, binding.mode);
        CREW.with(|state| state.borrow_mut().seats[owner].presented = Some(binding));
        trace::event("preview_shown");
        text
    } else if cancelled {
        trace::event("preview_cancelled");
        "Local generation cancelled. Nothing queued.".into()
    } else {
        trace::event("preview_refused");
        format!(
            "Local model failed or suggestion refused. Nothing queued. ({})",
            result.err().unwrap_or("preview_refused")
        )
    };
    let visible = CREW.with(|state| {
        let mut crew = state.borrow_mut();
        crew.seats[owner].status.clone_from(&text);
        crew.selected == owner
    });
    if visible {
        paint_status(&text);
    }
}

#[cfg(test)]
mod roster_tests {
    use super::*;
    use crate::flow::DIGEST;

    #[test]
    fn runtime_selected_seat_and_cancellation_do_not_cross_slots() {
        let mut crew = CrewOperators::default();
        let mut store = crate::views::seat_settings::FourSeatStore::synthetic_four_seats();
        use crate::views::seat_settings::{runtime::Authority, Pace};
        store
            .set_runtime(Authority::AdminUntil(2), 1, "F-NEON-01", 4096, Pace::Fast)
            .unwrap();
        for (i, expected) in [(0, (4096, 100)), (1, (2048, 500))] {
            let p = policy::for_slot(&store, i).unwrap();
            assert_eq!((p.cap, p.pace.interval_ms()), expected);
            let op = &mut crew.seats[i];
            assert!(op.flow.begin(i + 1) && op.flow.finish(i + 1, DIGEST));
            op.presented = op.flow.preview_binding().cloned();
            op.policy = Some(p);
        }
        let now = std::time::Instant::now();
        assert!(crew.seats[0].arm(now));
        assert!(crew.seats[1].arm(now));
        assert!(!crew.seats[0].tick(now));
        crew.seats[0].discard_wait();
        assert!(!crew.seats[0].tick(now + std::time::Duration::from_secs(1)));
        assert!(crew.seats[0].flow.snapshot().is_none());
        assert!(!crew.seats[1].tick(now + std::time::Duration::from_millis(100)));
        assert!(crew.seats[1].tick(now + std::time::Duration::from_millis(500)));
        assert!(!crew.seats[1].tick(now + std::time::Duration::from_secs(1)));
        assert_eq!(crew.seats[1].flow.snapshot().unwrap().dispatches, ["first"]);
    }

    #[test]
    fn selecting_another_agent_does_not_move_consent_contact_or_dispatches() {
        let mut crew = CrewOperators::default();
        assert!(crew.seats[0].flow.begin(1));
        assert!(crew.seats[0].flow.finish(1, DIGEST));
        let consent = crew.seats[0].flow.preview_binding().unwrap().clone();
        crew.selected = 1;
        assert!(!crew.current_mut().flow.approve(&consent));
        assert!(crew.current_mut().flow.dispatch_next().is_none());
        assert!(crew.current_mut().flow.lose_contact().is_none());
        crew.selected = 0;
        assert!(crew.current_mut().flow.approve(&consent));
        assert!(crew.current_mut().flow.lose_contact().is_some());
        crew.selected = 1;
        assert!(crew.current_mut().flow.snapshot().is_none());
        crew.selected = 0;
        let snapshot = crew.current_mut().flow.snapshot().unwrap();
        assert_eq!(snapshot.contact, ContactState::Lost);
        assert_eq!(snapshot.dispatches, ["first"]);
        assert!(crew.current_mut().flow.dispatch_next().is_none());
    }
}
