//! Native Win32 Planner surfaces: Add agent and Today's tasks (NEON-B23-PLANNER-SCREEN-08).
//!
//! Owns `planner_ui/` only; does not replace Home, Crew, or common chrome, and never triggers
//! model calls or live dispatch.

#[allow(dead_code)]
pub mod agent_dialog;
#[allow(dead_code)]
pub mod clock;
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
pub const CMD_EDIT_AGENT: usize = 5101;
pub const CMD_TODAY_TASKS: usize = 5200;
pub const CMD_EDIT_TASK: usize = 5201;
pub const CMD_ASSIGN_TASK: usize = 5202;
pub const CMD_TOGGLE_TASK_DONE: usize = 5203;

/// Narrow WM_COMMAND hook for Planner dialogs. Returns `true` if handled.
///
/// # Safety
/// Must be called on the Win32 UI thread with a valid owner `HWND`.
pub unsafe fn handle_command(owner: HWND, cmd_id: usize) -> bool {
    let path = store::default_profile_path();
    match cmd_id {
        CMD_ADD_AGENT => {
            if let Ok(mut st) = store::load_or_default(&path) {
                let res = agent_dialog::show_agent_dialog(owner, None);
                if res.saved && st.create_agent(&res.name, &res.role).is_ok() {
                    let _ = store::save_atomic(&path, &st);
                }
            }
            true
        }
        CMD_EDIT_AGENT => {
            if let Ok(mut st) = store::load_or_default(&path) {
                if let Some(existing) = st.agents.last().cloned() {
                    let res = agent_dialog::show_agent_dialog(owner, Some(&existing));
                    if res.saved && st.edit_agent(&existing.id, &res.name, &res.role).is_ok() {
                        let _ = store::save_atomic(&path, &st);
                    }
                }
            }
            true
        }
        CMD_TODAY_TASKS => {
            if let Ok(mut st) = store::load_or_default(&path) {
                let today = clock::current_local_iso_day();
                let res = task_dialog::show_task_dialog(owner, None, &today);
                if res.saved {
                    if let Ok(tid) = st.create_task(&res.title, &res.task_day) {
                        let _ = st.suggest_assignment(&tid);
                        let _ = store::save_atomic(&path, &st);
                    }
                }
            }
            true
        }
        CMD_EDIT_TASK => {
            if let Ok(mut st) = store::load_or_default(&path) {
                if let Some(existing) = st.tasks.last().cloned() {
                    let today = clock::current_local_iso_day();
                    let res = task_dialog::show_task_dialog(owner, Some(&existing), &today);
                    if res.saved
                        && st
                            .edit_task(&existing.id, &res.title, &res.task_day)
                            .is_ok()
                    {
                        let _ = store::save_atomic(&path, &st);
                    }
                }
            }
            true
        }
        CMD_ASSIGN_TASK => {
            if let Ok(mut st) = store::load_or_default(&path) {
                if let Some(existing) = st.tasks.last().cloned() {
                    let res = task_dialog::show_assign_dialog(owner, &existing);
                    if res.saved {
                        let tid = res.task_id.trim();
                        let aid = res.agent_id.trim();
                        let ok = if aid.is_empty() {
                            st.unassign_task(tid).is_ok()
                        } else {
                            st.override_assignment(tid, aid).is_ok()
                        };
                        if ok {
                            let _ = store::save_atomic(&path, &st);
                        }
                    }
                }
            }
            true
        }
        CMD_TOGGLE_TASK_DONE => {
            if let Ok(mut st) = store::load_or_default(&path) {
                if let Some(existing) = st.tasks.last().cloned() {
                    if st.set_completed(&existing.id, !existing.completed).is_ok() {
                        let _ = store::save_atomic(&path, &st);
                    }
                }
            }
            true
        }
        _ => false,
    }
}
