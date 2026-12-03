use std::cell::Cell;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem;

#[link(name = "user32")]
extern "system" {
    fn SetFocus(hwnd: HWND) -> HWND;
}

pub const ID_SKILLS_LIST: usize = 505;
pub const ID_CREATOR_NAME: usize = 551;
pub const ID_CREATOR_PURPOSE: usize = 557;
pub const ID_CREATOR_ROLE: usize = 563;
pub const ID_CREATOR_TARGET: usize = 565;
pub const ID_CREATOR_WAIT: usize = 567;
pub const ID_CREATOR_ACTION: usize = 569;
pub const ID_CREATOR_VERIFY: usize = 571;
pub const ID_CREATOR_OUTPUT: usize = 579;
pub const ID_CREATOR_RETURN_BTN: usize = 581;

thread_local! {
    static RETURN_CONTROL_ID: Cell<usize> = const { Cell::new(ID_SKILLS_LIST) };
    static PENDING_RETURN_FOCUS: Cell<bool> = const { Cell::new(false) };
}

/// Pure focus-return tracker for Skills <-> Skill Creator keyboard round-trips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusReturnTracker {
    return_control_id: usize,
    pending_return: bool,
}

impl Default for FocusReturnTracker {
    fn default() -> Self {
        Self {
            return_control_id: ID_SKILLS_LIST,
            pending_return: false,
        }
    }
}

impl FocusReturnTracker {
    pub fn capture(&mut self, control_id: usize) {
        self.return_control_id = if control_id == 0 {
            ID_SKILLS_LIST
        } else {
            control_id
        };
        self.pending_return = false;
    }

    pub fn request_return(&mut self) {
        self.pending_return = true;
    }

    pub fn take_pending_target(&mut self) -> Option<usize> {
        if self.pending_return {
            self.pending_return = false;
            Some(self.return_control_id)
        } else {
            None
        }
    }

    pub fn target_id(&self) -> usize {
        self.return_control_id
    }
}

pub fn capture_return_control(control_id: usize) {
    let target = if control_id == 0 {
        ID_SKILLS_LIST
    } else {
        control_id
    };
    RETURN_CONTROL_ID.with(|c| c.set(target));
    PENDING_RETURN_FOCUS.with(|p| p.set(false));
}

pub fn mark_return_to_skills() {
    PENDING_RETURN_FOCUS.with(|p| p.set(true));
}

pub fn take_pending_return_control() -> Option<usize> {
    PENDING_RETURN_FOCUS.with(|p| {
        if p.replace(false) {
            Some(RETURN_CONTROL_ID.with(Cell::get))
        } else {
            None
        }
    })
}

/// Clamped keyboard selection step for Skills library listbox entries.
pub fn step_selection(current: usize, count: usize, delta: isize) -> usize {
    if count == 0 {
        return 0;
    }
    let max_idx = (count - 1) as isize;
    ((current as isize) + delta).clamp(0, max_idx) as usize
}

/// Maps the first canonical validation error to the corresponding editable control ID.
pub fn first_invalid_control_id(errors: &[String]) -> Option<usize> {
    let first = errors.first()?.to_lowercase();
    if first.contains("name") && !first.contains("targetname") && !first.contains("target name") {
        Some(ID_CREATOR_NAME)
    } else if first.contains("purpose") {
        Some(ID_CREATOR_PURPOSE)
    } else if first.contains("targetrole") || first.contains("target role") {
        Some(ID_CREATOR_ROLE)
    } else if first.contains("targetname") || first.contains("target name") {
        Some(ID_CREATOR_TARGET)
    } else if first.contains("boundedwaitms") || first.contains("wait") {
        Some(ID_CREATOR_WAIT)
    } else if first.contains("action") {
        Some(ID_CREATOR_ACTION)
    } else if first.contains("verification") {
        Some(ID_CREATOR_VERIFY)
    } else {
        Some(ID_CREATOR_OUTPUT)
    }
}

/// Moves Win32 keyboard focus to `id` inside `hwnd` when the control exists.
pub unsafe fn focus_control(hwnd: HWND, id: usize) -> bool {
    if hwnd.is_null() {
        return false;
    }
    let child = GetDlgItem(hwnd, id as i32);
    if child.is_null() {
        return false;
    }
    SetFocus(child);
    true
}
