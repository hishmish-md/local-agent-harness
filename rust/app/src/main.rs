#![windows_subsystem = "windows"]
mod chrome;
mod roster;
mod dpi;
mod document_type;
mod flow;
mod home_surface;
mod native_layout;
mod operator;
mod planner_ui;
mod qat;
mod receipt_file;
mod receipt_view;
mod roadmap_ui;
mod trace;
mod views;
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    sync::atomic::{AtomicPtr, Ordering},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::{RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
const VIEWS: [&str; 9] = [
    "Home & Chat",
    "Crew Runs",
    "Readiness",
    "Skills",
    "Skill Creator",
    "Models",
    "Isolation",
    "Portable",
    "Settings",
];
static BODY: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(null_mut());
thread_local! { static RAIL_COLLAPSED: Cell<bool> = const { Cell::new(false) }; }
const RAIL_TOGGLE: usize = 110;

unsafe fn update_chrome(hwnd: HWND) {
    RedrawWindow(
        hwnd,
        null(),
        null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
    );
}

unsafe fn show_view(hwnd: HWND, index: usize) {
    if index != 5 {
        views::models::on_view_close();
    }
    // Defer native child painting during teardown, construction and positioning.
    // WM_SETREDRAW(TRUE) shows a hidden window; never send it during startup.
    let visible = IsWindowVisible(hwnd) != 0;
    if visible { SendMessageW(hwnd, WM_SETREDRAW, 0, 0); }
    views::render(hwnd, index);
    native_layout::reset_view(hwnd);
    native_layout::apply(hwnd, RAIL_COLLAPSED.get());
    if visible { SendMessageW(hwnd, WM_SETREDRAW, 1, 0); }
    update_chrome(hwnd);
}
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
// SAFETY: Windows invokes this callback on the UI thread; HWNDs are created by that thread and strings are copied synchronously.
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE if wp as u32 != SIZE_MINIMIZED => {
            native_layout::apply(hwnd, RAIL_COLLAPSED.get());
            update_chrome(hwnd);
            0
        }
        WM_GETMINMAXINFO => {
            if lp != 0 {
                let info = &mut *(lp as *mut MINMAXINFO);
                let (min_w, min_h) = dpi::min_track_size(dpi::window_dpi(hwnd));
                info.ptMinTrackSize.x = info.ptMinTrackSize.x.max(min_w);
                info.ptMinTrackSize.y = info.ptMinTrackSize.y.max(min_h);
            }
            0
        }
        WM_DPICHANGED => {
            if lp != 0 {
                let r = &*(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            native_layout::apply(hwnd, RAIL_COLLAPSED.get());
            update_chrome(hwnd);
            0
        }
        WM_ERASEBKGND => {
            chrome::surface(hwnd, wp as _, RAIL_COLLAPSED.get());
            home_surface::background(hwnd, wp as _);
            1
        }
        WM_DRAWITEM if roster::draw_list(lp) => 1,
        WM_DRAWITEM => {
            let (active, accent) = views::state::STATE.with(|state| {
                state.try_borrow().map_or((0, chrome::tint("violet")), |s| {
                    (s.active_view, views::settings::active_accent(&s.prefs))
                })
            });
            if (matches!(active,2|3|6) && views::isolation_cards::draw(lp)) || (active == 1 && views::crew_run_panel::draw(lp))
                || (active == 0 && home_surface::draw(hwnd, lp, accent))
                || chrome::draw_button(lp, active, RAIL_COLLAPSED.get(), accent)
            {
                1
            } else {
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
            home_surface::colors(hwnd, msg, wp as _, lp as _)
                .or_else(|| chrome::control_color(msg, wp as _, lp as _))
                .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp))
        }
        WM_HSCROLL if views::settings::handle_hue_scroll(hwnd, wp, lp) => {
            update_chrome(hwnd);
            0
        }
        WM_VSCROLL | WM_MOUSEWHEEL
            if native_layout::home_scroll(hwnd, msg, wp, RAIL_COLLAPSED.get()) =>
        {
            0
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            update_chrome(hwnd);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_TIMER if wp == 1 => {
            operator::poll_runtime();
            views::timed_demo::tick();
            views::crew_run_panel::refresh(hwnd);
            views::models::poll_probe(hwnd);
            0
        }
        operator::READY => {
            operator::ready(wp);
            views::models::refresh_runtime_status(hwnd);
            views::crew_run_panel::refresh(hwnd);
            0
        }
        WM_COMMAND => {
            let id = wp & 65535;
            if roster::command(hwnd,wp,lp){return 0;}
            // Tab focus notifications are not selection changes; rebuilding the
            // inspector here erases the page before keyboard reveal can paint.
            if matches!(id,451|452) && lp != 0 && GetDlgItem(GetDlgItem(hwnd,497),id as i32) == lp as HWND
                && matches!((wp >> 16) as u32, CBN_SETFOCUS | CBN_KILLFOCUS) { return 0; }
            if id == 208 {native_layout::toggle_tools(); native_layout::apply(hwnd,RAIL_COLLAPSED.get());update_chrome(hwnd);return 0;}
            if id == RAIL_TOGGLE {
                let collapsed = !RAIL_COLLAPSED.get();
                RAIL_COLLAPSED.set(collapsed);
                let toggle = GetDlgItem(hwnd, RAIL_TOGGLE as i32);
                SetWindowTextW(
                    toggle,
                    w(if collapsed {
                        "Expand rail"
                    } else {
                        "Collapse rail"
                    })
                    .as_ptr(),
                );
                native_layout::apply(hwnd, collapsed);
                update_chrome(hwnd);
                return 0;
            }
            if planner_ui::handle_command(hwnd, id) || roadmap_ui::handle_command(hwnd, id) {
                return 0;
            }
            if (200..=204).contains(&id) {
                operator::act(hwnd, id);
                views::crew_run_panel::refresh(hwnd);
                return 0;
            }
            if id >= 400 && views::command(hwnd, id) {
                if matches!(id, 402 | 418 | 420 | 421 | 451..=452 | 465..=470 | 501..=503 | 505 | 508 | 526..=538 | 651..=653 | 657..=660) {
                    native_layout::apply(hwnd, RAIL_COLLAPSED.get());
                    update_chrome(hwnd);
                }
                if views::settings::may_change_tint(id) {
                    update_chrome(hwnd);
                }
                return 0;
            }
            if (100..109).contains(&id) {
                show_view(hwnd, id - 100);
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            qat::cancel();
            trace::event("window_destroyed");
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
// An owner-draw Stop button is not the dialog default. Route Enter only to
// that exact, focused, enabled child, just as the receipt opener does.
unsafe fn activate_stop(owner: HWND, msg: &MSG) -> bool {
    #[link(name = "user32")]
    extern "system" { fn GetFocus() -> HWND; fn IsWindowEnabled(hwnd: HWND) -> i32; }
    if msg.message != WM_KEYDOWN || msg.wParam != 13 || msg.hwnd.is_null()
        || msg.hwnd != GetDlgItem(owner, 202) || GetFocus() != msg.hwnd
        || IsWindowVisible(msg.hwnd) == 0 || IsWindowEnabled(msg.hwnd) == 0 {
        return false;
    }
    if msg.lParam & (1 << 30) == 0 { SendMessageW(msg.hwnd, BM_CLICK, 0, 0); }
    true
}

fn main() {
    // SAFETY: All class/window names are valid nul-terminated strings and the class name lives throughout the message loop. No cross-thread UI access.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = w("CrewNativeWorkbenchV1");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: 6usize as _,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let (initial_width, initial_height) = native_layout::initial_size();
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            w("Crew Workbench | Native Rust preview").as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            initial_width,
            initial_height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        for (i, v) in VIEWS.iter().enumerate() {
            CreateWindowExW(
                0,
                w("BUTTON").as_ptr(),
                w(&v.replace('&', "&&")).as_ptr(),
                WS_VISIBLE | WS_CHILD | WS_TABSTOP | BS_OWNERDRAW as u32,
                12,
                12 + i as i32 * 45,
                165,
                40,
                hwnd,
                (100 + i) as _,
                instance,
                null(),
            );
        }
        CreateWindowExW(
            0,
            w("BUTTON").as_ptr(),
            w("Collapse rail").as_ptr(),
            WS_VISIBLE | WS_CHILD | WS_TABSTOP | BS_OWNERDRAW as u32,
            12,
            417,
            165,
            34,
            hwnd,
            RAIL_TOGGLE as _,
            instance,
            null(),
        );
        CreateWindowExW(0,w("BUTTON").as_ptr(),w("Operator tools").as_ptr(),WS_CHILD|WS_TABSTOP|BS_OWNERDRAW as u32,0,0,1,1,hwnd,208usize as _,instance,null());
        roadmap_ui::create_entry_controls(hwnd);
        let body=CreateWindowExW(0,w("STATIC").as_ptr(),w("Home & Chat  |  Native migration preview\r\n\r\nNothing has been queued or dispatched.").as_ptr(),WS_VISIBLE|WS_CHILD,198,24,590,455,hwnd,207usize as _,instance,null());
        BODY.store(body, Ordering::Relaxed);
        MoveWindow(body, 198, 78, 610, 71, 1);
        for (i, label) in [
            "Generate plan",
            "Approve and start",
            "Stop",
            "Open saved receipt",
            "Advance simulation",
        ]
        .iter()
        .enumerate()
        {
            CreateWindowExW(
                0,
                w("BUTTON").as_ptr(),
                w(label).as_ptr(),
                WS_VISIBLE | WS_CHILD | WS_TABSTOP | BS_OWNERDRAW as u32,
                198 + (i as i32) * 122,
                12,
                117,
                34,
                hwnd,
                (200 + i) as _,
                instance,
                null(),
            );
        }
        CreateWindowExW(
            0,
            w("STATIC").as_ptr(),
            w("Receipt file (optional):").as_ptr(),
            WS_VISIBLE | WS_CHILD,
            198,
            54,
            145,
            19,
            hwnd,
            206usize as _,
            instance,
            null(),
        );
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            w("EDIT").as_ptr(),
            w("").as_ptr(),
            WS_VISIBLE | WS_CHILD | WS_TABSTOP | 0x0080,
            345,
            49,
            459,
            24,
            hwnd,
            operator::RECEIPT_INPUT as _,
            instance,
            null(),
        );
        roster::create(hwnd);
        show_view(hwnd, 0);
        SetTimer(hwnd, 1, 100, None);
        ShowWindow(hwnd, SW_SHOW);
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if receipt_view::filter(&m)
                || roster::enter(hwnd,&m) || activate_stop(hwnd, &m)
                || receipt_view::activate_opener(hwnd, &m)
                || views::crew_run_panel::activate_enter(hwnd, &m)
                || roadmap_ui::activate_enter(hwnd, &m)
            {
                continue;
            }
            if IsDialogMessageW(hwnd, &m) != 0 {
                if m.message == WM_KEYDOWN && m.wParam == 9 {
                    native_layout::reveal_focus(hwnd, RAIL_COLLAPSED.get());
                }
            } else {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        trace::event("message_loop_exited");
    }
}