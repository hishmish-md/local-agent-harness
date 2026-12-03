//! Native adapter for the original workspace.js timer-driven, inert crew demo.
#[path = "crew_run_panel/projection.rs"]
mod crew_projection;
pub(super) use crew_projection::snapshot as crew_snapshot;

use pw_roster::{CrewRole, CrewRoster, SessionState};
use std::{cell::RefCell, collections::VecDeque, fmt::Write, time::Instant};

const ROLES: [CrewRole; 4] = [
    CrewRole::Coder,
    CrewRole::Chief,
    CrewRole::Researcher,
    CrewRole::Auditor,
];
const TASKS: [(&str, &str, [&str; 4]); 4] = [
    (
        "Workspace cleanup",
        "Find stale fixtures and draft a cleanup summary.",
        [
            "Read workspace",
            "Inspect fixtures",
            "Draft summary",
            "Check cleanup plan",
        ],
    ),
    (
        "Shift handoff",
        "Prepare a handoff from the sample activity log.",
        [
            "Read brief",
            "Group events",
            "Draft handoff",
            "Review handoff",
        ],
    ),
    (
        "Source review",
        "Compare the sources in this offline sample.",
        [
            "Read index",
            "Group sources",
            "Compare notes",
            "Review findings",
        ],
    ),
    (
        "Evidence check",
        "Check the sample report against its evidence.",
        [
            "Read report",
            "Trace events",
            "Compare evidence",
            "Review exceptions",
        ],
    ),
];
const STEPS: [u64; 4] = [1600, 3600, 6200, 10000];

#[derive(Default)]
struct Timing {
    start: u64,
    end: Option<u64>,
    ack_at: Option<u64>,
    zero: bool,
    one: bool,
}
struct Demo {
    roster: CrewRoster,
    timing: [Timing; 4],
    history: VecDeque<String>,
    sequence: u64,
    origin: Instant,
}
impl Default for Demo {
    fn default() -> Self {
        Self {
            roster: CrewRoster::default_crew(),
            timing: Default::default(),
            history: VecDeque::new(),
            sequence: 0,
            origin: Instant::now(),
        }
    }
}

fn label(state: SessionState) -> &'static str {
    match state {
        SessionState::Idle => "Ready",
        SessionState::Running => "Running",
        SessionState::Pending => "Stop requested",
        SessionState::Complete => "Run complete",
        SessionState::Stopped => "Stop confirmed",
        SessionState::Lost => "Contact lost",
    }
}
impl Demo {
    fn now(&self) -> u64 {
        self.origin
            .elapsed()
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX)
    }

    fn finish(&mut self, role: usize, now: u64) {
        let timing = &mut self.timing[role];
        if timing.end.replace(now).is_some() {
            return;
        }
        timing.ack_at = None;
        let member = &self.roster.members()[role];
        let id = member.session.run_id().unwrap_or_default();
        if self.history.len() == 4 {
            self.history.pop_front();
        }
        self.history.push_back(format!(
            "#{id} · {} · {}",
            member.role.label(),
            label(member.session.state())
        ));
    }

    fn act(&mut self, loss: bool, now: u64) {
        self.advance(now);
        let i = self.roster.selected_index();
        let session = &mut self
            .roster
            .selected_mut()
            .expect("fixed four roles")
            .session;
        if loss {
            if let Some(id) = session.run_id().map(str::to_owned) {
                if session.contact_lost(&id, now) {
                    self.finish(i, now);
                }
            }
            return;
        }
        if session.state() == SessionState::Running {
            if session.stop(now) {
                self.timing[i].ack_at = Some(now.saturating_add(4500));
            }
        } else if session.can_start() {
            if let Some(next) = self.sequence.checked_add(1) {
                if session.start(&format!("{next:03}"), now) {
                    self.sequence = next;
                    self.timing[i] = Timing {
                        start: now,
                        ..Default::default()
                    };
                }
            }
        }
    }

    fn advance(&mut self, now: u64) {
        for (i, role) in ROLES.into_iter().enumerate() {
            let session = &mut self
                .roster
                .member_mut(role)
                .expect("fixed four roles")
                .session;
            let Some(id) = session.run_id().map(str::to_owned) else {
                continue;
            };
            let timing = &mut self.timing[i];
            if session.state().is_connected_active() {
                let elapsed = now.saturating_sub(timing.start);
                if elapsed >= 650 && !timing.zero {
                    timing.zero = true;
                    session.report_completed(&id, 0);
                }
                if elapsed >= 1200 && !timing.one {
                    timing.one = true;
                    session.report_in_flight(&id, 1);
                }
                while session.state() == SessionState::Running {
                    let Some(delay) = STEPS.get(session.done_count()) else {
                        break;
                    };
                    if elapsed < *delay {
                        break;
                    }
                    session.step(&id, timing.start.saturating_add(*delay));
                }
            }
            if session.state() == SessionState::Complete && timing.end.is_none() {
                self.finish(i, self.timing[i].start.saturating_add(STEPS[3]));
            } else if session.state() == SessionState::Pending
                && timing.ack_at.is_some_and(|due| now >= due)
            {
                let due = timing.ack_at.take().expect("checked above");
                let request = session.request().unwrap_or_default().to_owned();
                if session.ack(&id, &request, due) {
                    self.finish(i, due);
                }
            }
        }
    }

    fn render(&self, now: u64) -> String {
        let i = self.roster.selected_index();
        let member = self.roster.selected().expect("fixed four roles");
        let session = &member.session;
        let state = session.state();
        let timing = &self.timing[i];
        let (title, description, steps) = TASKS[i];
        let elapsed = if session.run_id().is_some() {
            timing.end.unwrap_or(now).saturating_sub(timing.start) / 1000
        } else {
            0
        };
        let mut out = format!("{}  /  {title}\n{description}\nDemo mode · {}  |  Worked for {elapsed} sec · {} events\n", member.role.label(), label(state), session.events().len());
        match state {
            SessionState::Lost => {
                let _ = writeln!(
                    out,
                    "{} {}",
                    session.known_evidence_text(),
                    session.unknown_evidence_text().unwrap_or_default()
                );
            }
            SessionState::Pending => {
                out.push_str("No new steps will start. Stop is not yet confirmed.\n")
            }
            SessionState::Stopped => out.push_str(
                "Stop does not undo earlier actions. The in-flight step has no confirmed result.\n",
            ),
            SessionState::Complete => out.push_str("All planned steps finished.\n"),
            SessionState::Running => out.push_str("The current step has not reported a result.\n"),
            SessionState::Idle => out.push_str("No run has started.\n"),
        }
        out.push_str("\nACTIVITY\n");
        if let Some(id) = session.run_id() {
            let _ = writeln!(out, "Run #{id} / Simulation");
        }
        for (n, step) in steps.iter().enumerate() {
            let badge = if n < session.done_count() {
                "✓ Finished"
            } else if n > session.done_count() {
                "· Queued"
            } else {
                match state {
                    SessionState::Running => "▶ In progress",
                    SessionState::Pending => "◌ In flight · outcome unknown",
                    SessionState::Stopped | SessionState::Lost => "? Outcome not reported",
                    _ => "· Ready",
                }
            };
            let _ = writeln!(out, "{badge}  {step}");
        }
        out.push_str("\nEVENT LOG\n");
        for event in session.events() {
            let tenths = event.t_ms.saturating_sub(timing.start) / 100;
            let _ = writeln!(out, "+{}.{:01}s · {}", tenths / 10, tenths % 10, event.text);
        }
        out.push_str("\nRECENT RUNS\n");
        if self.history.is_empty() {
            out.push_str("No recent runs\n");
        }
        for item in self.history.iter().rev() {
            let _ = writeln!(out, "{item}");
        }
        out
    }
}

thread_local! { static DEMO: RefCell<Demo> = RefCell::new(Demo::default()); }
pub(crate) fn selected()->usize { DEMO.with(|s|s.borrow().roster.selected_index()) }
pub(crate) fn select(index: usize) {
    DEMO.with(|demo| {
        demo.borrow_mut().roster.select(index);
    });
}
pub(super) fn act(loss: bool) {
    DEMO.with(|d| {
        let mut d = d.borrow_mut();
        let now = d.now();
        d.act(loss, now);
    });
}
pub(crate) fn tick() {
    DEMO.with(|d| {
        let mut d = d.borrow_mut();
        let now = d.now();
        d.advance(now);
    });
}
pub(super) fn projection() -> (String, [&'static str; 4], SessionState) {
    DEMO.with(|d| {
        let d = d.borrow();
        (
            d.render(d.now()),
            std::array::from_fn(|i| label(d.roster.members()[i].session.state())),
            d.roster.selected().expect("fixed roster").session.state(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn losing_contact_discards_pending_ack_without_touching_other_agents() {
        let mut demo = Demo::default();
        demo.act(false, 0);
        demo.act(false, 1700);
        demo.act(true, 1800);
        demo.roster.select(1);
        demo.advance(15000);
        assert!(demo.render(15000).contains("#001 · Coder · Contact lost"));
        assert!(!demo.render(15000).contains("Demo run started"));
        demo.roster.select(0);
        demo.act(false, 15000);
        assert_eq!(demo.roster.members()[0].session.state(), SessionState::Lost);
        assert_eq!(demo.roster.members()[0].session.done_count(), 1);
        assert!(!demo
            .render(15000)
            .contains("Matching simulated acknowledgment"));
    }
    #[test]
    fn a_completed_run_can_restart_with_zero_elapsed_and_one_history_entry() {
        let mut demo = Demo::default();
        demo.act(false, 0);
        demo.advance(15000);
        assert_eq!(demo.roster.members()[0].session.done_count(), 4);
        assert_eq!(demo.history.len(), 1);
        demo.act(false, 15000);
        assert!(demo.render(15000).contains("Worked for 0 sec"));
        assert_eq!(demo.history.len(), 1);
    }
}
