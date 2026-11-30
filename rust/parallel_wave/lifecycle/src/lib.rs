//! Offline synthetic queue lifecycle state machine with run/request/contact epochs.
//!
//! Mirrors the deterministic queue lifecycle semantics of
//! `workstreams/integration/synthetic_queue_demo.py`:
//! - Two-step fixture selections (`first`, `second`) queued under a unique `run_id`
//!   and `contact_epoch`.
//! - `stop()` transitions `ready`/`dispatched` -> `stop_requested`, mints a `request_id`,
//!   cancels all pending items, and clears the pending queue so the second item is never
//!   dispatched after stop.
//! - `lose_contact()` marks contact as `lost` without inferring stop confirmation;
//!   `reconnect()` rotates `contact_epoch` only when transitioning from `lost`.
//! - `acknowledge(run, req, epoch)` confirms stop (`stop_confirmed`) only when connected,
//!   in `stop_requested`, and all three epoch tokens `(run_id, request_id, contact_epoch)`
//!   match. `current_in_flight` and `completed` remain `None` on loss and confirmation.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

pub mod native_stop;

static NEXT_TOKEN_ID: AtomicU64 = AtomicU64::new(1);

fn next_token(prefix: &str) -> String {
    let seq = NEXT_TOKEN_ID.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{seq:016x}")
}

/// Lifecycle state of the synthetic queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueState {
    Ready,
    Dispatched,
    StopRequested,
    StopConfirmed,
    Stopped,
    Blocked,
}

impl QueueState {
    /// Returns the canonical lowercase string label matching the Python demo.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Dispatched => "dispatched",
            Self::StopRequested => "stop_requested",
            Self::StopConfirmed => "stop_confirmed",
            Self::Stopped => "stopped",
            Self::Blocked => "blocked",
        }
    }
}

/// Transport contact state between the controller and the simulated worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactState {
    Connected,
    Lost,
}

impl ContactState {
    /// Returns the canonical lowercase string label matching the Python demo.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::Lost => "lost",
        }
    }
}

/// A queued fixture selection item backed by an offline controller state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedSelection {
    label: String,
    active: bool,
    stopped: bool,
    blocked: bool,
}

impl QueuedSelection {
    /// Creates an active, verified selection ready to be dispatched on `poll()`.
    pub fn ready(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            active: true,
            stopped: false,
            blocked: false,
        }
    }

    /// Creates a blocked selection that cannot dispatch.
    pub fn blocked(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            active: false,
            stopped: false,
            blocked: true,
        }
    }

    /// Returns the selection label (e.g. `"first"`, `"second"`).
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Returns `true` if this selection has been stopped.
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Advances the selection once, returning its resulting [`QueueState`].
    pub fn poll(&mut self) -> QueueState {
        if self.blocked {
            return QueueState::Blocked;
        }
        if self.stopped || !self.active {
            return QueueState::Stopped;
        }
        self.active = false;
        QueueState::Dispatched
    }

    /// Stops this selection so it can never dispatch.
    pub fn stop(&mut self) {
        self.active = false;
        self.stopped = true;
    }
}

/// Snapshot of `(run_id, request_id, contact_epoch)` used to validate acknowledgments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpochEvidence {
    pub run_id: String,
    pub request_id: Option<String>,
    pub contact_epoch: String,
}

/// Observation recorded during a `reconnect-sequence` replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceObservation {
    pub event: &'static str,
    pub status: QueueState,
    pub dispatches: Vec<String>,
    pub current_in_flight: Option<u64>,
    pub completed: Option<bool>,
}

/// Synthetic queue lifecycle state machine with run, request, and contact epochs.
#[derive(Debug, Clone)]
pub struct FixtureQueue {
    pending: VecDeque<QueuedSelection>,
    cancelled: Vec<QueuedSelection>,
    dispatches: Vec<String>,
    state: QueueState,
    run_id: String,
    request_id: Option<String>,
    contact_epoch: String,
    contact: ContactState,
    last_reported_in_flight: Option<u64>,
    current_in_flight: Option<u64>,
    completed: Option<bool>,
}

impl FixtureQueue {
    /// Creates a new `FixtureQueue` with the given selections in `ready` + `connected` state.
    pub fn new<I>(selections: I) -> Self
    where
        I: IntoIterator<Item = QueuedSelection>,
    {
        Self {
            pending: selections.into_iter().collect(),
            cancelled: Vec::new(),
            dispatches: Vec::new(),
            state: QueueState::Ready,
            run_id: next_token("run"),
            request_id: None,
            contact_epoch: next_token("epoch"),
            contact: ContactState::Connected,
            last_reported_in_flight: None,
            current_in_flight: None,
            completed: None,
        }
    }

    /// Creates a `FixtureQueue` pre-populated with the standard two fixture steps.
    pub fn two_step_fixture() -> Self {
        Self::new([
            QueuedSelection::ready("first"),
            QueuedSelection::ready("second"),
        ])
    }

    /// Current lifecycle state.
    pub fn state(&self) -> QueueState {
        self.state
    }

    /// Current transport contact state.
    pub fn contact(&self) -> ContactState {
        self.contact
    }

    /// Unique identifier for this queue run.
    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    /// Unique identifier for the active stop request, if `stop()` has been called.
    pub fn request_id(&self) -> Option<&str> {
        self.request_id.as_deref()
    }

    /// Current contact epoch token, rotated on `reconnect()` after contact loss.
    pub fn contact_epoch(&self) -> &str {
        &self.contact_epoch
    }

    /// Captures the current `(run_id, request_id, contact_epoch)` tuple.
    pub fn evidence(&self) -> EpochEvidence {
        EpochEvidence {
            run_id: self.run_id.clone(),
            request_id: self.request_id.clone(),
            contact_epoch: self.contact_epoch.clone(),
        }
    }

    /// Number of selections still waiting in the pending queue.
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Ordered list of dispatched selection labels.
    pub fn dispatches(&self) -> &[String] {
        &self.dispatches
    }

    /// Cancelled selections retained for inspection after `stop()`.
    pub fn cancelled(&self) -> &[QueuedSelection] {
        &self.cancelled
    }

    /// Last non-negative in-flight count reported while connected.
    pub fn last_reported_in_flight(&self) -> Option<u64> {
        self.last_reported_in_flight
    }

    /// Current in-flight count; stays `None` on contact loss and stop confirmation.
    pub fn current_in_flight(&self) -> Option<u64> {
        self.current_in_flight
    }

    /// Completion status; stays `None` on contact loss and stop confirmation.
    pub fn completed(&self) -> Option<bool> {
        self.completed
    }

    /// Records the last reported in-flight count when contact is `connected`.
    ///
    /// Ignored while contact is `lost`.
    pub fn activity_report(&mut self, count: u64) -> bool {
        if self.contact == ContactState::Connected {
            self.last_reported_in_flight = Some(count);
            true
        } else {
            false
        }
    }

    /// Marks transport contact as `lost` without altering `state` or `contact_epoch`.
    pub fn lose_contact(&mut self) {
        self.contact = ContactState::Lost;
    }

    /// Restores contact to `connected`, rotating `contact_epoch` if contact was `lost`.
    pub fn reconnect(&mut self) {
        if self.contact == ContactState::Lost {
            self.contact_epoch = next_token("epoch");
        }
        self.contact = ContactState::Connected;
    }

    /// Pops and dispatches the next pending selection if connected and in `ready`/`dispatched`.
    ///
    /// Returns the label of the dispatched selection if one was dispatched.
    pub fn poll(&mut self) -> Option<String> {
        if self.contact != ContactState::Connected {
            return None;
        }
        if !matches!(self.state, QueueState::Ready | QueueState::Dispatched) {
            return None;
        }
        let mut selection = self.pending.pop_front()?;
        self.state = selection.poll();
        if self.state == QueueState::Dispatched {
            let label = selection.label().to_owned();
            self.dispatches.push(label.clone());
            Some(label)
        } else {
            None
        }
    }

    /// Requests a stop when in `ready` or `dispatched`.
    ///
    /// Transitions to `stop_requested`, mints a new `request_id`, stops every remaining
    /// pending item, and clears `pending` so no subsequent item can ever be dispatched.
    pub fn stop(&mut self) -> bool {
        if !matches!(self.state, QueueState::Ready | QueueState::Dispatched) {
            return false;
        }
        self.state = QueueState::StopRequested;
        self.request_id = Some(next_token("req"));
        while let Some(mut selection) = self.pending.pop_front() {
            selection.stop();
            self.cancelled.push(selection);
        }
        true
    }

    /// Confirms stop (`stop_confirmed`) only when connected, in `stop_requested`, and
    /// `(run, req, epoch)` all match the current `(run_id, request_id, contact_epoch)`.
    ///
    /// Pre-loss, wrong-run, wrong-request, and wrong-epoch acknowledgments are ignored.
    pub fn acknowledge(&mut self, run: &str, req: Option<&str>, epoch: &str) -> bool {
        if self.contact != ContactState::Connected || self.state != QueueState::StopRequested {
            return false;
        }
        if run == self.run_id
            && req.is_some()
            && req == self.request_id.as_deref()
            && epoch == self.contact_epoch
        {
            self.state = QueueState::StopConfirmed;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continue_mode_dispatches_both_items_without_stop() {
        let mut q = FixtureQueue::two_step_fixture();
        assert_eq!(q.pending_len(), 2);
        assert_eq!(q.state(), QueueState::Ready);
        assert_eq!(q.contact(), ContactState::Connected);
        assert_eq!(q.request_id(), None);

        assert_eq!(q.poll().as_deref(), Some("first"));
        assert_eq!(q.state(), QueueState::Dispatched);
        assert_eq!(q.pending_len(), 1);

        assert_eq!(q.poll().as_deref(), Some("second"));
        assert_eq!(q.state(), QueueState::Dispatched);
        assert_eq!(q.pending_len(), 0);
        assert_eq!(q.dispatches(), &["first", "second"]);

        // Subsequent poll with empty queue is a no-op.
        assert_eq!(q.poll(), None);
        assert_eq!(q.dispatches(), &["first", "second"]);
    }

    #[test]
    fn stop_race_clears_pending_second_item_and_never_dispatches_it() {
        let mut q = FixtureQueue::two_step_fixture();
        assert_eq!(q.poll().as_deref(), Some("first"));
        assert_eq!(q.pending_len(), 1);

        assert!(q.stop());
        assert_eq!(q.state(), QueueState::StopRequested);
        assert!(q.request_id().is_some());
        assert_eq!(q.pending_len(), 0);
        assert_eq!(q.cancelled().len(), 1);
        assert_eq!(q.cancelled()[0].label(), "second");
        assert!(q.cancelled()[0].is_stopped());

        // Polling after stop must NEVER dispatch the second item.
        assert_eq!(q.poll(), None);
        assert_eq!(q.dispatches(), &["first"]);
        assert_eq!(q.state(), QueueState::StopRequested);

        // Calling stop() again is a no-op and preserves the original request_id.
        let req = q.request_id().unwrap().to_owned();
        assert!(!q.stop());
        assert_eq!(q.request_id(), Some(req.as_str()));
    }

    #[test]
    fn stop_before_any_dispatch_discards_both_items() {
        let mut q = FixtureQueue::two_step_fixture();
        assert!(q.stop());
        assert_eq!(q.state(), QueueState::StopRequested);
        assert_eq!(q.pending_len(), 0);
        assert_eq!(q.cancelled().len(), 2);
        assert!(q.cancelled().iter().all(QueuedSelection::is_stopped));

        assert_eq!(q.poll(), None);
        assert!(q.dispatches().is_empty());
    }

    #[test]
    fn stale_and_confirmed_ack_without_contact_loss() {
        let mut q = FixtureQueue::two_step_fixture();
        q.poll();
        q.stop();
        let ev = q.evidence();

        // Stale / wrong request is ignored.
        assert!(!q.acknowledge(&ev.run_id, Some("stale"), &ev.contact_epoch));
        assert_eq!(q.state(), QueueState::StopRequested);

        // Missing request (None) is ignored.
        assert!(!q.acknowledge(&ev.run_id, None, &ev.contact_epoch));
        assert_eq!(q.state(), QueueState::StopRequested);

        // Matching evidence confirms stop; current_in_flight and completed stay None.
        assert!(q.acknowledge(&ev.run_id, ev.request_id.as_deref(), &ev.contact_epoch));
        assert_eq!(q.state(), QueueState::StopConfirmed);
        assert_eq!(q.current_in_flight(), None);
        assert_eq!(q.completed(), None);

        // Polling after stop_confirmed never dispatches.
        assert_eq!(q.poll(), None);
        assert_eq!(q.dispatches(), &["first"]);
    }

    #[test]
    fn acknowledge_before_stop_is_ignored() {
        let mut q = FixtureQueue::two_step_fixture();
        let ev = q.evidence();
        assert!(!q.acknowledge(&ev.run_id, None, &ev.contact_epoch));
        assert!(!q.acknowledge(&ev.run_id, Some("any"), &ev.contact_epoch));
        assert_eq!(q.state(), QueueState::Ready);
    }

    #[test]
    fn loss_unreported_loss_zero_and_loss_one_modes() {
        for (mode, expected_reported) in [
            ("loss-unreported", None),
            ("loss-zero", Some(0)),
            ("loss-one", Some(1)),
        ] {
            let mut q = FixtureQueue::two_step_fixture();
            q.poll();
            q.stop();

            if mode != "loss-unreported" {
                let count = if mode == "loss-zero" { 0 } else { 1 };
                assert!(q.activity_report(count));
            }

            let before_loss = q.evidence();
            q.lose_contact();

            // Activity reports and acks while contact is lost are ignored.
            assert!(!q.activity_report(99));
            assert!(!q.acknowledge(
                &before_loss.run_id,
                before_loss.request_id.as_deref(),
                &before_loss.contact_epoch
            ));
            assert_eq!(q.poll(), None);

            assert_eq!(q.contact(), ContactState::Lost);
            assert_eq!(q.state(), QueueState::StopRequested);
            assert_eq!(q.last_reported_in_flight(), expected_reported);
            assert_eq!(q.current_in_flight(), None);
            assert_eq!(q.completed(), None);
            assert_eq!(q.dispatches(), &["first"]);
        }
    }

    #[test]
    fn reconnect_rotates_epoch_only_when_contact_was_lost() {
        let mut q = FixtureQueue::two_step_fixture();
        let initial_epoch = q.contact_epoch().to_owned();

        // Reconnect while already connected does NOT rotate contact_epoch.
        q.reconnect();
        assert_eq!(q.contact_epoch(), initial_epoch);

        q.lose_contact();
        assert_eq!(q.contact(), ContactState::Lost);
        assert_eq!(q.contact_epoch(), initial_epoch);

        q.reconnect();
        assert_eq!(q.contact(), ContactState::Connected);
        assert_ne!(q.contact_epoch(), initial_epoch);
    }

    #[test]
    fn reconnect_counterexamples_preloss_wrong_run_wrong_request_wrong_epoch() {
        // 1. Pre-loss ack after reconnect is ignored because contact_epoch rotated.
        let mut q = FixtureQueue::two_step_fixture();
        q.poll();
        q.stop();
        q.activity_report(1);
        let before_loss = q.evidence();
        q.lose_contact();
        q.reconnect();
        assert_eq!(q.poll(), None);
        assert!(!q.acknowledge(
            &before_loss.run_id,
            before_loss.request_id.as_deref(),
            &before_loss.contact_epoch,
        ));
        assert_eq!(q.state(), QueueState::StopRequested);

        // 2. Wrong run_id with fresh request_id and fresh contact_epoch is ignored.
        let fresh = q.evidence();
        assert!(!q.acknowledge("other", fresh.request_id.as_deref(), &fresh.contact_epoch));
        assert_eq!(q.state(), QueueState::StopRequested);

        // 3. Wrong request_id with fresh run_id and fresh contact_epoch is ignored.
        assert!(!q.acknowledge(&fresh.run_id, Some("old"), &fresh.contact_epoch));
        assert_eq!(q.state(), QueueState::StopRequested);

        // 4. Wrong epoch with fresh run_id and fresh request_id is ignored.
        assert!(!q.acknowledge(&fresh.run_id, fresh.request_id.as_deref(), "stale-epoch"));
        assert_eq!(q.state(), QueueState::StopRequested);

        // 5. Only matching post-reconnect evidence confirms stop.
        assert!(q.acknowledge(
            &fresh.run_id,
            fresh.request_id.as_deref(),
            &fresh.contact_epoch,
        ));
        assert_eq!(q.state(), QueueState::StopConfirmed);
        assert_eq!(q.current_in_flight(), None);
        assert_eq!(q.completed(), None);
    }

    #[test]
    fn reconnect_sequence_observations_match_demo() {
        let mut q = FixtureQueue::two_step_fixture();
        assert_eq!(q.poll().as_deref(), Some("first"));
        assert!(q.stop());
        assert!(q.activity_report(1));

        let before_loss = q.evidence();
        q.lose_contact();
        assert!(!q.acknowledge(
            &before_loss.run_id,
            before_loss.request_id.as_deref(),
            &before_loss.contact_epoch,
        ));

        q.reconnect();
        assert_eq!(q.poll(), None);

        let fresh = q.evidence();
        let mut observations = Vec::new();
        for (event, ev) in [("preloss_ack", before_loss), ("fresh_ack", fresh)] {
            q.acknowledge(&ev.run_id, ev.request_id.as_deref(), &ev.contact_epoch);
            q.poll();
            observations.push(SequenceObservation {
                event,
                status: q.state(),
                dispatches: q.dispatches().to_vec(),
                current_in_flight: q.current_in_flight(),
                completed: q.completed(),
            });
        }

        assert_eq!(
            observations,
            vec![
                SequenceObservation {
                    event: "preloss_ack",
                    status: QueueState::StopRequested,
                    dispatches: vec!["first".to_owned()],
                    current_in_flight: None,
                    completed: None,
                },
                SequenceObservation {
                    event: "fresh_ack",
                    status: QueueState::StopConfirmed,
                    dispatches: vec!["first".to_owned()],
                    current_in_flight: None,
                    completed: None,
                },
            ]
        );
        assert_eq!(q.contact(), ContactState::Connected);
        assert_eq!(q.last_reported_in_flight(), Some(1));
        assert_eq!(q.current_in_flight(), None);
        assert_eq!(q.completed(), None);
    }

    #[test]
    fn blocked_selection_does_not_dispatch() {
        let mut q = FixtureQueue::new([
            QueuedSelection::blocked("first"),
            QueuedSelection::ready("second"),
        ]);
        assert_eq!(q.poll(), None);
        assert_eq!(q.state(), QueueState::Blocked);
        assert!(q.dispatches().is_empty());
        // Cannot dispatch second item once blocked, and stop() is a no-op from Blocked.
        assert_eq!(q.poll(), None);
        assert!(!q.stop());
    }
}
