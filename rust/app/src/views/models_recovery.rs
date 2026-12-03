//! Single-flight probe lifecycle, cancel/close guards, and in-process recovery.

use super::guidance::{self, ProbeOutcome, ReadinessState, ReadinessTracker};
use std::sync::mpsc::{self, Receiver};

#[derive(Debug)]
pub struct ProbeCoordinator {
    pub tracker: ReadinessTracker,
    view_open: bool,
    active_token: Option<u64>,
    next_token: u64,
    active_count: usize,
    peak_active: usize,
    pending_fp: String,
    pending_mode: String,
    pending_policy_ok: bool,
    completed_rx: Option<Receiver<(u64, ProbeOutcome)>>,
}

impl Default for ProbeCoordinator {
    fn default() -> Self {
        Self {
            tracker: ReadinessTracker::default(),
            view_open: false,
            active_token: None,
            next_token: 0,
            active_count: 0,
            peak_active: 0,
            pending_fp: String::new(),
            pending_mode: String::new(),
            pending_policy_ok: false,
            completed_rx: None,
        }
    }
}

impl ProbeCoordinator {
    pub fn is_busy(&self) -> bool { self.active_token.is_some() }
    pub fn peak_active(&self) -> usize { self.peak_active }
    pub fn status_label(&self) -> &'static str { self.tracker.status_label() }
    pub fn summary_text(&self) -> String { self.tracker.summary_text() }

    pub fn on_view_open(&mut self) {
        self.view_open = true;
    }

    pub fn on_view_close(&mut self) {
        self.view_open = false;
        if self.active_token.take().is_some() {
            self.active_count = 0;
            self.completed_rx = None;
            self.tracker.state = ReadinessState::NotChecked;
        }
    }

    pub fn start_probe(&mut self, fp: &str, mode: &str, policy_ok: bool) -> Option<u64> {
        if !self.view_open || self.active_token.is_some() {
            return None;
        }
        self.next_token += 1;
        let tok = self.next_token;
        self.active_token = Some(tok);
        self.active_count = 1;
        if self.active_count > self.peak_active {
            self.peak_active = self.active_count;
        }
        self.pending_fp = fp.to_owned();
        self.pending_mode = mode.to_owned();
        self.pending_policy_ok = policy_ok;
        self.tracker.begin_check(fp);
        Some(tok)
    }

    pub fn cancel_active(&mut self) -> bool {
        if self.active_token.take().is_some() {
            self.active_count = 0;
            self.completed_rx = None;
            self.tracker.apply_probe(
                &self.pending_fp,
                &self.pending_mode,
                self.pending_policy_ok,
                ProbeOutcome::Cancelled,
            );
            return true;
        }
        false
    }

    pub fn on_input_changed(&mut self, fp: &str) -> bool {
        if self.active_token.is_some() && self.pending_fp != fp {
            self.active_token = None;
            self.active_count = 0;
            self.completed_rx = None;
            self.tracker.invalidate_if_changed(fp);
            return true;
        }
        self.tracker.invalidate_if_changed(fp)
    }

    pub fn complete_probe(&mut self, token: u64, outcome: ProbeOutcome) -> bool {
        if !self.view_open || self.active_token != Some(token) {
            return false;
        }
        self.active_token = None;
        self.active_count = 0;
        self.tracker.apply_probe(
            &self.pending_fp,
            &self.pending_mode,
            self.pending_policy_ok,
            outcome,
        );
        true
    }

    pub fn spawn_local_probe(&mut self, fp: &str, mode: &str, policy_ok: bool) -> bool {
        let Some(tok) = self.start_probe(fp, mode, policy_ok) else {
            return false;
        };
        let (tx, rx) = mpsc::channel();
        self.completed_rx = Some(rx);
        std::thread::spawn(move || {
            let outcome = guidance::probe_local_runtime();
            let _ = tx.send((tok, outcome));
        });
        true
    }

    pub fn poll_completed(&mut self) -> bool {
        let recv = self.completed_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some((tok, outcome)) = recv {
            self.completed_rx = None;
            return self.complete_probe(tok, outcome);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_flight_blocks_double_activation_and_caps_peak_at_one() {
        let mut c = ProbeCoordinator::default();
        c.on_view_open();
        let t1 = c.start_probe("fp1", "offline", true);
        assert_eq!(t1, Some(1));
        assert_eq!(c.start_probe("fp1", "offline", true), None);
        assert_eq!(c.peak_active(), 1);
        assert!(c.is_busy());
        assert!(c.complete_probe(1, ProbeOutcome::MissingBytes));
        assert_eq!(c.tracker.state, ReadinessState::ModelMissing);
        assert!(!c.is_busy());
    }

    #[test]
    fn late_callback_after_cancel_or_input_change_never_overwrites_or_marks_ready() {
        let mut c = ProbeCoordinator::default();
        c.on_view_open();
        let t1 = c.start_probe("fp1", "offline", true).unwrap();
        assert!(c.cancel_active());
        assert_eq!(c.tracker.state, ReadinessState::CancelledOrFailed);
        assert!(!c.complete_probe(t1, ProbeOutcome::LocalBackendProbeVerified));
        assert_eq!(c.tracker.state, ReadinessState::CancelledOrFailed);

        let t2 = c.start_probe("fp2", "offline", true).unwrap();
        assert!(c.on_input_changed("fp3"));
        assert_eq!(c.tracker.state, ReadinessState::NotChecked);
        assert!(!c.complete_probe(t2, ProbeOutcome::LocalBackendProbeVerified));
        assert_eq!(c.tracker.state, ReadinessState::NotChecked);
    }

    #[test]
    fn close_while_busy_drops_late_callback_and_allows_clean_reopen_retry() {
        let mut c = ProbeCoordinator::default();
        c.on_view_open();
        let t1 = c.start_probe("fp1", "offline", true).unwrap();
        c.on_view_close();
        assert!(!c.is_busy());
        assert!(!c.complete_probe(t1, ProbeOutcome::LocalBackendProbeVerified));
        assert_eq!(c.tracker.state, ReadinessState::NotChecked);
        c.on_view_open();
        let t2 = c.start_probe("fp1", "offline", true).unwrap();
        assert_ne!(t1, t2);
        assert!(c.complete_probe(t2, ProbeOutcome::BackendUnavailable));
        assert_eq!(c.tracker.state, ReadinessState::BackendUnavailable);
        assert_eq!(c.peak_active(), 1);
    }

    #[test]
    fn recovery_journey_wrong_identity_backend_unavailable_then_corrected_retry() {
        let mut c = ProbeCoordinator::default();
        c.on_view_open();
        let t1 = c.start_probe("bad_pin", "offline", true).unwrap();
        assert!(c.complete_probe(t1, ProbeOutcome::WrongIdentity));
        assert_eq!(c.tracker.state, ReadinessState::IdentityMismatch);
        assert!(c.on_input_changed("good_pin"));
        let t2 = c.start_probe("good_pin", "offline", true).unwrap();
        assert!(c.complete_probe(t2, ProbeOutcome::BackendUnavailable));
        assert_eq!(c.tracker.state, ReadinessState::BackendUnavailable);
        let t3 = c.start_probe("good_pin", "offline", true).unwrap();
        assert!(c.complete_probe(t3, ProbeOutcome::LocalBackendProbeVerified));
        assert_eq!(c.tracker.state, ReadinessState::Ready);
        assert_eq!(c.peak_active(), 1);
    }
}
