//! Roadmap preview with a separate, session-only synthetic observer fixture.
mod observation;

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

use super::{
    compute_dialog_layout, format_dialog_body, format_dialog_title, RoadmapDestination,
    ROADMAP_DESTINATIONS,
};

static ACTIVE_DIALOG: AtomicIsize = AtomicIsize::new(0);

#[link(name = "user32")]
extern "system" {
    fn EnableWindow(hwnd: HWND, enable: i32) -> i32;
    fn IsWindowEnabled(hwnd: HWND) -> i32;
    fn GetFocus() -> HWND;
    fn SetFocus(hwnd: HWND) -> HWND;
    fn SetActiveWindow(hwnd: HWND) -> HWND;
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
    if let Some(result) = crate::roadmap_ui::interior::paint(hwnd, msg, wp, lp) {
        return result;
    }
    match msg {
        WM_NCDESTROY => {
            observation::closed(hwnd);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_COMMAND if observation::command(hwnd, wp, lp) => 0,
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
    let d = crate::dpi::window_dpi(owner);
    let font = crate::dpi::create_ui_font(d, -13, false);
    for (idx, dest) in ROADMAP_DESTINATIONS.iter().enumerate() {
        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        let x = crate::dpi::scale(12 + col * 85, d);
        let y = crate::dpi::scale(456 + row * 28, d);
        let h = ctrl(
            "BUTTON",
            [
                "Observer", "Replay", "Qualify", "Runtime", "Vision", "Rollback",
            ][idx],
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            0,
            [x, y, crate::dpi::scale(80, d), crate::dpi::scale(24, d)],
            owner,
            dest.cmd_id as isize,
        );
        if !font.is_null() && !h.is_null() {
            SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
        }
    }
}

/// Opens a read-only modal preview for `dest`, closes on Escape/Enter, and restores focus.
///
/// # Safety
/// Must be called on the Win32 UI thread with a valid owner `HWND` (or null).
pub unsafe fn show_roadmap_dialog(owner: HWND, dest: &RoadmapDestination) -> bool {
    show_dialog(owner, Some(dest))
}

pub(crate) unsafe fn show_observation_fixture(owner: HWND) -> bool {
    show_dialog(owner, None)
}

unsafe fn show_dialog(owner: HWND, dest: Option<&RoadmapDestination>) -> bool {
    let active = ACTIVE_DIALOG.load(Ordering::SeqCst) as HWND;
    if !active.is_null() && IsWindow(active) != 0 {
        SetActiveWindow(active);
        let c = GetDlgItem(active, ID_ROADMAP_CLOSE as i32);
        SetFocus(if c.is_null() { active } else { c });
        return false;
    }
    let prev_focus = GetFocus();
    let trigger = if owner.is_null() { null_mut() } else { GetDlgItem(owner, dest.map_or(213, |d| d.cmd_id) as i32) };
    let restore_target = if trigger.is_null() { prev_focus } else { trigger };

    let hinst = GetModuleHandleW(null());
    let cls = wide(if dest.is_some() { ROADMAP_DIALOG_CLASS } else { "CrewObservationFixture" });
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(dlg_proc),
        hInstance: hinst,
        lpszClassName: cls.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassW(&wc);

    let disable_owner = !owner.is_null() && IsWindowEnabled(owner) != 0;
    if disable_owner {
        EnableWindow(owner, 0);
    }
    let d = crate::dpi::window_dpi(owner);
    let observer = dest.is_none();
    let title = dest.map_or_else(|| "View-only observation | Synthetic fixture".into(), format_dialog_title);
    let body = dest.map_or_else(|| "Allow counts only the synthetic pulses you emit here. No capture, actions or field values. Closing clears the count and consent.".into(), format_dialog_body);
    let popup_height = if observer { 270 } else { 420 };
    let [x,y,width,height] = super::interior::bounds(owner,560,popup_height);
    let dlg = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        cls.as_ptr(),
        wide(&title).as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU,
                x, y, width, height,
        owner,
        null_mut(),
        hinst,
        null(),
    );
    if dlg.is_null() {
        if disable_owner {
            EnableWindow(owner, 1);
        }
        return false;
    }

    ACTIVE_DIALOG.store(dlg as isize, Ordering::SeqCst);
    let dlg_dpi = crate::dpi::window_dpi(dlg);
    if dlg_dpi != d {
        let (w, h) = (crate::dpi::scale(560, dlg_dpi), crate::dpi::scale(popup_height, dlg_dpi));
        SetWindowPos(dlg, null_mut(), 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(dlg, &mut rc);
    let (mut body_r, close_r) = compute_dialog_layout(rc.right - rc.left, rc.bottom - rc.top, dlg_dpi);
    let font = super::interior::font(dlg, false);
    let px = |n| crate::dpi::scale(n, dlg_dpi);
    let heading = ctrl("STATIC", dest.map_or("View-only observation", |d| d.title), 0x80 /* SS_NOPREFIX */, 0,
        [body_r[0], body_r[1], body_r[2], px(27)], dlg, 5352);
    SendMessageW(heading, WM_SETFONT, super::interior::font(dlg, true) as _, 0);
    body_r[1] += px(34); body_r[3] -= px(34);
    if observer && !observation::create(dlg, &mut body_r, dlg_dpi, font) {
        DestroyWindow(dlg);
        ACTIVE_DIALOG.store(0, Ordering::SeqCst);
        if disable_owner { EnableWindow(owner, 1); }
        return false;
    }
    let edit_style =
        WS_TABSTOP | WS_VSCROLL | ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32;
    let body_hwnd = ctrl("EDIT", &body, edit_style, WS_EX_CLIENTEDGE, body_r, dlg, ID_ROADMAP_BODY);
    SendMessageW(body_hwnd, 0x00D3 /* EM_SETMARGINS */, 3, ((px(10) << 16) | px(10)) as isize);
    let close_btn = ctrl("BUTTON", "Close", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, close_r, dlg, ID_ROADMAP_CLOSE);
    if !font.is_null() {
        SendMessageW(body_hwnd, WM_SETFONT, font as WPARAM, 1);
        SendMessageW(close_btn, WM_SETFONT, font as WPARAM, 1);
    }
    ShowWindow(dlg, SW_SHOW);
    SetActiveWindow(dlg);
    SetFocus(close_btn);

    let mut msg: MSG = std::mem::zeroed();
    while IsWindow(dlg) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.message == WM_KEYDOWN && matches!(msg.wParam, 0x0D | 0x1B) && (msg.hwnd == dlg || IsChild(dlg,msg.hwnd)!=0) {
            if msg.wParam == 0x0D && observer && observation::is_button(GetDlgCtrlID(msg.hwnd)) {
                SendMessageW(msg.hwnd, BM_CLICK, 0, 0);
                continue;
            }
            DestroyWindow(dlg);
            continue;
        }
        if IsDialogMessageW(dlg, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    ACTIVE_DIALOG.store(0, Ordering::SeqCst);

    if disable_owner {
        EnableWindow(owner, 1);
        SetActiveWindow(owner);
    }
    if !restore_target.is_null() {
        SetFocus(restore_target);
    }
    true
}
