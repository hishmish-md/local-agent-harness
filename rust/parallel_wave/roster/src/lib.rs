//! Deterministic crew roster, active count, and contact-loss projection model.
//!
//! Mirrors the state machine in `apps/crew_workspace/model.js` and the
//! count/roster/contact-loss invariants verified by the crew workspace tests:
//! when contact is lost (or re-established without a fresh report), current
//! activity MUST be `ActivityCount::Unknown` rather than a stale pre-loss
//! `0` or `1`, while preserving `last_reported_in_flight` separately.

use std::collections::HashSet;

/// Crew member role matching `apps/crew_workspace/bots.js`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CrewRole {
    Coder,
    Chief,
    Researcher,
    Auditor,
}

impl CrewRole {
    /// Normalizes a role name (case-insensitive, trimmed), defaulting to `Coder`.
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "chief" => Self::Chief,
            "researcher" => Self::Researcher,
            "auditor" => Self::Auditor,
            _ => Self::Coder,
        }
    }

    /// Display label for the role.
    pub fn label(self) -> &'static str {
        match self {
            Self::Coder => "Coder",
            Self::Chief => "Chief",
            Self::Researcher => "Researcher",
            Self::Auditor => "Auditor",
        }
    }
}

/// Lifecycle state of a crew member session, matching `CrewModel` in `model.js`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Idle,
    Running,
    Pending,
    Complete,
    Stopped,
    Lost,
}

impl SessionState {
    /// Whether the session is currently connected and active (`Running` or `Pending`).
    pub fn is_connected_active(self) -> bool {
        matches!(self, Self::Running | Self::Pending)
    }

    /// Short roster badge text matching the UI (`?` when contact is lost).
    pub fn badge(self) -> &'static str {
        match self {
            Self::Idle => "Ready",
            Self::Running => "Running",
            Self::Pending => "Stopping",
            Self::Complete => "Complete",
            Self::Stopped => "Stopped",
            Self::Lost => "?",
        }
    }
}

/// Current in-flight activity count, distinguishing unknown state from `0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityCount {
    Known(u64),
    Unknown,
}

/// Timestamped event recorded on a crew session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEvent {
    pub t_ms: u64,
    pub text: String,
}

/// Deterministic state for a single crew member session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrewSession {
    state: SessionState,
    id: Option<String>,
    done_durations_ms: Vec<u64>,
    events: Vec<SessionEvent>,
    unresolved: bool,
    request: Option<String>,
    last_reported_completed: Option<u64>,
    last_reported_in_flight: Option<u64>,
    /// Fresh in-flight count reported in the current connected epoch.
    /// Cleared on `start` and `contact_lost` (and remains `None` on `reconnect`
    /// until a fresh `report_in_flight` arrives) so stale pre-loss counts
    /// never masquerade as current activity.
    fresh_in_flight: Option<u64>,
    since_ms: Option<u64>,
    last_ms: Option<u64>,
    end_ms: Option<u64>,
    stop_at_ms: Option<u64>,
    seen_ids: HashSet<String>,
}

impl Default for CrewSession {
    fn default() -> Self {
        Self::new()
    }
}

impl CrewSession {
    /// Creates a new idle crew session.
    pub fn new() -> Self {
        Self {
            state: SessionState::Idle,
            id: None,
            done_durations_ms: Vec::new(),
            events: Vec::new(),
            unresolved: false,
            request: None,
            last_reported_completed: None,
            last_reported_in_flight: None,
            fresh_in_flight: None,
            since_ms: None,
            last_ms: None,
            end_ms: None,
            stop_at_ms: None,
            seen_ids: HashSet::new(),
        }
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    pub fn run_id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    pub fn done_count(&self) -> usize {
        self.done_durations_ms.len()
    }

    pub fn events(&self) -> &[SessionEvent] {
        &self.events
    }

    pub fn unresolved(&self) -> bool {
        self.unresolved
    }

    pub fn request(&self) -> Option<&str> {
        self.request.as_deref()
    }

    pub fn last_reported_completed(&self) -> Option<u64> {
        self.last_reported_completed
    }

    /// Last reported in-flight count preserved for evidence display even after contact loss.
    pub fn last_reported_in_flight(&self) -> Option<u64> {
        self.last_reported_in_flight
    }

    /// Current in-flight activity count.
    ///
    /// Returns `ActivityCount::Known(0)` when `Idle`, `Complete`, or `Stopped`.
    /// Returns `ActivityCount::Unknown` when `Lost`, or when `Running`/`Pending`
    /// without a fresh report in the current connected epoch.
    pub fn current_in_flight(&self) -> ActivityCount {
        match self.state {
            SessionState::Idle | SessionState::Complete | SessionState::Stopped => {
                ActivityCount::Known(0)
            }
            SessionState::Lost => ActivityCount::Unknown,
            SessionState::Running | SessionState::Pending => match self.fresh_in_flight {
                Some(count) => ActivityCount::Known(count),
                None => ActivityCount::Unknown,
            },
        }
    }

    /// Whether restarting via `start` is permitted in the current state.
    pub fn can_start(&self) -> bool {
        matches!(
            self.state,
            SessionState::Idle | SessionState::Complete | SessionState::Stopped
        )
    }

    /// Starts a new run if `id` is non-empty, not previously used on this session,
    /// and the session is in `Idle`, `Complete`, or `Stopped`.
    pub fn start(&mut self, id: &str, t_ms: u64) -> bool {
        if id.is_empty() || !self.can_start() || self.seen_ids.contains(id) {
            return false;
        }
        self.seen_ids.insert(id.to_owned());
        self.state = SessionState::Running;
        self.id = Some(id.to_owned());
        self.done_durations_ms.clear();
        self.events.clear();
        self.unresolved = false;
        self.request = None;
        self.last_reported_completed = None;
        self.last_reported_in_flight = None;
        self.fresh_in_flight = None;
        self.since_ms = Some(t_ms);
        self.last_ms = Some(t_ms);
        self.end_ms = None;
        self.stop_at_ms = None;
        self.push_event(t_ms, "Demo run started");
        true
    }

    /// Records a completed-step count report for the active run.
    pub fn report_completed(&mut self, id: &str, count: u64) -> bool {
        if self.id.as_deref() == Some(id) && self.state.is_connected_active() {
            self.last_reported_completed = Some(count);
            true
        } else {
            false
        }
    }

    /// Records a fresh in-flight count report for the active run.
    pub fn report_in_flight(&mut self, id: &str, count: u64) -> bool {
        if self.id.as_deref() == Some(id) && self.state.is_connected_active() {
            self.last_reported_in_flight = Some(count);
            self.fresh_in_flight = Some(count);
            true
        } else {
            false
        }
    }

    /// Advances the running session by one step; completes after 4 steps.
    pub fn step(&mut self, id: &str, t_ms: u64) -> bool {
        if self.id.as_deref() != Some(id) || self.state != SessionState::Running {
            return false;
        }
        let delta = self
            .last_ms
            .map(|last| t_ms.saturating_sub(last))
            .unwrap_or(0);
        self.done_durations_ms.push(delta);
        let completed = self.done_durations_ms.len() as u64;
        self.report_completed(id, completed);
        self.last_ms = Some(t_ms);
        self.push_event(t_ms, format!("Step {completed} completed"));
        if completed == 4 {
            self.state = SessionState::Complete;
            self.end_ms = Some(t_ms);
            self.fresh_in_flight = None;
            self.push_event(t_ms, "Run complete");
        }
        true
    }

    /// Requests a stop on a running session, transitioning it to `Pending`.
    pub fn stop(&mut self, t_ms: u64) -> bool {
        if self.state != SessionState::Running {
            return false;
        }
        let Some(ref id) = self.id else {
            return false;
        };
        self.state = SessionState::Pending;
        self.request = Some(format!("stop-{id}"));
        self.unresolved = true;
        self.stop_at_ms = Some(t_ms);
        self.push_event(t_ms, "Stop requested by tester");
        true
    }

    /// Acknowledges a pending stop request when both `id` and `request` match.
    pub fn ack(&mut self, id: &str, request: &str, t_ms: u64) -> bool {
        if self.state != SessionState::Pending
            || self.id.as_deref() != Some(id)
            || self.request.as_deref() != Some(request)
        {
            return false;
        }
        self.state = SessionState::Stopped;
        self.end_ms = Some(t_ms);
        self.fresh_in_flight = None;
        self.push_event(t_ms, "Matching simulated acknowledgment received");
        true
    }

    /// Marks contact as lost for the active run.
    ///
    /// Preserves `last_reported_completed` and `last_reported_in_flight` for
    /// evidence reporting while clearing `fresh_in_flight` so `current_in_flight()`
    /// becomes `ActivityCount::Unknown`.
    pub fn contact_lost(&mut self, id: &str, t_ms: u64) -> bool {
        if self.id.as_deref() != Some(id) || !self.state.is_connected_active() {
            return false;
        }
        self.state = SessionState::Lost;
        self.end_ms = Some(t_ms);
        self.fresh_in_flight = None;
        self.push_event(t_ms, "Contact lost; current activity unknown");
        true
    }

    /// Re-establishes contact for a `Lost` session without inventing a fresh report.
    ///
    /// Restores `Pending` if a stop request is still `unresolved`, otherwise `Running`.
    /// `fresh_in_flight` remains `None` so `current_in_flight()` stays
    /// `ActivityCount::Unknown` until a new `report_in_flight` arrives.
    pub fn reconnect(&mut self, id: &str, t_ms: u64) -> bool {
        if self.id.as_deref() != Some(id) || self.state != SessionState::Lost {
            return false;
        }
        self.state = if self.unresolved {
            SessionState::Pending
        } else {
            SessionState::Running
        };
        self.end_ms = None;
        self.fresh_in_flight = None;
        self.push_event(t_ms, "Contact restored; awaiting fresh activity report");
        true
    }

    /// Formats the last-reported count evidence string matching `tests/crew_count_browser.py`.
    pub fn known_evidence_text(&self) -> String {
        match (self.last_reported_completed, self.last_reported_in_flight) {
            (None, None) => "No count reported.".to_owned(),
            (None, Some(flight)) => {
                format!("No completed count reported. Last reported: {flight} in flight.")
            }
            (Some(completed), None) => format!("Last reported: {completed} completed."),
            (Some(completed), Some(flight)) => {
                format!("Last reported: {completed} completed. Last reported: {flight} in flight.")
            }
        }
    }

    /// Formats the unknown-state message matching `tests/crew_count_browser.py` and
    /// `tests/crew_roster_loss_browser.py`.
    pub fn unknown_evidence_text(&self) -> Option<&'static str> {
        if self.state != SessionState::Lost {
            return None;
        }
        if self.unresolved {
            Some("Current activity is unknown. Stop is not confirmed.")
        } else {
            Some("Current activity is unknown.")
        }
    }

    fn push_event(&mut self, t_ms: u64, text: impl Into<String>) {
        self.events.push(SessionEvent {
            t_ms,
            text: text.into(),
        });
    }
}

/// Entry in a crew roster pairing a role with its session state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrewMember {
    pub role: CrewRole,
    pub session: CrewSession,
}

impl CrewMember {
    pub fn new(role: CrewRole) -> Self {
        Self {
            role,
            session: CrewSession::new(),
        }
    }
}

/// Projected activity summary across the entire crew roster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RosterProjection {
    pub total_members: usize,
    pub connected_active_members: usize,
    pub lost_members: usize,
    pub idle_or_finished_members: usize,
    /// Sum of `Known(n)` across members that have a known current in-flight count.
    pub known_in_flight_sum: u64,
    /// Overall projected in-flight count: `Unknown` if any member's current activity is `Unknown`.
    pub projected_in_flight: ActivityCount,
}

/// Deterministic crew roster managing multiple crew members and selection state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrewRoster {
    members: Vec<CrewMember>,
    selected_index: usize,
}

impl CrewRoster {
    /// Creates the default 4-member roster (`Coder`, `Chief`, `Researcher`, `Auditor`).
    pub fn default_crew() -> Self {
        Self::with_roles([
            CrewRole::Coder,
            CrewRole::Chief,
            CrewRole::Researcher,
            CrewRole::Auditor,
        ])
    }

    /// Creates a roster with the specified roles.
    pub fn with_roles(roles: impl IntoIterator<Item = CrewRole>) -> Self {
        let members: Vec<CrewMember> = roles.into_iter().map(CrewMember::new).collect();
        Self {
            members,
            selected_index: 0,
        }
    }

    pub fn members(&self) -> &[CrewMember] {
        &self.members
    }

    pub fn selected_index(&self) -> usize {
        self.selected_index
    }

    pub fn selected(&self) -> Option<&CrewMember> {
        self.members.get(self.selected_index)
    }

    pub fn selected_mut(&mut self) -> Option<&mut CrewMember> {
        self.members.get_mut(self.selected_index)
    }

    /// Selects a member by index without altering any member's session state.
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.members.len() {
            self.selected_index = index;
            true
        } else {
            false
        }
    }

    /// Looks up a member by role.
    pub fn member(&self, role: CrewRole) -> Option<&CrewMember> {
        self.members.iter().find(|m| m.role == role)
    }

    /// Looks up a mutable member by role.
    pub fn member_mut(&mut self, role: CrewRole) -> Option<&mut CrewMember> {
        self.members.iter_mut().find(|m| m.role == role)
    }

    /// Computes the deterministic roster activity projection.
    pub fn project_activity(&self) -> RosterProjection {
        let mut connected_active_members = 0usize;
        let mut lost_members = 0usize;
        let mut idle_or_finished_members = 0usize;
        let mut known_in_flight_sum = 0u64;
        let mut any_unknown = false;

        for member in &self.members {
            let state = member.session.state();
            if state.is_connected_active() {
                connected_active_members += 1;
            } else if state == SessionState::Lost {
                lost_members += 1;
            } else {
                idle_or_finished_members += 1;
            }

            match member.session.current_in_flight() {
                ActivityCount::Known(n) => known_in_flight_sum += n,
                ActivityCount::Unknown => any_unknown = true,
            }
        }

        let projected_in_flight = if any_unknown {
            ActivityCount::Unknown
        } else {
            ActivityCount::Known(known_in_flight_sum)
        };

        RosterProjection {
            total_members: self.members.len(),
            connected_active_members,
            lost_members,
            idle_or_finished_members,
            known_in_flight_sum,
            projected_in_flight,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_run_lifecycle_and_completion() {
        let mut s = CrewSession::new();
        assert_eq!(s.state(), SessionState::Idle);
        assert_eq!(s.current_in_flight(), ActivityCount::Known(0));
        assert!(s.can_start());

        assert!(s.start("run-1", 0));
        assert_eq!(s.state(), SessionState::Running);
        assert!(!s.can_start());
        assert!(s.report_in_flight("run-1", 1));
        assert_eq!(s.current_in_flight(), ActivityCount::Known(1));
        assert_eq!(s.last_reported_in_flight(), Some(1));

        assert!(s.step("run-1", 1000));
        assert!(s.step("run-1", 2000));
        assert!(s.step("run-1", 3000));
        assert_eq!(s.state(), SessionState::Running);
        assert_eq!(s.done_count(), 3);
        assert_eq!(s.last_reported_completed(), Some(3));

        assert!(s.step("run-1", 4000));
        assert_eq!(s.state(), SessionState::Complete);
        assert_eq!(s.done_count(), 4);
        assert_eq!(s.current_in_flight(), ActivityCount::Known(0));
        assert!(s.can_start());

        // Never recycle the same run ID on the same session.
        assert!(!s.start("run-1", 5000));
        assert!(s.start("run-2", 5000));
    }

    #[test]
    fn contact_loss_with_last_reported_zero_one_and_none() {
        for (last_flight, expected_text) in [
            (None, "No count reported."),
            (
                Some(0),
                "No completed count reported. Last reported: 0 in flight.",
            ),
            (
                Some(1),
                "No completed count reported. Last reported: 1 in flight.",
            ),
        ] {
            let mut s = CrewSession::new();
            assert!(s.start("run-1", 0));
            if let Some(flight) = last_flight {
                assert!(s.report_in_flight("run-1", flight));
                assert_eq!(s.current_in_flight(), ActivityCount::Known(flight));
            }
            assert!(s.contact_lost("run-1", 100));
            assert_eq!(s.state(), SessionState::Lost);
            // Current activity MUST be Unknown, never stale 0 or stale 1.
            assert_eq!(s.current_in_flight(), ActivityCount::Unknown);
            // Last reported in-flight count is preserved separately.
            assert_eq!(s.last_reported_in_flight(), last_flight);
            assert_eq!(s.known_evidence_text(), expected_text);
            assert_eq!(
                s.unknown_evidence_text(),
                Some("Current activity is unknown.")
            );
            assert!(!s.can_start());
        }
    }

    #[test]
    fn contact_loss_stale_ids_no_restart_and_confirmed_halt_semantics() {
        // Mirrors tests/crew_contact.cjs
        for count in [0u64, 1u64] {
            let mut s = CrewSession::new();
            assert!(s.start("1", 0));
            if count > 0 {
                assert!(s.step("1", 5));
            }
            assert!(s.stop(10));
            assert!(!s.contact_lost("2", 12));
            assert_eq!(s.state(), SessionState::Pending);

            assert!(s.contact_lost("1", 14));
            assert!(!s.step("1", 20));
            assert!(!s.start("2", 22));
            assert_eq!(s.state(), SessionState::Lost);
            assert_eq!(s.done_count() as u64, count);
            assert!(!s.ack("2", "stop-1", 25));
            assert_eq!(s.state(), SessionState::Lost);
            assert_eq!(s.current_in_flight(), ActivityCount::Unknown);
            assert_eq!(
                s.unknown_evidence_text(),
                Some("Current activity is unknown. Stop is not confirmed.")
            );
        }

        // Confirmed stop followed by late contactLost remains Stopped with unresolved=true.
        let mut s = CrewSession::new();
        assert!(s.start("3", 0));
        assert!(s.stop(1));
        assert!(s.ack("3", "stop-3", 2));
        assert!(!s.contact_lost("3", 3));
        assert_eq!(s.state(), SessionState::Stopped);
        assert!(s.unresolved());
        assert_eq!(s.current_in_flight(), ActivityCount::Known(0));
    }

    #[test]
    fn reconnect_without_fresh_report_keeps_current_activity_unknown() {
        let mut s = CrewSession::new();
        assert!(s.start("r1", 0));
        assert!(s.report_in_flight("r1", 1));
        assert_eq!(s.current_in_flight(), ActivityCount::Known(1));

        assert!(s.contact_lost("r1", 50));
        assert_eq!(s.current_in_flight(), ActivityCount::Unknown);
        assert_eq!(s.last_reported_in_flight(), Some(1));

        // Reconnect without a fresh report: stale pre-loss `1` MUST NOT masquerade as current activity.
        assert!(s.reconnect("r1", 100));
        assert_eq!(s.state(), SessionState::Running);
        assert_eq!(s.last_reported_in_flight(), Some(1));
        assert_eq!(s.current_in_flight(), ActivityCount::Unknown);

        // Once a fresh report arrives after reconnect, current activity becomes Known again.
        assert!(s.report_in_flight("r1", 0));
        assert_eq!(s.current_in_flight(), ActivityCount::Known(0));
        assert_eq!(s.last_reported_in_flight(), Some(0));
    }

    #[test]
    fn roster_active_counts_and_selection_preserve_lost_badge() {
        let mut roster = CrewRoster::default_crew();
        assert_eq!(roster.members().len(), 4);

        // Coder running with 2 in flight, Chief running with 1 in flight.
        {
            let coder = roster.member_mut(CrewRole::Coder).unwrap();
            assert!(coder.session.start("c1", 0));
            assert!(coder.session.report_in_flight("c1", 2));
        }
        {
            let chief = roster.member_mut(CrewRole::Chief).unwrap();
            assert!(chief.session.start("ch1", 0));
            assert!(chief.session.report_in_flight("ch1", 1));
        }

        let proj = roster.project_activity();
        assert_eq!(proj.connected_active_members, 2);
        assert_eq!(proj.lost_members, 0);
        assert_eq!(proj.idle_or_finished_members, 2);
        assert_eq!(proj.known_in_flight_sum, 3);
        assert_eq!(proj.projected_in_flight, ActivityCount::Known(3));

        // Lose contact with Coder while selecting Chief (mirrors crew_roster_loss_browser.py).
        assert!(roster
            .member_mut(CrewRole::Coder)
            .unwrap()
            .session
            .contact_lost("c1", 10));
        assert!(roster.select(1)); // Select Chief
        assert_eq!(roster.selected().unwrap().role, CrewRole::Chief);

        let coder = roster.member(CrewRole::Coder).unwrap();
        assert_eq!(coder.session.state().badge(), "?");
        assert_eq!(coder.session.last_reported_in_flight(), Some(2));
        assert_eq!(coder.session.current_in_flight(), ActivityCount::Unknown);

        // Overall roster projection MUST be Unknown when any member is lost.
        let proj_after_loss = roster.project_activity();
        assert_eq!(proj_after_loss.connected_active_members, 1);
        assert_eq!(proj_after_loss.lost_members, 1);
        assert_eq!(proj_after_loss.known_in_flight_sum, 1);
        assert_eq!(proj_after_loss.projected_in_flight, ActivityCount::Unknown);
    }

    #[test]
    fn count_evidence_formatting_cases() {
        let mut s = CrewSession::new();
        assert!(s.start("r1", 0));
        assert_eq!(s.known_evidence_text(), "No count reported.");

        assert!(s.report_completed("r1", 0));
        assert_eq!(s.known_evidence_text(), "Last reported: 0 completed.");

        assert!(s.report_in_flight("r1", 1));
        assert_eq!(
            s.known_evidence_text(),
            "Last reported: 0 completed. Last reported: 1 in flight."
        );

        assert!(s.step("r1", 2000));
        assert_eq!(
            s.known_evidence_text(),
            "Last reported: 1 completed. Last reported: 1 in flight."
        );
    }

    #[test]
    fn role_normalization_matches_bots_js() {
        assert_eq!(CrewRole::from_name("  CHIEF "), CrewRole::Chief);
        assert_eq!(CrewRole::from_name("researcher"), CrewRole::Researcher);
        assert_eq!(CrewRole::from_name("Auditor"), CrewRole::Auditor);
        assert_eq!(CrewRole::from_name("coder"), CrewRole::Coder);
        assert_eq!(CrewRole::from_name("unknown"), CrewRole::Coder);
    }
}
