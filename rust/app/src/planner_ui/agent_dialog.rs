//! Keyboard-accessible Win32 Add/Edit/Rename Agent dialog with focus return.

use super::state::PlannerAgent;
use super::win32_modal::{run_dialog, TwoFieldSpec};
use windows_sys::Win32::Foundation::HWND;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentDialogResult {
    pub saved: bool,
    pub name: String,
    pub role: String,
    pub icon: u8,
    pub focus_restored: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentDialogCapture {
    pub title: String,
    pub name_label: &'static str,
    pub role_label: &'static str,
    pub initial_name: String,
    pub initial_role: String,
    pub tab_order: &'static [&'static str],
}

pub fn capture_agent_dialog(existing: Option<&PlannerAgent>) -> AgentDialogCapture {
    let (title, initial_name, initial_role) = match existing {
        Some(a) => ("Agent profile".into(), a.name.clone(), a.role.clone()),
        None => ("Create an agent".into(), String::new(), String::new()),
    };
    AgentDialogCapture {
        title,
        name_label: "Agent name",
        role_label: "Role",
        initial_name,
        initial_role,
        tab_order: &[
            "name_edit",
            "role_edit",
            "icon_1",
            "icon_2",
            "icon_3",
            "icon_4",
            "icon_5",
            "icon_6",
            "icon_7",
            "icon_8",
            "save_button",
            "cancel_button",
        ],
    }
}

/// Opens the modal Win32 Add/Edit/Rename Agent dialog and restores caller focus on exit.
///
/// # Safety
/// Must be called on the Win32 UI thread with a valid owner `HWND` (or null).
pub unsafe fn show_agent_dialog(
    owner: HWND,
    st: &super::state::PlannerState,
    existing: Option<&PlannerAgent>,
) -> AgentDialogResult {
    let cap = capture_agent_dialog(existing);

    let names = super::state::BUILT
        .iter()
        .map(|v| v.to_lowercase())
        .chain(
            st.agents
                .iter()
                .filter(|a| existing.is_none_or(|old| old.id != a.id))
                .map(|a| a.name.to_lowercase()),
        )
        .collect();
    let out = run_dialog(
        owner,
        &TwoFieldSpec {
            class_name: "CrewPlannerAgentDlg",
            title: &cap.title,
            label1: cap.name_label,
            init1: &cap.initial_name,
            label2: cap.role_label,
            init2: &cap.initial_role,
        },
        Some((existing.map_or(0, |a| a.icon), names)),
    );
    AgentDialogResult {
        saved: out.saved,
        name: out.val1,
        role: out.val2,
        icon: out.icon,
        focus_restored: out.focus_restored,
    }
}
