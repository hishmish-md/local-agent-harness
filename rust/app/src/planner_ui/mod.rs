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

pub unsafe fn agent_profile(owner: HWND, id: Option<&str>) {
    let path = store::default_profile_path();
    let result = (|| -> Result<(), String> {
        let mut st = store::load_or_default(&path)?;
        let old = match id {
            Some(id) => Some(
                st.agents
                    .iter()
                    .find(|a| a.id == id)
                    .ok_or("Profile not found")?,
            ),
            None => None,
        };
        let res = agent_dialog::show_agent_dialog(owner, &st, old);
        if !res.saved {
            return Ok(());
        }
        let key = if let Some(id) = id {
            st.edit_agent(id, &res.name, &res.role)?;
            id.to_owned()
        } else {
            st.create_agent(&res.name, &res.role)?
        };
        st.agents.iter_mut().find(|a| a.id == key).unwrap().icon = res.icon;
        store::save_atomic(&path, &st)?;
        crate::roster::refresh(owner);
        Ok(())
    })();
    if let Err(err) = result {
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
            owner,
            crate::w(&err).as_ptr(),
            crate::w("Agent profile not saved").as_ptr(),
            0,
        );
    }
}

/// Narrow WM_COMMAND hook for Planner dialogs. Returns `true` if handled.
///
/// # Safety
/// Must be called on the Win32 UI thread with a valid owner `HWND`.
pub unsafe fn handle_command(owner: HWND, cmd_id: usize) -> bool {
    let path = store::default_profile_path();
    match cmd_id {
        CMD_ADD_AGENT => {
            agent_profile(owner, None);
            true
        }
        CMD_EDIT_AGENT => {
            if let Ok(st) = store::load_or_default(&path) {
                if let Some(a) = st.agents.last() {
                    agent_profile(owner, Some(&a.id));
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
