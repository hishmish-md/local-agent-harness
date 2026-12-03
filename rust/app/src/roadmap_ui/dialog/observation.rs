//! A synchronous, payload-free fixture pulse is the only event source. There is
//! no subscription to the OS, action dispatcher, buffer, or persistent audit.
use super::{ctrl, wide};
use std::cell::Cell;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

const STATUS: i32 = 5360;
const GRANT: usize = 5361;
const REFUSE: usize = 5362;
const REVOKE: usize = 5363;
const PULSE: usize = 5364;

#[derive(Default, Clone, Copy)]
enum Consent {
    #[default]
    Off,
    On,
    Refused,
    Revoked,
}
#[derive(Default, Clone, Copy)]
struct Session {
    consent: Consent,
    count: u64,
}
impl Session {
    fn label(self) -> String {
        let state = match self.consent {
            Consent::Off => "OFF",
            Consent::On => "ON",
            Consent::Refused => "REFUSED",
            Consent::Revoked => "REVOKED",
        };
        format!(
            "View-only: {state} | Synthetic guest events observed: {}",
            self.count
        )
    }
}
// The roadmap owner permits one modal at a time. Scope state to its HWND and
// discard it at destruction (including Close/Escape while active).
thread_local! { static ACTIVE: Cell<Option<(HWND, Session)>> = const { Cell::new(None) }; }

pub(super) fn closed(hwnd: HWND) {
    if ACTIVE.get().is_some_and(|(owner, _)| owner == hwnd) {
        ACTIVE.set(None);
    }
}

pub(super) unsafe fn command(hwnd: HWND, wp: usize, lp: isize) -> bool {
    let Some((owner, mut s)) = ACTIVE.get() else {
        return false;
    };
    if owner != hwnd
        || !(GRANT..=PULSE).contains(&wp)
        || lp == 0
        || GetDlgItem(hwnd, wp as i32) as isize != lp
    {
        return false;
    }
    match wp {
        GRANT => s.consent = Consent::On,
        REFUSE => s.consent = Consent::Refused,
        REVOKE => s.consent = Consent::Revoked,
        PULSE if matches!(s.consent, Consent::On) => s.count = s.count.saturating_add(1),
        _ => return true,
    }
    // Revoke takes effect before any further UI notification can run.
    ACTIVE.set(Some((hwnd, s)));
    if SetWindowTextW(GetDlgItem(hwnd, STATUS), wide(&s.label()).as_ptr()) == 0 {
        closed(hwnd);
        DestroyWindow(hwnd);
    }
    true
}

/// Carve out two rows below the roadmap copy. Fail closed if any required
/// control cannot be created or the available area is too small.
pub(super) unsafe fn create(
    hwnd: HWND,
    r: &mut [i32; 4],
    dpi: u32,
    font: *mut core::ffi::c_void,
) -> bool {
    let px = |n| crate::dpi::scale(n, dpi);
    if r[2] < px(440) || r[3] < px(108) {
        return false;
    }
    r[3] -= px(68);
    let s = Session::default();
    let y = r[1] + r[3] + px(4);
    let status = ctrl(
        "STATIC",
        &s.label(),
        0,
        0,
        [r[0], y, r[2], px(25)],
        hwnd,
        STATUS as isize,
    );
    if status.is_null() {
        return false;
    }
    SendMessageW(status, WM_SETFONT, font as usize, 0);
    let gap = px(4);
    let width = (r[2] - 3 * gap) / 4;
    for (i, (id, label)) in [
        (GRANT, "Allow view only"),
        (REFUSE, "Refuse"),
        (REVOKE, "Revoke now"),
        (PULSE, "Emit guest pulse"),
    ]
    .into_iter()
    .enumerate()
    {
        let h = ctrl(
            "BUTTON",
            label,
            WS_TABSTOP,
            0,
            [r[0] + (width + gap) * i as i32, y + px(27), width, px(30)],
            hwnd,
            id as isize,
        );
        if h.is_null() {
            return false;
        }
        SendMessageW(h, WM_SETFONT, font as usize, 0);
    }
    ACTIVE.set(Some((hwnd, s)));
    true
}

pub(super) fn is_button(id: i32) -> bool {
    (GRANT..=PULSE).contains(&(id as usize))
}
