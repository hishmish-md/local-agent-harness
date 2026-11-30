//! Let dialog navigation exit a view's multiline edits with Tab.
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::WindowsAndMessaging::{DLGC_WANTALLKEYS, DLGC_WANTTAB, WM_GETDLGCODE},
};

type Subclass = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT;

#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: HWND, proc: Option<Subclass>, id: usize, data: usize) -> i32;
    fn DefSubclassProc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
}

unsafe extern "system" fn dialog_code(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let flags = DefSubclassProc(hwnd, msg, wp, lp);
    if msg == WM_GETDLGCODE && wp == 9 {
        flags & !(DLGC_WANTALLKEYS | DLGC_WANTTAB) as LRESULT
    } else {
        flags
    }
}

pub(in crate::views) unsafe fn install(hwnd: HWND) {
    if !hwnd.is_null() {
        SetWindowSubclass(hwnd, Some(dialog_code), 1, 0);
    }
}
