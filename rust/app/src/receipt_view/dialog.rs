use super::{View, SAMPLE_BUTTON, SAVED_BUTTON};
use crate::{views::to_crlf, w};
use std::{cell::Cell, ptr::null};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT, WPARAM},
    Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

const EVIDENCE: i32 = 1010;

#[link(name = "user32")]
extern "system" {
    fn EnableWindow(hwnd: HWND, enable: i32) -> i32;
    fn IsWindowEnabled(hwnd: HWND) -> i32;
    fn GetFocus() -> HWND;
    fn SetFocus(hwnd: HWND) -> HWND;
    fn SetActiveWindow(hwnd: HWND) -> HWND;
}

#[derive(Clone, Copy)]
struct Open {
    dialog: HWND,
    owner: HWND,
    opener: HWND,
}

thread_local! { static OPEN: Cell<Option<Open>> = const { Cell::new(None) }; }

// Standard dialog templates are DWORD-aligned; the three WORDs are absent
// menu, default window class, and empty caption. Controls are created natively.
#[repr(C, align(4))]
struct Template {
    header: DLGTEMPLATE,
    tail: [u16; 3],
}

pub(super) unsafe fn show(owner: HWND, button: usize, view: &View) {
    if let Some(open) = OPEN.get() {
        SetActiveWindow(open.dialog);
        return;
    }
    let opener = GetDlgItem(owner, button as i32);
    if opener.is_null() || IsWindowVisible(opener) == 0 || IsWindowEnabled(opener) == 0 {
        return;
    }
    let simple = Template {
        header: DLGTEMPLATE {
            style: WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME as u32 | DS_CENTER as u32,
            dwExtendedStyle: 0,
            cdit: 0,
            x: 0,
            y: 0,
            cx: 312,
            cy: 176,
        },
        tail: [0; 3],
    };
    // WM_INITDIALOG reads the borrowed model synchronously. No pointer is retained.
    let dialog = CreateDialogIndirectParamW(
        GetModuleHandleW(null()),
        &simple.header,
        owner,
        Some(proc),
        view as *const View as LPARAM,
    );
    if dialog.is_null() {
        return;
    }
    let close = GetDlgItem(dialog, IDOK);
    if close.is_null() || GetDlgItem(dialog, EVIDENCE).is_null() {
        DestroyWindow(dialog);
        return;
    }
    OPEN.set(Some(Open {
        dialog,
        owner,
        opener,
    }));
    EnableWindow(owner, 0);
    ShowWindow(dialog, SW_SHOW);
    SetActiveWindow(dialog);
    SetFocus(close);
}

pub(crate) unsafe fn filter(msg: &MSG) -> bool {
    OPEN.get().is_some_and(|open| {
        (msg.hwnd == open.dialog || IsChild(open.dialog, msg.hwnd) != 0)
            && IsDialogMessageW(open.dialog, msg) != 0
    })
}

pub(crate) unsafe fn activate_opener(owner: HWND, msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN
        || msg.wParam != 13
        || OPEN.get().is_some()
        || msg.hwnd.is_null()
        || GetFocus() != msg.hwnd
        || GetParent(msg.hwnd) != owner
    {
        return false;
    }
    let id = GetDlgCtrlID(msg.hwnd) as usize;
    if !matches!(id, SAMPLE_BUTTON | SAVED_BUTTON)
        || IsWindowVisible(msg.hwnd) == 0
        || IsWindowEnabled(msg.hwnd) == 0
    {
        return false;
    }
    if msg.lParam & (1 << 30) == 0 {
        SendMessageW(msg.hwnd, BM_CLICK, 0, 0);
    }
    true
}

unsafe fn control(
    hwnd: HWND,
    class: &str,
    text: &str,
    id: i32,
    style: u32,
    bounds: (i32, i32, i32, i32),
) -> HWND {
    let (x, y, width, height) = bounds;
    let child = CreateWindowExW(
        0,
        w(class).as_ptr(),
        w(text).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        x,
        y,
        width,
        height,
        hwnd,
        id as usize as _,
        GetModuleHandleW(null()),
        null(),
    );
    if !child.is_null() {
        SendMessageW(
            child,
            WM_SETFONT,
            GetStockObject(DEFAULT_GUI_FONT) as WPARAM,
            0,
        );
    }
    child
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => {
            let view = &*(lp as *const View);
            SetWindowTextW(hwnd, w(view.title).as_ptr());
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client);
            let width = client.right;
            let height = client.bottom;
            control(
                hwnd,
                "STATIC",
                view.title,
                1009,
                0,
                (16, 12, width - 32, 20),
            );
            let evidence = control(
                hwnd,
                "EDIT",
                &to_crlf(&view.body),
                EVIDENCE,
                WS_TABSTOP | WS_BORDER | WS_VSCROLL | ES_MULTILINE as u32 | ES_READONLY as u32,
                (16, 38, width - 32, height - 92),
            );
            if !evidence.is_null() {
                SendMessageW(evidence, 0x00B1, 0, 0); // EM_SETSEL: start at first line.
            }
            control(
                hwnd,
                "BUTTON",
                "Close",
                IDOK,
                WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
                (width - 110, height - 40, 94, 26),
            );
            SendMessageW(hwnd, DM_SETDEFID, IDOK as WPARAM, 0);
            1
        }
        WM_COMMAND if matches!((wp & 0xffff) as i32, IDOK | IDCANCEL) => {
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
            1
        }
        WM_CLOSE => {
            if let Some(open) = OPEN.get().filter(|open| open.dialog == hwnd) {
                OPEN.set(None);
                EnableWindow(open.owner, 1);
                DestroyWindow(hwnd);
                if IsWindow(open.opener) != 0
                    && IsWindowVisible(open.opener) != 0
                    && IsWindowEnabled(open.opener) != 0
                {
                    SetActiveWindow(open.owner);
                    SetFocus(open.opener);
                }
            } else {
                DestroyWindow(hwnd);
            }
            1
        }
        WM_NCDESTROY => {
            if OPEN.get().is_some_and(|open| open.dialog == hwnd) {
                OPEN.set(None);
            }
            0
        }
        _ => 0,
    }
}
