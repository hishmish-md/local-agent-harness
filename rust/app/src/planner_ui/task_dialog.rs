//! Keyboard-accessible Win32 Today's Tasks dialog/surface with focus return.

use super::state::{format_display_day, PlannerState, PlannerTask};
use super::win32_modal::{run_two_field_dialog, TwoFieldSpec};
use windows_sys::Win32::Foundation::HWND;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDialogResult {
    pub saved: bool,
    pub title: String,
    pub task_day: String,
    pub focus_restored: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodayTasksCapture {
    pub surface_title: &'static str,
    pub locale: String,
    pub rows: Vec<String>,
    pub tab_order: [&'static str; 4],
}

/// Captures comparable Today's Tasks surface lines (distinct ISO task_day vs locale display).
pub fn capture_today_tasks(state: &PlannerState, locale: &str) -> TodayTasksCapture {
    let rows = state
        .tasks
        .iter()
        .map(|t| {
            let disp = format_display_day(&t.task_day, locale);
            let status = if t.completed { "Done" } else { "Open" };
            let assignee = t.assigned_agent_id.as_deref().unwrap_or("Unassigned");
            let mode = if t.override_explicit {
                "override"
            } else {
                "default"
            };
            format!(
                "{} | {} | day={} ({}) | assigned={} [{}] | {}",
                t.id, t.title, t.task_day, disp, assignee, mode, status
            )
        })
        .collect();
    TodayTasksCapture {
        surface_title: "Today's tasks",
        locale: locale.to_string(),
        rows,
        tab_order: ["title_edit", "day_edit", "save_button", "cancel_button"],
    }
}

/// Opens the modal Win32 Add/Edit Task dialog and restores caller focus on exit.
///
/// # Safety
/// Must be called on the Win32 UI thread with a valid owner `HWND` (or null).
pub unsafe fn show_task_dialog(
    owner: HWND,
    existing: Option<&PlannerTask>,
    default_day: &str,
) -> TaskDialogResult {
    let (dlg_title, init_title, init_day) = match existing {
        Some(t) => ("Edit task", t.title.clone(), t.task_day.clone()),
        None => (
            "Today's tasks — New task",
            String::new(),
            default_day.to_string(),
        ),
    };
    let out = run_two_field_dialog(
        owner,
        &TwoFieldSpec {
            class_name: "CrewPlannerTaskDlg",
            title: dlg_title,
            label1: "Task title",
            init1: &init_title,
            label2: "Task day (ISO YYYY-MM-DD)",
            init2: &init_day,
        },
    );
    TaskDialogResult {
        saved: out.saved,
        title: out.val1,
        task_day: out.val2,
        focus_restored: out.focus_restored,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignDialogResult {
    pub saved: bool,
    pub task_id: String,
    pub agent_id: String,
    pub focus_restored: bool,
}

/// Opens the modal Win32 Assign/Reassign Task dialog (blank agent_id unassigns) and restores focus.
///
/// # Safety
/// Must be called on the Win32 UI thread with a valid owner `HWND` (or null).
pub unsafe fn show_assign_dialog(owner: HWND, task: &PlannerTask) -> AssignDialogResult {
    let current = task.assigned_agent_id.as_deref().unwrap_or("");
    let out = run_two_field_dialog(
        owner,
        &TwoFieldSpec {
            class_name: "CrewPlannerAssignDlg",
            title: "Assign / Reassign task",
            label1: "Task ID",
            init1: &task.id,
            label2: "Assignee agent ID (blank = unassign)",
            init2: current,
        },
    );
    AssignDialogResult {
        saved: out.saved,
        task_id: out.val1,
        agent_id: out.val2,
        focus_restored: out.focus_restored,
    }
}
