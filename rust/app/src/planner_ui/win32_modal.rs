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

thread_local! {static PICK:std::cell::Cell<u8>=const{std::cell::Cell::new(0)};static RESERVED:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};}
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
    pub icon: u8,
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
    let r = r.map(|v| crate::dpi::scale_for(p, v));
    let child = CreateWindowExW(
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
    );
    SendMessageW(
        child,
        WM_SETFONT,
        crate::roadmap_ui::interior::font(p, false) as _,
        0,
    );
    child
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
    if msg == WM_DRAWITEM && crate::roster::draw_icon_button(lp, PICK.get()) {
        return 1;
    }
    if let Some(result) = crate::roadmap_ui::interior::paint(hwnd, msg, wp, lp) {
        return result;
    }
    match msg {
        WM_COMMAND => {
            let id = (wp & 0xffff) as isize;
            if (5110..5118).contains(&id)
                && lp != 0
                && lp as HWND == GetDlgItem(hwnd, id as i32)
                && wp >> 16 == 0
            {
                PICK.set((id - 5110) as u8);
                for i in 0..8 {
                    let h = GetDlgItem(hwnd, 5110 + i);
                    SetWindowTextW(
                        h,
                        wide(&format!(
                            "Icon {}{}",
                            i + 1,
                            if i == PICK.get() as i32 {
                                ", selected"
                            } else {
                                ""
                            }
                        ))
                        .as_ptr(),
                    );
                    windows_sys::Win32::Graphics::Gdi::InvalidateRect(h, null(), 1);
                }
                return 0;
            }
            if id == ID_SAVE || id == ID_CANCEL {
                let v1 = read_text(hwnd, ID_F1 as i32);
                let v2 = read_text(hwnd, ID_F2 as i32);
                if id == ID_SAVE
                    && !GetDlgItem(hwnd, 5110).is_null()
                    && (v1.trim().is_empty()
                        || v2.trim().is_empty()
                        || RESERVED
                            .with(|names| names.borrow().contains(&v1.trim().to_lowercase())))
                {
                    SetWindowTextW(
                        GetDlgItem(hwnd, 5120),
                        wide("Use a unique name and a nonempty role.").as_ptr(),
                    );
                    SetFocus(GetDlgItem(hwnd, ID_F1 as _));
                    return 0;
                }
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
    run_dialog(owner, spec, None)
}
pub unsafe fn run_dialog(
    owner: HWND,
    spec: &TwoFieldSpec<'_>,
    agent: Option<(u8, Vec<String>)>,
) -> TwoFieldOut {
    let picker = agent.is_some();
    if let Some((icon, names)) = agent {
        PICK.set(icon);
        RESERVED.with(|s| s.replace(names));
    }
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
    let [x, y, width, height] =
        crate::roadmap_ui::interior::bounds(owner, 392, if picker { 324 } else { 216 });
    let dlg = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        cls.as_ptr(),
        wide(spec.title).as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        x,
        y,
        width,
        height,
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
            icon: 0,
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
    if picker {
        SendMessageW(f1, 0x00c5, 40, 0);
        SendMessageW(GetDlgItem(dlg, ID_F2 as _), 0x00c5, 120, 0);
        ctrl(
            "STATIC",
            "Choose a bot icon",
            0,
            0,
            [16, 122, 340, 22],
            dlg,
            0,
        );
        for i in 0..8 {
            ctrl(
                "BUTTON",
                &format!(
                    "Icon {}{}",
                    i + 1,
                    if i == PICK.get() as i32 {
                        ", selected"
                    } else {
                        ""
                    }
                ),
                WS_TABSTOP | BS_OWNERDRAW as u32,
                0,
                [16 + i * 43, 148, 40, 40],
                dlg,
                (5110 + i) as _,
            );
        }
        ctrl("STATIC", "", 0, 0, [16, 194, 352, 28], dlg, 5120);
    }
    ctrl(
        "BUTTON",
        if picker && spec.init1.is_empty() {
            "Create agent"
        } else {
            "Save"
        },
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        0,
        [156, if picker { 235 } else { 132 }, 108, 28],
        dlg,
        ID_SAVE,
    );
    ctrl(
        "BUTTON",
        "Cancel",
        WS_TABSTOP | BS_PUSHBUTTON as u32,
        0,
        [276, if picker { 235 } else { 132 }, 80, 28],
        dlg,
        ID_CANCEL,
    );
    SetFocus(f1);
    let mut msg: MSG = std::mem::zeroed();
    while IsWindow(dlg) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        // Owner-drawn icon buttons are not recognized as default pushbuttons by
        // IsDialogMessage. Enter chooses the focused icon; it must not save.
        if picker && msg.message == WM_KEYDOWN && msg.wParam == 13
            && msg.hwnd == GetFocus() && GetParent(msg.hwnd) == dlg
            && (5110..5118).contains(&GetDlgCtrlID(msg.hwnd)) {
            if msg.lParam & (1 << 30) == 0 { SendMessageW(msg.hwnd, BM_CLICK, 0, 0); }
            continue;
        }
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
        icon: PICK.get(),
    }
}
