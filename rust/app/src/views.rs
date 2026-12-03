#![allow(non_snake_case, dead_code)]

pub mod crew_run_panel;
pub mod data;
pub mod home;
pub mod isolation;
pub mod isolation_cards;
pub mod models;
pub mod observer_consent;
pub mod portable;
pub mod qualification_ui;
pub mod readiness;
pub mod readiness_document;
pub mod record_replay;
pub mod seat_settings;
pub mod settings;
pub mod skill_creator;
pub mod skills;
pub mod skills_document;
pub mod state;
pub mod timed_demo;

use state::{load_prefs_into_state, STATE};
use std::{cell::RefCell, ptr::null};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::{GetStockObject, InvalidateRect, DEFAULT_GUI_FONT},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

// Standard Win32 control styles and messages (avoiding extra windows-sys feature flags).
pub const BS_AUTOCHECKBOX: u32 = 0x0003;
pub const BM_GETCHECK: u32 = 0x00F0;
pub const BM_SETCHECK: u32 = 0x00F1;
pub const BST_CHECKED: usize = 1;
pub const BST_UNCHECKED: usize = 0;

pub const ES_MULTILINE: u32 = 0x0004;
pub const ES_AUTOVSCROLL: u32 = 0x0040;
pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const ES_READONLY: u32 = 0x0800;

pub const CBS_DROPDOWNLIST: u32 = 0x0003;
pub const CB_ADDSTRING: u32 = 0x0143;
pub const CB_GETCURSEL: u32 = 0x0147;
pub const CB_SETCURSEL: u32 = 0x014E;
pub const CB_RESETCONTENT: u32 = 0x014B;

pub const LBS_NOTIFY: u32 = 0x0001;
pub const LB_ADDSTRING: u32 = 0x0180;
pub const LB_RESETCONTENT: u32 = 0x0184;
pub const LB_GETCURSEL: u32 = 0x0188;
pub const LB_SETCURSEL: u32 = 0x0186;

thread_local! {
    static OWNED: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
}

pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn to_crlf(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    let mut prev_cr = false;
    for ch in s.chars() {
        if ch == '\n' && !prev_cr {
            out.push_str("\r\n");
        } else {
            out.push(ch);
        }
        prev_cr = ch == '\r';
    }
    out
}

pub unsafe fn destroy_owned() {
    OWNED.with(|list| {
        let mut items = list.borrow_mut();
        for h in items.drain(..) {
            if !h.is_null() {
                DestroyWindow(h);
            }
        }
    });
}

#[expect(
    clippy::too_many_arguments,
    reason = "Thin Win32 wrapper keeps control geometry explicit"
)]
pub unsafe fn create_ctrl(
    parent: HWND,
    class: &str,
    text: &str,
    style: u32,
    ex_style: u32,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
    id: usize,
) -> HWND {
    debug_assert!(id >= 400, "All view control IDs must be >= 400");
    debug_assert!(
        x >= 195 && y >= 150,
        "Controls must stay within x>=195, y>=150"
    );
    let inst = GetModuleHandleW(null());
    let h = CreateWindowExW(
        ex_style,
        w(class).as_ptr(),
        w(text).as_ptr(),
        WS_VISIBLE | WS_CHILD | style,
        x,
        y,
        cx,
        cy,
        parent,
        id as _,
        inst,
        null(),
    );
    if !h.is_null() {
        let font = GetStockObject(DEFAULT_GUI_FONT);
        if !font.is_null() {
            SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
        }
        OWNED.with(|list| list.borrow_mut().push(h));
    }
    h
}

pub unsafe fn lbl(parent: HWND, text: &str, x: i32, y: i32, cx: i32, cy: i32, id: usize) -> HWND {
    create_ctrl(parent, "STATIC", text, 0, 0, x, y, cx, cy, id)
}

pub unsafe fn btn(parent: HWND, text: &str, x: i32, y: i32, cx: i32, cy: i32, id: usize) -> HWND {
    create_ctrl(
        parent,
        "BUTTON",
        text,
        WS_TABSTOP | BS_OWNERDRAW as u32,
        0,
        x,
        y,
        cx,
        cy,
        id,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "Geometry and initial checked state are explicit"
)]
pub unsafe fn checkbox(
    parent: HWND,
    text: &str,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
    id: usize,
    checked: bool,
) -> HWND {
    let h = create_ctrl(
        parent,
        "BUTTON",
        text,
        WS_TABSTOP | BS_AUTOCHECKBOX,
        0,
        x,
        y,
        cx,
        cy,
        id,
    );
    set_check(parent, id, checked);
    h
}

pub unsafe fn edit_line(
    parent: HWND,
    text: &str,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
    id: usize,
) -> HWND {
    create_ctrl(
        parent,
        "EDIT",
        text,
        WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL,
        0,
        x,
        y,
        cx,
        cy,
        id,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "Geometry and read-only state are explicit"
)]
pub unsafe fn edit_multi(
    parent: HWND,
    text: &str,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
    id: usize,
    readonly: bool,
) -> HWND {
    let ro = if readonly { ES_READONLY } else { 0 };
    create_ctrl(
        parent,
        "EDIT",
        &to_crlf(text),
        WS_TABSTOP | WS_BORDER | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ro,
        0,
        x,
        y,
        cx,
        cy,
        id,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "Geometry, entries and selection are explicit"
)]
pub unsafe fn combo(
    parent: HWND,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
    id: usize,
    items: &[&str],
    selected: usize,
) -> HWND {
    let h = create_ctrl(
        parent,
        "COMBOBOX",
        "",
        WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST,
        0,
        x,
        y,
        cx,
        cy,
        id,
    );
    if !h.is_null() {
        for item in items {
            let ws = w(item);
            SendMessageW(h, CB_ADDSTRING, 0, ws.as_ptr() as LPARAM);
        }
        let sel = if items.is_empty() {
            0
        } else {
            selected.min(items.len() - 1)
        };
        SendMessageW(h, CB_SETCURSEL, sel, 0);
    }
    h
}

#[expect(
    clippy::too_many_arguments,
    reason = "Geometry, entries and selection are explicit"
)]
pub unsafe fn listbox(
    parent: HWND,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
    id: usize,
    items: &[String],
    selected: usize,
) -> HWND {
    let h = create_ctrl(
        parent,
        "LISTBOX",
        "",
        WS_TABSTOP | WS_BORDER | WS_VSCROLL | LBS_NOTIFY,
        0,
        x,
        y,
        cx,
        cy,
        id,
    );
    if !h.is_null() {
        for item in items {
            let ws = w(item);
            SendMessageW(h, LB_ADDSTRING, 0, ws.as_ptr() as LPARAM);
        }
        if !items.is_empty() {
            SendMessageW(h, LB_SETCURSEL, selected.min(items.len() - 1), 0);
        }
    }
    h
}

pub unsafe fn get_text(parent: HWND, id: usize) -> String {
    let h = GetDlgItem(parent, id as i32);
    if h.is_null() {
        return String::new();
    }
    let len = GetWindowTextLengthW(h);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    let copied = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..copied.max(0) as usize])
}

pub unsafe fn set_text(parent: HWND, id: usize, text: &str) {
    let h = GetDlgItem(parent, id as i32);
    if !h.is_null() {
        SetWindowTextW(h, w(text).as_ptr());
    }
}

pub unsafe fn set_multi_text(parent: HWND, id: usize, text: &str) {
    set_text(parent, id, &to_crlf(text));
}

pub unsafe fn get_check(parent: HWND, id: usize) -> bool {
    let h = GetDlgItem(parent, id as i32);
    if h.is_null() {
        return false;
    }
    SendMessageW(h, BM_GETCHECK, 0, 0) as usize == BST_CHECKED
}

pub unsafe fn set_check(parent: HWND, id: usize, checked: bool) {
    let h = GetDlgItem(parent, id as i32);
    if !h.is_null() {
        SendMessageW(
            h,
            BM_SETCHECK,
            if checked { BST_CHECKED } else { BST_UNCHECKED },
            0,
        );
    }
}

pub unsafe fn get_combo_sel(parent: HWND, id: usize) -> Option<usize> {
    let h = GetDlgItem(parent, id as i32);
    if h.is_null() {
        return None;
    }
    let r = SendMessageW(h, CB_GETCURSEL, 0, 0);
    if r < 0 {
        None
    } else {
        Some(r as usize)
    }
}

pub unsafe fn set_combo_sel(parent: HWND, id: usize, idx: usize) {
    let h = GetDlgItem(parent, id as i32);
    if !h.is_null() {
        SendMessageW(h, CB_SETCURSEL, idx, 0);
    }
}

pub unsafe fn get_list_sel(parent: HWND, id: usize) -> Option<usize> {
    let h = GetDlgItem(parent, id as i32);
    if h.is_null() {
        return None;
    }
    let r = SendMessageW(h, LB_GETCURSEL, 0, 0);
    if r < 0 {
        None
    } else {
        Some(r as usize)
    }
}

pub unsafe fn set_list_items(parent: HWND, id: usize, items: &[String], selected: usize) {
    let h = GetDlgItem(parent, id as i32);
    if h.is_null() {
        return;
    }
    SendMessageW(h, LB_RESETCONTENT, 0, 0);
    for item in items {
        let ws = w(item);
        SendMessageW(h, LB_ADDSTRING, 0, ws.as_ptr() as LPARAM);
    }
    if !items.is_empty() {
        SendMessageW(h, LB_SETCURSEL, selected.min(items.len() - 1), 0);
    }
}

pub unsafe fn set_enabled(parent: HWND, id: usize, enabled: bool) {
    let h = GetDlgItem(parent, id as i32);
    if !h.is_null() {
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        let next = if enabled {
            style & !WS_DISABLED
        } else {
            style | WS_DISABLED
        };
        SetWindowLongW(h, GWL_STYLE, next as i32);
        InvalidateRect(h, null(), 1);
    }
}

/// Renders the native interactive controls for view `index` inside `hwnd`.
/// Destroys any previously owned controls and places all controls at `x >= 195, y >= 150`.
pub unsafe fn render(hwnd: HWND, index: usize) {
    destroy_owned();
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        load_prefs_into_state(&mut st);
        st.active_view = index;
    });

    match index {
        0 => home::render(hwnd),
        1 => crew_run_panel::render(hwnd),
        2 => readiness::render(hwnd),
        3 => skills::render(hwnd),
        4 => skill_creator::render(hwnd),
        5 => models::render(hwnd),
        6 => isolation::render(hwnd),
        7 => portable::render(hwnd),
        8 => settings::render(hwnd),
        _ => {}
    }
    if index != 1 {
        if let Some(view) = super::VIEWS.get(index) {
            lbl(hwnd, &format!("{view}  |  Native"), 195, 520, 610, 18, 950);
        }
    }
}

/// Handles a `WM_COMMAND` control ID (`>= 400`) for the active view.
/// Returns `true` if the command was handled.
pub unsafe fn command(hwnd: HWND, id: usize) -> bool {
    if id < 400 {
        return false;
    }
    match id {
        400..=449 => home::command(hwnd, id),
        450..=499 => readiness::command(hwnd, id),
        500..=549 => skills::command(hwnd, id),
        550..=599 => skill_creator::command(hwnd, id),
        600..=649 => models::command(hwnd, id),
        650..=699 => isolation::command(hwnd, id),
        700..=749 => portable::command(hwnd, id),
        750..=799 => settings::command(hwnd, id),
        920..=939 => crew_run_panel::command(hwnd, id),
        801 => {
            render(hwnd, 2);
            true
        }
        802 => {
            crate::show_view(hwnd, 0);
            true
        }
        _ => false,
    }
}
