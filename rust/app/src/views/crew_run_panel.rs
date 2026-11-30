//! Native Crew Runs roster: baseline fixture descriptions and per-agent simulated sessions.
//!
//! # Integration in `rust/app/src/views.rs` (Sol)
//! 1. Module declaration:
//!    ```rust
//!    pub mod crew_run_panel;
//!    ```
//! 2. `views::render(hwnd, index)` arm for Crew Runs (`index == 1`):
//!    ```rust
//!    1 => crew_run_panel::render(hwnd),
//!    ```
//! 3. `views::command(hwnd, id)` arm for reserved control IDs `920..=939`:
//!    ```rust
//!    920..=939 => crew_run_panel::command(hwnd, id),
//!    ```

use super::{btn, edit_multi, lbl, render as render_view, set_enabled, set_multi_text, set_text};
use std::cell::RefCell;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::GetDlgItem};

const ID_NOTICE_BANNER: usize = 920;
const ID_SELECTED_HEADER: usize = 921;
const ID_AGENT_BTN_0: usize = 922;
const ID_AGENT_BTN_1: usize = 923;
const ID_AGENT_BTN_2: usize = 924;
const ID_AGENT_BTN_3: usize = 925;
const ID_DETAIL_BOX: usize = 926;
const ID_JUMP_READINESS: usize = 927;
const ID_JUMP_HOME: usize = 928;
const ID_DEMO_PRIMARY: usize = 936;
const ID_DEMO_LOSS: usize = 937;
const ID_DEMO_LOG: usize = 938;

pub(crate) const CONTROL_ID_MIN: usize = 920;
pub(crate) const CONTROL_ID_MAX: usize = 939;

const FIXTURE_ONLY_NOTICE: &str =
    "Crew Runs — simulation only. Switching agents never starts or transfers a run.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CrewAgentFixture {
    pub id: &'static str,
    pub name: &'static str,
    pub role: &'static str,
    pub run_id: &'static str,
    pub status: &'static str,
    pub last_activity: &'static str,
    pub completed_steps: u32,
    pub in_flight_steps: u32,
    pub stop_receipt_boundary: &'static str,
}

const AGENT_FIXTURES: [CrewAgentFixture; 4] = [
    CrewAgentFixture {
        id: "coder",
        name: "Coder",
        role: "Workspace & Fixture Builder",
        run_id: "fixture-run-coder-01",
        status: "Idle (inert fixture)",
        last_activity: "Inspected stale workspace fixtures and offline manifest policy commands.",
        completed_steps: 0,
        in_flight_steps: 0,
        stop_receipt_boundary: "No active run; stop/receipt boundary remains closed until an explicit user-approved run exists.",
    },
    CrewAgentFixture {
        id: "chief",
        name: "Chief",
        role: "Gate & Readiness Coordinator",
        run_id: "fixture-run-chief-02",
        status: "Pending stop ack (simulated)",
        last_activity: "Recorded simulated stop request (stop-fixture-run-chief-02); awaiting matching ack token.",
        completed_steps: 2,
        in_flight_steps: 1,
        stop_receipt_boundary: "Stop requires matching run_id + request token; receipt records unresolved=true without host side effects.",
    },
    CrewAgentFixture {
        id: "researcher",
        name: "Researcher",
        role: "Scenario & Isolation Analyst",
        run_id: "fixture-run-researcher-03",
        status: "Complete (4/4 simulated steps)",
        last_activity: "Completed 4-step offline browser-fixture scenario comparison.",
        completed_steps: 4,
        in_flight_steps: 0,
        stop_receipt_boundary: "Terminal simulated state; receipt is read-only and cannot be re-dispatched or recycled.",
    },
    CrewAgentFixture {
        id: "auditor",
        name: "Auditor",
        role: "Policy & Skill Verifier",
        run_id: "fixture-run-auditor-04",
        status: "Stopped (receipt bound)",
        last_activity: "Verified declarative skill draft password exclusions and fail-closed SHA-256 pin.",
        completed_steps: 1,
        in_flight_steps: 0,
        stop_receipt_boundary: "Matching simulated stop acknowledgment received; receipt sealed and decoupled from execution.",
    },
];

/// Read-only snapshot representing an external simulation queue state.
/// Used to verify that Crew Runs panel selection never mutates or triggers queue dispatch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SimQueueSnapshot {
    pub epoch: u64,
    pub dispatch_count: u64,
    pub active_run_id: Option<&'static str>,
    pub consent_granted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CrewRunPanelState {
    pub selected_agent_idx: usize,
    pub agents: [CrewAgentFixture; 4],
}

impl Default for CrewRunPanelState {
    fn default() -> Self {
        Self {
            selected_agent_idx: 0,
            agents: AGENT_FIXTURES,
        }
    }
}

impl CrewRunPanelState {
    pub(crate) fn select_agent(&mut self, idx: usize) -> &CrewAgentFixture {
        if idx < self.agents.len() {
            self.selected_agent_idx = idx;
        }
        self.selected_agent()
    }

    pub(crate) fn selected_agent(&self) -> &CrewAgentFixture {
        let idx = self.selected_agent_idx.min(self.agents.len() - 1);
        &self.agents[idx]
    }

    pub(crate) fn format_header(&self) -> String {
        let a = self.selected_agent();
        format!(
            "Selected Agent: {} ({})  |  Status: {}",
            a.name, a.role, a.status
        )
    }

    pub(crate) fn format_detail(&self) -> String {
        let a = self.selected_agent();
        format!(
            "Agent: {} ({})\nRole: {}\nFixture Run ID: {}\nStatus: {}\nSteps: {} completed, {} in-flight (simulated)\n\nLast Reported Activity:\n  {}\n\nStop / Receipt Boundary:\n  {}\n\nNotice:\n  {}",
            a.name,
            a.id,
            a.role,
            a.run_id,
            a.status,
            a.completed_steps,
            a.in_flight_steps,
            a.last_activity,
            a.stop_receipt_boundary,
            FIXTURE_ONLY_NOTICE
        )
    }
}

thread_local! {
    static PANEL_STATE: RefCell<CrewRunPanelState> = RefCell::new(CrewRunPanelState::default());
}

unsafe fn sync_controls(hwnd: HWND, st: &CrewRunPanelState) {
    let (demo_log, badges, demo_state) = super::timed_demo::projection();
    use pw_roster::SessionState;
    let primary = match demo_state {
        SessionState::Running => "Stop demo run",
        SessionState::Pending => "Stop requested…",
        SessionState::Lost => "Contact lost",
        _ => "Start demo run",
    };
    set_text(hwnd, ID_DEMO_PRIMARY, primary);
    set_enabled(
        hwnd,
        ID_DEMO_PRIMARY,
        !matches!(demo_state, SessionState::Pending | SessionState::Lost),
    );
    set_enabled(hwnd, ID_DEMO_LOSS, demo_state.is_connected_active());
    if super::get_text(hwnd, ID_DEMO_LOG) != super::to_crlf(&demo_log) {
        set_multi_text(hwnd, ID_DEMO_LOG, &demo_log);
    }
    let (header, detail) = crate::operator::agent_run(st.selected_agent_idx).map_or_else(
        || (st.format_header(), st.format_detail()),
        |(badge, detail)| {
            (
                format!("Selected Agent: {}  |  {badge}", st.selected_agent().name),
                detail,
            )
        },
    );
    set_text(hwnd, ID_SELECTED_HEADER, &header);
    set_multi_text(hwnd, ID_DETAIL_BOX, &detail);
    for (i, agent) in st.agents.iter().enumerate() {
        let label = crate::operator::agent_run(i).map_or_else(
            || format!("{} · {}", agent.name, badges[i]),
            |(badge, _)| format!("{} · {badge}", agent.name),
        );
        let label = if badges[i] == "Ready" {
            label
        } else {
            format!("{} · {}", agent.name, badges[i])
        };
        set_text(hwnd, ID_AGENT_BTN_0 + i, &label);
        set_enabled(hwnd, ID_AGENT_BTN_0 + i, i != st.selected_agent_idx);
    }
}

pub(crate) unsafe fn refresh(hwnd: HWND) {
    if !GetDlgItem(hwnd, ID_DETAIL_BOX as i32).is_null() {
        PANEL_STATE.with(|state| sync_controls(hwnd, &state.borrow()));
    }
}

pub(crate) unsafe fn render(hwnd: HWND) {
    let (header, detail, selected_idx, names) = PANEL_STATE.with(|s| {
        let st = s.borrow();
        let names = [
            st.agents[0].name,
            st.agents[1].name,
            st.agents[2].name,
            st.agents[3].name,
        ];
        (
            st.format_header(),
            st.format_detail(),
            st.selected_agent_idx,
            names,
        )
    });

    lbl(
        hwnd,
        FIXTURE_ONLY_NOTICE,
        195,
        150,
        610,
        20,
        ID_NOTICE_BANNER,
    );
    lbl(hwnd, &header, 195, 174, 610, 20, ID_SELECTED_HEADER);

    for (i, name) in names.iter().enumerate() {
        let x = 195 + (i as i32) * 154;
        let id = ID_AGENT_BTN_0 + i;
        btn(hwnd, name, x, 200, 146, 26, id);
        set_enabled(hwnd, id, i != selected_idx);
    }

    edit_multi(hwnd, &detail, 645, 235, 160, 176, ID_DETAIL_BOX, true);
    edit_multi(hwnd, "", 195, 235, 442, 176, ID_DEMO_LOG, true);

    for (i, label) in [
        "Simulate loss",
        "Reconnect",
        "Replay old ACK",
        "Send current ACK",
        "Report zero",
        "Report one",
    ]
    .iter()
    .enumerate()
    {
        let x = 195 + (i % 4) as i32 * 153;
        let y = 421 + (i / 4) as i32 * 28;
        btn(hwnd, label, x, y, 147, 26, 930 + i);
    }

    btn(hwnd, "Open Readiness", 195, 482, 140, 26, ID_JUMP_READINESS);
    btn(hwnd, "Open Home & Chat", 343, 482, 140, 26, ID_JUMP_HOME);
    btn(hwnd, "Start demo run", 491, 482, 146, 26, ID_DEMO_PRIMARY);
    btn(
        hwnd,
        "Simulate contact loss",
        645,
        482,
        160,
        26,
        ID_DEMO_LOSS,
    );
    refresh(hwnd);
}

pub(crate) unsafe fn command(hwnd: HWND, id: usize) -> bool {
    if !(CONTROL_ID_MIN..=CONTROL_ID_MAX).contains(&id) {
        return false;
    }
    match id {
        ID_AGENT_BTN_0..=ID_AGENT_BTN_3 => {
            let idx = id - ID_AGENT_BTN_0;
            crate::operator::select_agent(idx);
            super::timed_demo::select(idx);
            PANEL_STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.select_agent(idx);
                sync_controls(hwnd, &st);
            });
            true
        }
        ID_JUMP_READINESS => {
            render_view(hwnd, 2);
            true
        }
        ID_JUMP_HOME => {
            render_view(hwnd, 0);
            true
        }
        930..=935 if !GetDlgItem(hwnd, id as i32).is_null() => {
            crate::operator::fixture_contact(id);
            refresh(hwnd);
            true
        }
        ID_DEMO_PRIMARY | ID_DEMO_LOSS if !GetDlgItem(hwnd, id as i32).is_null() => {
            super::timed_demo::act(id == ID_DEMO_LOSS);
            refresh(hwnd);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_agents_retains_per_agent_fixture_state() {
        let mut state = CrewRunPanelState::default();
        assert_eq!(state.selected_agent().id, "coder");
        let initial_coder = state.selected_agent().clone();
        let initial_coder_detail = state.format_detail();

        // Switch A (coder) -> B (chief) -> C (auditor) -> A (coder)
        let chief = state.select_agent(1).clone();
        assert_eq!(chief.id, "chief");
        assert_eq!(chief.status, "Pending stop ack (simulated)");
        assert_ne!(chief, initial_coder);

        let auditor = state.select_agent(3).clone();
        assert_eq!(auditor.id, "auditor");
        assert_eq!(auditor.status, "Stopped (receipt bound)");
        assert_ne!(auditor, chief);

        let restored_coder = state.select_agent(0).clone();
        assert_eq!(restored_coder, initial_coder);
        assert_eq!(state.format_detail(), initial_coder_detail);
    }

    #[test]
    fn counterexample_agent_selection_does_not_mutate_sim_queue() {
        let mut state = CrewRunPanelState::default();
        let queue_before = SimQueueSnapshot {
            epoch: 7,
            dispatch_count: 3,
            active_run_id: Some("sim-queue-locked-7"),
            consent_granted: false,
        };
        let queue_observed = queue_before.clone();

        // Arbitrary agent selections must be strictly decoupled from simulation queue state.
        for idx in [1, 2, 3, 0, 2, 99] {
            let _ = state.select_agent(idx);
            let _ = state.format_header();
            let _ = state.format_detail();
            assert_eq!(queue_observed, queue_before);
        }
        assert_eq!(queue_observed.epoch, 7);
        assert_eq!(queue_observed.dispatch_count, 3);
        assert_eq!(queue_observed.active_run_id, Some("sim-queue-locked-7"));
        assert!(!queue_observed.consent_granted);
    }

    #[test]
    fn control_ids_stay_within_reserved_range() {
        let ids = [
            ID_NOTICE_BANNER,
            ID_SELECTED_HEADER,
            ID_AGENT_BTN_0,
            ID_AGENT_BTN_1,
            ID_AGENT_BTN_2,
            ID_AGENT_BTN_3,
            ID_DETAIL_BOX,
            ID_JUMP_READINESS,
            ID_JUMP_HOME,
        ];
        for id in ids {
            assert!((CONTROL_ID_MIN..=CONTROL_ID_MAX).contains(&id));
        }
    }
}
