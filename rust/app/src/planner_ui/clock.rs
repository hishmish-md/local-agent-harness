//! Local ISO calendar day helper for Planner surfaces (no pinned literal date).

use super::state::is_valid_iso_day;

#[repr(C)]
struct SystemTimeWin32 {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(lp_system_time: *mut SystemTimeWin32);
}

/// Returns the current local calendar day in ISO `YYYY-MM-DD` format.
/// Honors `CREW_PLANNER_DAY` when set to a valid ISO date for deterministic cross-day tests.
pub fn current_local_iso_day() -> String {
    if let Ok(raw) = std::env::var("CREW_PLANNER_DAY") {
        let trimmed = raw.trim();
        if is_valid_iso_day(trimmed) {
            return trimmed.to_string();
        }
    }
    system_local_iso_day()
}

/// Reads the OS local calendar day directly via Win32 `GetLocalTime`.
pub fn system_local_iso_day() -> String {
    let mut st = SystemTimeWin32 {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    format!("{:04}-{:02}-{:02}", st.year, st.month, st.day)
}
