//! Independent in-process synthetic controls; no desktop capture or input injection.
mod session;
mod store;
use crate::w;
use session::{Session, Step};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*,
};
thread_local! {static HANDLE:Cell<HWND>=const{Cell::new(null_mut())};static SESSION:RefCell<Session>=RefCell::default();}
/// Give Tab to the modeless form before the main workbench's Tab handler.
/// Never translate Enter, Space or any command: consent remains explicit.
pub(crate) unsafe fn tab_within_fixture(msg: &MSG) -> bool {
    let owner = HANDLE.get();
    if owner.is_null() || msg.message != WM_KEYDOWN || msg.wParam != 9
        || (msg.hwnd != owner && IsChild(owner, msg.hwnd) == 0) {
        return false;
    }
    let previous = GetDlgCtrlID(msg.hwnd);
    let next = GetNextDlgTabItem(owner, if msg.hwnd == owner { null_mut() } else { msg.hwnd },
        i32::from(crate::roadmap_ui::shift_pressed()));
    if !next.is_null() && GetDlgCtrlID(next) != previous {
        SendMessageW(owner, WM_CHANGEUISTATE, (1 << 16) | 2, 0); // reveal focus
        set_fixture_focus(next);
    }
    true
}
#[link(name = "user32")]
extern "system" { #[link_name = "SetFocus"] fn set_fixture_focus(hwnd: HWND) -> HWND; }
unsafe fn ctrl(
    h: HWND,
    class: &str,
    label: &str,
    id: usize,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    style: u32,
) {
    let px = |v| crate::dpi::scale_for(h,v);
    let child = CreateWindowExW(
        0,
        w(class).as_ptr(),
        w(label).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        px(x),px(y),px(width),px(height),
        h,
        id as _,
        GetModuleHandleW(null()),
        null(),
    );
    SendMessageW(child, WM_SETFONT, crate::roadmap_ui::interior::font(h, id == 304) as _, 0);
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(result) = crate::roadmap_ui::interior::paint(h, msg, wp, lp) {
        return result;
    }
    match msg {
        WM_CREATE => {
            ctrl(h,"STATIC","Record and replay",304,16,12,566,26,0);
            ctrl(h,"STATIC","Practice only in this synthetic form. Record button selections for up to 60 seconds; field values are never read. Stop saves to this Windows account.",301,16,44,566,44,0);

            for (n, (id, label)) in [
                (200, "Consent: record 60s"),
                (201, "Refuse / revoke"),
                (202, "Select Alpha"),
                (204, "Pause"),
                (205, "Resume"),
                (207, "Stop and save"),
                (212, "Open saved skill"),
                (208, "Change first selector"),
                (206, "Toggle first wait"),
                (209, "Dry-run"),
                (210, "Approve once (60s)"),
                (211, "Replay fixture"),
            ]
            .iter()
            .enumerate()
            {
                ctrl(
                    h,
                    "BUTTON",
                    label,
                    *id,
                    16 + ((n % 3) * 192) as i32,
                    96 + ((n / 3) * 40) as i32,
                    187,
                    34,
                    WS_TABSTOP,
                );
            }
            ctrl(
                h,
                "STATIC",
                "Synthetic password (excluded):",
                302,
                12,
                266,
                240,
                25,
                0,
            );
            ctrl(
                h,
                "EDIT",
                "",
                303,
                248,
                264,
                300,
                28,
                WS_BORDER | WS_TABSTOP | ES_PASSWORD as u32,
            );
            ctrl(
                h,
                "STATIC",
                "Idle. Nothing recorded or authorized.",
                300,
                12,
                308,
                562,
                64,
                0,
            );
            ctrl(h, "BUTTON", "Open synthetic view-only fixture", 213, 16, 372, 350, 32, WS_TABSTOP);
            ctrl(h, "BUTTON", "Roll back last edit", 214, 376, 372, 210, 32, WS_TABSTOP);
            0
        }
        WM_COMMAND => {
            let id = wp & 0xffff;
            let notification = wp >> 16;
            if id == 213 && notification == BN_CLICKED as usize && lp != 0 && lp == GetDlgItem(h, 213) as isize {
                crate::roadmap_ui::dialog::show_observation_fixture(h);
                return 0;
            }
            let cmd = if id == 303 && notification == EN_CHANGE as usize {
                203
            } else if notification == BN_CLICKED as usize && ((200..=212).contains(&id) || id == 214)
                && lp != 0 && lp == GetDlgItem(h, id as _) as isize {
                id
            } else {
                return 0;
            };
            let status = SESSION.with(|s| s.borrow_mut().command(cmd, Instant::now()));
            SetWindowTextW(GetDlgItem(h, 300), w(&status).as_ptr());
            0
        }
        WM_DESTROY => {
            HANDLE.set(null_mut());
            SESSION.with(|s| *s.borrow_mut() = Session::default());
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
pub(super) unsafe fn open(parent: HWND) {
    if !HANDLE.get().is_null() {
        SetForegroundWindow(HANDLE.get());
        return;
    }
    let class = w("CrewFixtureReplay");
    let inst = GetModuleHandleW(null());
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: inst,
        lpszClassName: class.as_ptr(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: 6usize as _,
        ..Default::default()
    });
    let [x,y,width,height] = crate::roadmap_ui::interior::bounds(parent,620,456);
    let h = CreateWindowExW(
        0,
        class.as_ptr(),
        w("Declarative skill replay | Synthetic fixture").as_ptr(),
        WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        x,y,width,height,
        parent,
        null_mut(),
        inst,
        null(),
    );
    HANDLE.set(h);
}
