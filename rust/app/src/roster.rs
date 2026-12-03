//! Offline presentation only. Fixed simulated companions and editable Planner profiles
//! have different activation paths; custom IDs never index controller seats.
use crate::{
    planner_ui::{self, state::PlannerAgent, store},
    views::{self, data::AGENTS},
    w,
};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, WindowsAndMessaging::*},
};
pub const LIST: i32 = 111;
pub const ADD: i32 = 112;
pub const TASKS: i32 = 113;
thread_local! {static GEOMETRY:std::cell::Cell<Option<(i32,i32,i32,i32,i32)>>=const{std::cell::Cell::new(None)};static CUSTOM:RefCell<Vec<PlannerAgent>>=const{RefCell::new(Vec::new())};}
pub fn entries() -> Vec<(String, String)> {
    let mut rows: Vec<_> = AGENTS
        .iter()
        .map(|a| (a.id.into(), a.name.into()))
        .collect();
    CUSTOM.with(|s| rows.extend(s.borrow().iter().map(|a| (a.id.clone(), a.name.clone()))));
    rows
}
pub fn preference_index(key: &str) -> usize {
    entries()
        .iter()
        .enumerate()
        .position(|(i, (id, _))| {
            if i < 4 {
                id.eq_ignore_ascii_case(key)
            } else {
                id == key
            }
        })
        .unwrap_or(0)
}
unsafe fn list(owner: HWND) -> HWND {
    GetDlgItem(owner, LIST)
}
type Subclass = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT;
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(h: HWND, cb: Option<Subclass>, id: usize, data: usize) -> i32;
    fn DefSubclassProc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
}
#[link(name = "user32")]
extern "system" {
    fn GetCapture() -> HWND;
}
unsafe extern "system" fn list_input(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    let profile = if msg == WM_LBUTTONUP && GetCapture() == h {
        let hit = SendMessageW(h, LB_ITEMFROMPOINT, 0, lp);
        hit >= 4 && hit >> 16 == 0 && hit == SendMessageW(h, LB_GETCURSEL, 0, 0)
    } else {
        false
    };
    let ret = DefSubclassProc(h, msg, wp, lp);
    if profile {
        activate(GetParent(h), true);
    }
    ret
}
pub unsafe fn create(owner: HWND) {
    for (id, class, name, style) in [
        (
            LIST,
            "LISTBOX",
            "Companions and agent profiles. Enter to open a profile",
            (LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32
                | WS_VSCROLL,
        ),
        (114, "STATIC", "Simulated crew", 0),
        (ADD, "BUTTON", "Add agent", BS_OWNERDRAW as _),
        (TASKS, "BUTTON", "Tasks", BS_OWNERDRAW as _),
    ] {
        let h = CreateWindowExW(
            0,
            w(class).as_ptr(),
            w(name).as_ptr(),
            WS_CHILD | WS_VISIBLE | (if id == 114 { 0 } else { WS_TABSTOP }) | style,
            0,
            0,
            1,
            1,
            owner,
            id as _,
            GetModuleHandleW(null()),
            null(),
        );
        SendMessageW(h, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as _, 0);
    }
    SetWindowSubclass(list(owner), Some(list_input), 1, 0);
    refresh(owner);
}
pub unsafe fn refresh(owner: HWND) {
    let agents = store::load_or_default(&store::default_profile_path())
        .map(|s| s.agents)
        .unwrap_or_default();
    CUSTOM.with(|s| s.replace(agents));
    let h = list(owner);
    let selected = views::timed_demo::selected();
    SendMessageW(h, LB_RESETCONTENT, 0, 0);
    for (_, name) in entries() {
        SendMessageW(h, LB_ADDSTRING, 0, w(&name).as_ptr() as _);
    }
    SendMessageW(h, LB_SETCURSEL, selected, 0);
    views::home::refresh_agents(owner);
    if let Some((x, y, width, available, _)) = GEOMETRY.get() {
        arrange(owner, x, y, width, available);
    }
}
pub unsafe fn sync(owner: HWND, index: usize) {
    SendMessageW(list(owner), LB_SETCURSEL, index, 0);
    InvalidateRect(list(owner), null(), 1);
}
unsafe fn activate(owner: HWND, profile: bool) {
    let i = SendMessageW(list(owner), LB_GETCURSEL, 0, 0);
    if i < 0 {
        return;
    }
    let i = i as usize;
    if i < 4 {
        views::timed_demo::select(i);
        crate::operator::select_agent(i);
        views::crew_run_panel::refresh(owner);
    } else if profile {
        let key = CUSTOM.with(|s| s.borrow().get(i - 4).map(|a| a.id.clone()));
        if let Some(key) = key {
            planner_ui::agent_profile(owner, Some(&key));
        }
        sync(owner, views::timed_demo::selected());
    }
}
pub unsafe fn command(owner: HWND, wp: usize, lp: isize) -> bool {
    let id = (wp & 65535) as i32;
    if !(LIST..=TASKS).contains(&id) {
        return false;
    }
    if lp == 0 || GetDlgItem(owner, id) != lp as HWND {
        return true;
    }
    let code = wp >> 16;
    match id {
        LIST if code == LBN_SELCHANGE as usize => activate(owner, false),
        LIST if code == LBN_DBLCLK as usize => activate(owner, true),
        ADD if code == 0 => planner_ui::agent_profile(owner, None),
        TASKS if code == 0 => {
            planner_ui::handle_command(owner, planner_ui::CMD_TODAY_TASKS);
        }
        _ => {}
    }
    true
}
pub unsafe fn enter(owner: HWND, m: &MSG) -> bool {
    if m.message != WM_KEYDOWN || m.wParam != 13 || m.hwnd.is_null() || GetParent(m.hwnd) != owner {
        return false;
    }
    let id = GetDlgCtrlID(m.hwnd);
    if !(LIST..=TASKS).contains(&id) {
        return false;
    }
    if m.lParam & (1 << 30) == 0 {
        if id == LIST {
            activate(owner, true)
        } else {
            SendMessageW(m.hwnd, BM_CLICK, 0, 0);
        }
    }
    true
}
pub unsafe fn arrange(owner: HWND, x: i32, y: i32, width: i32, available: i32) {
    let h = list(owner);
    if h.is_null() {
        return;
    }
    let count = SendMessageW(h, LB_GETCOUNT, 0, 0) as i32;
    let geometry = (x, y, width, available, count);
    if GEOMETRY.replace(Some(geometry)) == Some(geometry) {
        return;
    }
    let heading = GetDlgItem(owner, 114);
    let header = if available > 220 && width > 90 { 24 } else { 0 };
    ShowWindow(heading, if header > 0 { SW_SHOWNA } else { SW_HIDE });
    if header > 0 {
        SetWindowPos(
            heading,
            null_mut(),
            x + 6,
            y,
            width - 6,
            header,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
    let y = y + header;
    let available = available - header;
    let row = if available < 180 {
        26
    } else if available > 440 {
        72
    } else {
        40
    };
    let buttons = if width < 90 { 48 } else { 29 };
    let height = (available - buttons - 4)
        .clamp(row, row * 8)
        .min((SendMessageW(h, LB_GETCOUNT, 0, 0) as i32 * row).max(row));
    let flags = SWP_NOACTIVATE | SWP_NOZORDER;
    SendMessageW(h, LB_SETITEMHEIGHT, 0, row as _);
    SetWindowPos(h, null_mut(), x, y, width, height, flags);
    for (i, id) in [ADD, TASKS].into_iter().enumerate() {
        let (dx, dy, ww, hh) = if width < 90 {
            (0, i as i32 * 24, width, 23)
        } else {
            (i as i32 * (width + 4) / 2, 0, (width - 4) / 2, 28)
        };
        SetWindowPos(
            GetDlgItem(owner, id),
            null_mut(),
            x + dx,
            y + height + 3 + dy,
            ww,
            hh,
            flags,
        );
    }
}
unsafe fn draw(d: &DRAWITEMSTRUCT, _index: usize, label: &str, selected: bool) {
    let dc = d.hDC;
    let mut r = d.rcItem;
    let hc = crate::chrome::high_contrast();
    let bg = if hc {
        GetSysColor(if selected {
            COLOR_HIGHLIGHT
        } else {
            COLOR_WINDOW
        })
    } else if selected {
        0x473225
    } else {
        0x17110f
    };
    let fg = if hc {
        GetSysColor(if selected {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_WINDOWTEXT
        })
    } else {
        0xf6f0ee
    };
    SetDCBrushColor(dc, bg);
    FillRect(dc, &r, GetStockObject(DC_BRUSH));
    {
        r.left += 4;
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, fg);
        DrawTextW(
            dc,
            w(label).as_ptr(),
            -1,
            &mut r,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
    if selected {
        FrameRect(
            dc,
            &d.rcItem,
            GetSysColorBrush(if hc {
                COLOR_HIGHLIGHTTEXT
            } else {
                COLOR_HIGHLIGHT
            }),
        );
    }
    if d.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(dc, &d.rcItem);
    }
}
pub unsafe fn draw_list(lp: isize) -> bool {
    if lp == 0 {
        return false;
    }
    let d = &*(lp as *const DRAWITEMSTRUCT);
    if d.CtlType != ODT_LISTBOX || d.CtlID != LIST as u32 {
        return false;
    }
    let i = d.itemID as usize;
    if i < 4 {
        draw(d, i, AGENTS[i].name, d.itemState & ODS_SELECTED != 0);
    } else {
        CUSTOM.with(|s| {
            if let Some(a) = s.borrow().get(i.saturating_sub(4)) {
                draw(
                    d,
                    4 + a.icon as usize,
                    &a.name,
                    d.itemState & ODS_SELECTED != 0,
                );
            }
        });
    }
    true
}
pub unsafe fn draw_icon_button(lp: isize, selected: u8) -> bool {
    if lp == 0 {
        return false;
    }
    let d = &*(lp as *const DRAWITEMSTRUCT);
    if d.CtlType != ODT_BUTTON || !(5110..5118).contains(&d.CtlID) {
        return false;
    }
    let n = d.CtlID - 5110;
    draw(d, 4 + n as usize, "", n == selected as u32);
    true
}
