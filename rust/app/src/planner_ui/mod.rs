//! Native Win32 Planner surfaces: Add agent and Today's tasks (NEON-B23-PLANNER-SCREEN-08).
//!
//! Owns `planner_ui/` only; does not replace Home, Crew, or common chrome, and never triggers
//! model calls or live dispatch.

#[allow(dead_code)]
pub mod agent_dialog;
#[allow(dead_code)]
pub mod state;
#[allow(dead_code)]
pub mod store;
#[allow(dead_code)]
pub mod task_dialog;
#[cfg(test)]
mod tests;
#[allow(dead_code)]
pub mod win32_modal;

use windows_sys::Win32::Foundation::HWND;

pub const CMD_ADD_AGENT: usize = 5100;
pub const CMD_TODAY_TASKS: usize = 5200;

/// Narrow WM_COMMAND hook for Planner dialogs. Returns `true` if handled.
///
/// # Safety
/// Must be called on the Win32 UI thread with a valid owner `HWND`.
pub unsafe fn handle_command(owner: HWND, cmd_id: usize) -> bool {
    match cmd_id {
        CMD_ADD_AGENT => {
            let path = store::default_profile_path();
            if let Ok(mut st) = store::load_or_default(&path) {
                let res = agent_dialog::show_agent_dialog(owner, None);
                if res.saved && st.create_agent(&res.name, &res.role).is_ok() {
                    let _ = store::save_atomic(&path, &st);
                }
            }
            true
        }
        CMD_TODAY_TASKS => {
            let path = store::default_profile_path();
            if let Ok(mut st) = store::load_or_default(&path) {
                let res = task_dialog::show_task_dialog(owner, None, "2026-11-30");
                if res.saved && st.create_task(&res.title, &res.task_day).is_ok() {
                    let _ = store::save_atomic(&path, &st);
                }
            }
            true
        }
        _ => false,
    }
}
