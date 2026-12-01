//! Read-only Win32 modal preview dialog for roadmap destinations.

use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

use super::{format_dialog_body, format_dialog_title, RoadmapDestination, ROADMAP_DESTINATIONS};

#[link(name = "user32")]
extern "system" {
    fn EnableWindow(hwnd: HWND, enable: i32) -> i32;
    fn IsWindowEnabled(hwnd: HWND) -> i32;
    fn GetFocus() -> HWND;
    fn SetFocus(hwnd: HWND) -> HWND;
}

pub const ROADMAP_DIALOG_CLASS: &str = "CrewRoadmapPreviewDialogV1";
pub const ID_ROADMAP_BODY: isize = 5351;
pub const ID_ROADMAP_CLOSE: isize = 2;

const ID_OK: isize = 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

unsafe fn ctrl(
    cls: &str,
    text: &str,
    style: u32,
    ex: u32,
    r: [i32; 4],
    parent: HWND,
    id: isize,
) -> HWND {
    let hinst = GetModuleHandleW(null());
    CreateWindowExW(
        ex,
        wide(cls).as_ptr(),
        wide(text).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        r[0],
        r[1],
        r[2],
        r[3],
        parent,
        id as HMENU,
        hinst,
        null(),
    )
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wp & 0xffff) as isize;
            if id == ID_OK || id == ID_ROADMAP_CLOSE {
                DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Creates the 6 read-only roadmap entry buttons in the left rail.
///
/// # Safety
/// Must be called on the Win32 UI thread with a valid parent `HWND`.
pub unsafe fn create_entry_controls(owner: HWND) {
    for (idx, dest) in ROADMAP_DESTINATIONS.iter().enumerate() {
        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        let x = 12 + col * 85;
        let y = 456 + row * 28;
        ctrl(
            "BUTTON",
            ["Observer", "Replay", "Qualify", "Runtime", "Vision", "Rollback"][idx],
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            0,
            [x, y, 80, 24],
            owner,
            dest.cmd_id as isize,
        );
    }
}

/// Opens a read-only modal preview for `dest`, closes on Escape/Enter, and restores focus.
///
/// # Safety
/// Must be called on the Win32 UI thread with a valid owner `HWND` (or null).
pub unsafe fn show_roadmap_dialog(owner: HWND, dest: &RoadmapDestination) -> bool {
    let prev_focus = GetFocus();
    let trigger = if owner.is_null() {
        null_mut()
    } else {
        GetDlgItem(owner, dest.cmd_id as i32)
    };
    let restore_target = if trigger.is_null() {
        prev_focus
    } else {
        trigger
    };

    let hinst = GetModuleHandleW(null());
    let cls = wide(ROADMAP_DIALOG_CLASS);
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(dlg_proc),
        hInstance: hinst,
        lpszClassName: cls.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassW(&wc);

    let title = format_dialog_title(dest);
    let body = format_dialog_body(dest);
    let dlg = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        cls.as_ptr(),
        wide(&title).as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        140,
        110,
        560,
        420,
        owner,
        null_mut(),
        hinst,
        null(),
    );
    if dlg.is_null() {
        return false;
    }

    let edit_style =
        WS_TABSTOP | WS_VSCROLL | ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32;
    ctrl(
        "EDIT",
        &body,
        edit_style,
        WS_EX_CLIENTEDGE,
        [16, 14, 512, 316],
        dlg,
        ID_ROADMAP_BODY,
    );
    let close_btn = ctrl(
        "BUTTON",
        "Close",
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        0,
        [448, 342, 80, 28],
        dlg,
        ID_ROADMAP_CLOSE,
    );
    let disable_owner = !owner.is_null() && IsWindowEnabled(owner) != 0;
    if disable_owner { EnableWindow(owner, 0); }
    SetFocus(close_btn);

    let mut msg: MSG = std::mem::zeroed();
    while IsWindow(dlg) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if IsDialogMessageW(dlg, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    if disable_owner { EnableWindow(owner, 1); }
    if !restore_target.is_null() {
        SetFocus(restore_target);
    }
    true
}
