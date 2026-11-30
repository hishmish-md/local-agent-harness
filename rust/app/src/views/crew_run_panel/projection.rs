//! Read-only view of the existing timer; no advance, dispatch, or persistence.
use super::{label, Demo, DEMO, TASKS};
use pw_roster::SessionState;
use std::fmt::Write;

pub(in crate::views) struct Snapshot {
    pub selected: usize,
    pub statuses: [&'static str; 4],
    pub state: SessionState,
    pub title: &'static str,
    pub prompt: &'static str,
    pub identifier: String,
    pub activity: String,
    pub evidence: String,
    pub events: String,
}

impl Snapshot {
    fn read(demo: &Demo) -> Self {
        let selected = demo.roster.selected_index();
        let session = &demo.roster.selected().expect("fixed roster").session;
        let state = session.state();
        let (title, prompt, steps) = TASKS[selected];
        let identifier = session
            .run_id()
            .map_or_else(|| "New run".into(), |id| format!("Run #{id}"));
        let mut activity = String::new();
        if state == SessionState::Idle {
            activity.push_str("No activity yet. Start a demo run to see its steps.");
        } else {
            for (i, name) in steps.iter().enumerate() {
                let status = if i < session.done_count() {
                    "Finished"
                } else if i > session.done_count() {
                    if state == SessionState::Running {
                        "Queued"
                    } else {
                        "Not started"
                    }
                } else {
                    match state {
                        SessionState::Running => "In progress",
                        SessionState::Pending => "In flight · outcome unknown",
                        SessionState::Stopped | SessionState::Lost => "Outcome not reported",
                        _ => "Not started",
                    }
                };
                let _ = writeln!(activity, "{status}  ·  {name}");
            }
        }
        let (known, unknown) = match state {
            SessionState::Idle => ("No run has started.".into(), "No pending actions."),
            SessionState::Running => (session.known_evidence_text(), "The current step has not reported a result."),
            SessionState::Pending => (session.known_evidence_text(), "No new steps will start. Stop is not yet confirmed."),
            SessionState::Complete => ("All planned steps finished.".into(), "No outstanding simulated steps."),
            SessionState::Stopped => ("Matching simulated acknowledgment received.".into(), "Stop does not undo earlier actions. The already-started step has no confirmed result."),
            SessionState::Lost => (session.known_evidence_text(), session.unknown_evidence_text().unwrap_or("Current activity is unknown.")),
        };
        let evidence = if matches!(state, SessionState::Lost | SessionState::Pending) {
            format!("Still unknown\n{unknown}\n\nAlready happened\n{known}")
        } else {
            format!("Already happened\n{known}\n\nStill unknown\n{unknown}")
        };
        let mut events = String::new();
        if session.events().is_empty() {
            events.push_str("No events yet.");
        }
        for event in session.events() {
            let t = event.t_ms.saturating_sub(demo.timing[selected].start) / 100;
            let _ = writeln!(events, "+{}.{:01}s  ·  {}", t / 10, t % 10, event.text);
        }
        Self {
            selected,
            statuses: std::array::from_fn(|i| label(demo.roster.members()[i].session.state())),
            state,
            title,
            prompt,
            identifier,
            activity,
            evidence,
            events,
        }
    }
}

pub(in crate::views) fn snapshot() -> Snapshot {
    DEMO.with(|demo| Snapshot::read(&demo.borrow()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_report_scoped_history_and_ambiguous_stop() {
        let mut demo = Demo::default();
        let baseline = Snapshot::read(&demo);
        demo.act(false, 100);
        let started = Snapshot::read(&demo);
        assert_eq!(started.identifier, "Run #001");
        demo.act(false, 1800);
        assert!(Snapshot::read(&demo)
            .evidence
            .contains("Stop is not yet confirmed"));
        demo.act(true, 1900);
        let loss = Snapshot::read(&demo);
        demo.advance(15_000);
        let later = Snapshot::read(&demo);
        assert_eq!(loss.identifier, later.identifier);
        assert_eq!(loss.activity, later.activity);
        assert_eq!(loss.events, later.events);
        assert!(!later.events.contains("Step 2 completed"));
        assert!(!later.events.contains("acknowledgment received"));
        assert!(later
            .evidence
            .contains("Current activity is unknown. Stop is not confirmed."));
        for i in 1..4 {
            demo.roster.select(i);
            assert_eq!(Snapshot::read(&demo).events, baseline.events);
            assert_eq!(Snapshot::read(&demo).statuses[i], "Ready");
        }
    }
}
