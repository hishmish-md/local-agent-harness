//! A document layout (logical pixels), not a proportional stretch of the old form.
use super::*;
use std::{cell::Cell, mem::size_of};
use windows_sys::Win32::UI::{Controls::SetScrollInfo, WindowsAndMessaging::*};
thread_local! {static HOME_Y:RefCell<[(i32,i32);49]>=const{RefCell::new([(0,0);49])}; pub(super) static HOME_SCROLL:Cell<i32>=const {Cell::new(0)};}

pub(super) unsafe fn arrange_home(parent: HWND, layout: &Layout, controls: &[ViewControl]) {
    let width = layout.client.w;
    let viewport = layout.bottom - layout.top;
    let right = width - if width>=1080 {15}else{17}; // native vertical scrollbar
    let rail = if width>=1080 {layout.left}else{layout.left-10};
    let pad = if right - rail > 780 { 28 } else { 14 };
    let x = rail + pad;
    let w = (right - x - pad).max(100);
    let hero = w.min(880);
    let hx = x + (w - hero) / 2;
    let inset = if hero >= 700 { 36 } else { 20 };
    let inner = hero - 2 * inset;
    let top = layout.top + if width>=1080 {24}else{16};
    let title_h = crate::home_surface::greeting_height(parent, inner);
    let name_y = top + inset + title_h + 12;
    let editing = GetWindowLongW(GetDlgItem(parent, 419), GWL_STYLE) as u32 & WS_VISIBLE != 0;
    let receipt_y = name_y + if editing { 160 } else { 56 };
    let secondary=layout.top==52; ShowWindow(GetDlgItem(parent,436),if secondary{SW_SHOWNA}else{SW_HIDE});
    let planner_cols = ((inner + 8) / 154).clamp(1, 5);
    let chat_y = if secondary {top+if editing {502}else{398}} else {receipt_y+86+30+((6+planner_cols-1)/planner_cols)*40+18};
    let cols = ((w + 14) / (240 + 14)).clamp(1, 4);
    let narrow = w < 780;
    let chips_y = chat_y + 113;
    let prompt_y = chips_y + if narrow { 3 * 32 + 10 } else { 48 };
    let grid_y = prompt_y + 64 + 19 + 20;
    let card_h = 211;
    let pitch = card_h + 14;
    let cards_end=grid_y+((6+cols-1)/cols)*pitch;
    let planner_y=if secondary {cards_end+8}else{receipt_y+86};
    let end=if secondary {planner_y+30+((6+planner_cols-1)/planner_cols)*40+52}else{cards_end+52};
    let offset = HOME_SCROLL.get().clamp(0, (end - layout.bottom).max(0));
    HOME_SCROLL.set(offset);
    let bar = GetDlgItem(parent, 448);
    let si = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as _,
        fMask: SIF_PAGE | SIF_RANGE | SIF_POS,
        nMin: 0,
        nMax: (end - layout.top - 1).max(0),
        nPage: viewport.max(1) as _,
        nPos: offset,
        ..Default::default()
    };
    SetScrollInfo(bar, SB_CTL, &si, 1);
    let hy = top - offset;
    let cy = chat_y - offset;
    crate::home_surface::panels(
        (hx, hy, hero, chat_y - top - 20),
        (x, cy, w, grid_y - chat_y - 20),
        layout.top,
    );
    for c in controls {
        let r = |x, y, w, h| Rect::new(x, y - offset, w, h);
        let ix = hx + inset;
        let cx = x + 19;
        let cw = w - 38;
        let rect = match c.id {
            400 => r(ix, top + inset, inner, title_h),
            418 => r(ix + 12, name_y + 6, 89, 34),
            402 => r(ix + 107, name_y + 6, 125, 34),
            428 => r(ix, name_y + 66, 158, 18),
            419 => r(ix, name_y + 90, (inner - 144).clamp(40, 158), 38),
            420 | 421 => {
                let actions_x = ix + (inner - 144).clamp(40, 158) + 8;
                if c.id == 420 {
                    r(actions_x, name_y + 92, 57, 34)
                } else {
                    r(actions_x + 68, name_y + 92, 69, 34)
                }
            }
            422 => r(ix, receipt_y, 170, 32),
            424 => r(ix + 178, receipt_y + 6, inner - 178, 38),
            401 => r(ix, receipt_y + 49, inner, 32),
            436 => r(ix,if secondary {receipt_y+88}else{end-86},142,32),
            435 => r(ix, planner_y, inner, 24),
            429..=434 => {
                let i = c.id - 429;
                let col = i % planner_cols;
                let cell = (inner + 8) / planner_cols;
                r(
                    ix + col * cell,
                    planner_y + 30 + i / planner_cols * 40,
                    cell - 8,
                    34,
                )
            }
            426 => r(cx, chat_y + 25, 37, 20),
            403 => r(cx + 40, chat_y + 19, 106, 24),
            423 => r(cx + 152, chat_y + 24, 128, 22),
            410 => r(cx + cw - 88, chat_y + 16, 88, 32),
            407 => r(cx, chat_y + 59, cw, 44),
            404..=406 => {
                let i = c.id - 404;
                if narrow {
                    r(cx, chips_y + i * 32, cw, 29)
                } else {
                    let a = (cw + 8) * i / 3;
                    let b = (cw + 8) * (i + 1) / 3;
                    r(cx + a, chips_y, b - a - 8, 40)
                }
            }
            427 => r(cx, prompt_y, cw - 112, 18),
            408 => r(cx, prompt_y + 20, cw - 112, 44),
            409 => r(cx + cw - 102, prompt_y + 30, 102, 34),
            448 => Rect::new(right, layout.top, 17, viewport),
            411 => r(x, end - 48, 154, 34),
            417 => r(x + 162, end - 48, 92, 34),
            950 => r(x + 270, end - 43, w - 270, 28),
            id => {
                let Some(i) = crate::home_surface::CARDS
                    .iter()
                    .position(|c| c.id == id as usize)
                else {
                    continue;
                };
                let i = i as i32;
                let col = i % cols;
                let a = (w + 14) * col / cols;
                let b = (w + 14) * (col + 1) / cols;
                r(x + a, grid_y + i / cols * pitch, b - a - 14, card_h)
            }
        };
        // Clip actual HWND bounds: PrintWindow and accessibility do not obey
        // child GDI regions. In particular, never cover the operator Stop row.
        let cut = (layout.top - rect.y).clamp(0, rect.h);
        if let Some(index) = crate::home_surface::CARDS
            .iter()
            .position(|card| card.id == c.id as usize)
        {
            crate::home_surface::card_clip(index, cut);
        }
        if (400..=448).contains(&c.id) {
            HOME_Y.with(|ys| ys.borrow_mut()[(c.id - 400) as usize] = (rect.y, rect.h));
        }
        // Planner rows scroll behind neither the top toolbar nor the fixed roadmap footer.
        // Keep their document coordinates in HOME_Y for keyboard reveal.
        let target = if (429..=434).contains(&c.id) && rect.y >= layout.bottom {
            Rect::new(rect.x, layout.client.h + 1, rect.w, rect.h)
        } else if cut >= rect.h || (cut > 0 && matches!(c.sizing, Sizing::DropDown { .. })) {
            Rect::new(rect.x, -rect.h - 4, rect.w, rect.h)
        } else {
            let h = if (429..=434).contains(&c.id) { rect.bottom().min(layout.bottom) - rect.y - cut } else { rect.h - cut };
            Rect::new(rect.x, rect.y + cut, rect.w, h)
        };
        place(parent, c.hwnd, target, c.sizing);
    }
}
unsafe fn scroll_to(hwnd: HWND, value: i32, collapsed: bool) {
    if super::readiness_layout::scroll(hwnd,value) {return;}
    HOME_SCROLL.set(value);
    super::apply(hwnd, collapsed);
    crate::update_chrome(hwnd);
}
pub(crate) unsafe fn home_scroll(hwnd: HWND, msg: u32, wp: usize, collapsed: bool) -> bool {
    let models = GetDlgItem(hwnd, 629);
    let bar = if !models.is_null() {
        if !super::models_layout::scrolling() { return false; }
        models
    } else if !GetDlgItem(hwnd,548).is_null(){GetDlgItem(hwnd,548)}else if !GetDlgItem(hwnd,498).is_null(){GetDlgItem(hwnd,498)}else if GetDlgItem(hwnd,691).is_null(){GetDlgItem(hwnd,448)}else{GetDlgItem(hwnd,691)};
    if bar.is_null() {
        return false;
    }
    let mut si = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as _,
        fMask: SIF_ALL,
        ..Default::default()
    };
    GetScrollInfo(bar, SB_CTL, &mut si);
    let value = if msg == WM_MOUSEWHEEL {
        si.nPos - ((wp >> 16) as i16 as i32) * 72 / 120
    } else {
        match (wp & 65535) as i32 {
            SB_LINEUP => si.nPos - 30,
            SB_LINEDOWN => si.nPos + 30,
            SB_PAGEUP => si.nPos - si.nPage as i32,
            SB_PAGEDOWN => si.nPos + si.nPage as i32,
            SB_TOP => 0,
            SB_BOTTOM => si.nMax,
            SB_THUMBTRACK | SB_THUMBPOSITION => si.nTrackPos,
            _ => return true,
        }
    };
    scroll_to(hwnd, value, collapsed);
    true
}
pub(crate) unsafe fn open_planner(hwnd:HWND){
    let (y,_)=HOME_Y.with(|ys|ys.borrow()[29]);let closed=crate::RAIL_COLLAPSED.get();scroll_to(hwnd,HOME_SCROLL.get()+y-VIEW_TOP-10,closed);
    #[link(name="user32")] extern "system" {fn SetFocus(hwnd:HWND)->HWND;} SetFocus(GetDlgItem(hwnd,429));
}
pub(crate) unsafe fn reveal_focus(hwnd: HWND, collapsed: bool) {
    if !GetDlgItem(hwnd, 629).is_null() {
        if let Some(offset) = super::models_layout::focus_offset(hwnd) { scroll_to(hwnd, offset, collapsed); }
        return;
    }
    let ready=!GetDlgItem(hwnd,498).is_null();let skills=!GetDlgItem(hwnd,548).is_null();let iso=skills||ready||!GetDlgItem(hwnd,691).is_null();
    if !iso && GetDlgItem(hwnd, 448).is_null() {
        return;
    }
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as _,
        ..Default::default()
    };
    if GetGUIThreadInfo(GetWindowThreadProcessId(hwnd, null_mut()), &mut info) == 0
        || (GetParent(info.hwndFocus) != hwnd && (!ready || !IsChild(GetDlgItem(hwnd,497),info.hwndFocus).eq(&1)))
        || GetDlgCtrlID(info.hwndFocus) < 400
    {
        return;
    }
    let id = GetDlgCtrlID(info.hwndFocus);
    let Some(mut r) = child_rect(hwnd, info.hwndFocus) else {
        return;
    };

    if (400..=448).contains(&id) {
        (r.y, r.h) = HOME_Y.with(|ys| ys.borrow()[(id - 400) as usize]);
    }
    // The document ends above the fixed footer, not at the client bottom.
    let bar = if skills {548} else if ready {498} else if iso {691} else {448};
    let Some(viewport) = child_rect(hwnd, GetDlgItem(hwnd, bar)) else { return; };
    let (top, bottom) = (viewport.y, viewport.bottom());
    if iso {if let Some((y,h))=crate::views::isolation_cards::original(id).or_else(||super::readiness_layout::original(id)).or_else(||super::skills_layout::original(id)){r.y=y;r.h=h;}}
    let delta = if r.y < top {
        r.y - top - 4
    } else {
        (r.bottom() - bottom + 4).max(0)
    };
    if delta != 0 {
        scroll_to(hwnd, HOME_SCROLL.get() + delta, collapsed);
    }
}