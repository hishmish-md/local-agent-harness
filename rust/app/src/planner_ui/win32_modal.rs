//! Shared keyboard-accessible Win32 two-field modal dialog with focus return.

use std::cell::RefCell;
use std::ptr::{null, null_mut};

thread_local! {
    static MODAL_OUT: RefCell<(isize, String, String)> = const { RefCell::new((0, String::new(), String::new())) };
}
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

#[link(name = "user32")]
extern "system" {
    fn EnableWindow(hwnd: HWND, enable: i32) -> i32;
    fn IsWindowEnabled(hwnd: HWND) -> i32;
    fn GetFocus() -> HWND;
    fn SetFocus(hwnd: HWND) -> HWND;
}

const ID_F1: isize = 5101;
const ID_F2: isize = 5102;
const ID_SAVE: isize = 1;
const ID_CANCEL: isize = 2;

pub struct TwoFieldSpec<'a> {
    pub class_name: &'a str,
    pub title: &'a str,
    pub label1: &'a str,
    pub init1: &'a str,
    pub label2: &'a str,
    pub init2: &'a str,
}

pub struct TwoFieldOut {
    pub saved: bool,
    pub val1: String,
    pub val2: String,
    pub focus_restored: bool,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

unsafe fn ctrl(
    cls: &str,
    text: &str,
    style: u32,
    ex: u32,
    r: [i32; 4],
    p: HWND,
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
        p,
        id as HMENU,
        hinst,
        null(),
    )
}

unsafe fn read_text(dlg: HWND, id: i32) -> String {
    let h = GetDlgItem(dlg, id);
    if h.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wp & 0xffff) as isize;
            if id == ID_SAVE || id == ID_CANCEL {
                let v1 = read_text(hwnd, ID_F1 as i32);
                let v2 = read_text(hwnd, ID_F2 as i32);
                MODAL_OUT.with(|c| *c.borrow_mut() = (id, v1, v2));
                DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_CLOSE => {
            MODAL_OUT.with(|c| *c.borrow_mut() = (ID_CANCEL, String::new(), String::new()));
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// # Safety
/// Must be called on the Win32 UI thread with a valid owner `HWND` (or null).
pub unsafe fn run_two_field_dialog(owner: HWND, spec: &TwoFieldSpec<'_>) -> TwoFieldOut {
    let prev_focus = GetFocus();
    let hinst = GetModuleHandleW(null());
    let cls = wide(spec.class_name);
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(dlg_proc),
        hInstance: hinst,
        lpszClassName: cls.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassW(&wc);
    let dlg = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        cls.as_ptr(),
        wide(spec.title).as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        170,
        170,
        380,
        210,
        owner,
        null_mut(),
        hinst,
        null(),
    );
    if dlg.is_null() {
        return TwoFieldOut {
            saved: false,
            val1: spec.init1.into(),
            val2: spec.init2.into(),
            focus_restored: false,
        };
    }
    let disable_owner = !owner.is_null() && IsWindowEnabled(owner) != 0;
    if disable_owner {
        EnableWindow(owner, 0);
    }
    let ed = WS_TABSTOP | ES_AUTOHSCROLL as u32;
    ctrl("STATIC", spec.label1, 0, 0, [16, 14, 340, 20], dlg, 0);
    let f1 = ctrl(
        "EDIT",
        spec.init1,
        ed,
        WS_EX_CLIENTEDGE,
        [16, 36, 340, 24],
        dlg,
        ID_F1,
    );
    ctrl("STATIC", spec.label2, 0, 0, [16, 70, 340, 20], dlg, 0);
    ctrl(
        "EDIT",
        spec.init2,
        ed,
        WS_EX_CLIENTEDGE,
        [16, 92, 340, 24],
        dlg,
        ID_F2,
    );
    ctrl(
        "BUTTON",
        "Save",
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        0,
        [188, 132, 76, 28],
        dlg,
        ID_SAVE,
    );
    ctrl(
        "BUTTON",
        "Cancel",
        WS_TABSTOP | BS_PUSHBUTTON as u32,
        0,
        [276, 132, 80, 28],
        dlg,
        ID_CANCEL,
    );
    SetFocus(f1);
    let mut msg: MSG = std::mem::zeroed();
    while IsWindow(dlg) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if IsDialogMessageW(dlg, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let (code, val1, val2) = MODAL_OUT.with(|c| c.borrow().clone());
    if disable_owner {
        EnableWindow(owner, 1);
    }
    let focus_restored = prev_focus.is_null() || !SetFocus(prev_focus).is_null();
    TwoFieldOut {
        saved: code == ID_SAVE,
        val1,
        val2,
        focus_restored,
    }
}
