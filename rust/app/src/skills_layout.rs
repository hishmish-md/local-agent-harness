//! A scrollable Skills library with a stack at compact widths.
use super::*;
use windows_sys::Win32::{
    Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn},
    UI::{Controls::SetScrollInfo, WindowsAndMessaging::*},
};
thread_local! {static Y:std::cell::RefCell<[(i32,i32);50]>=const{std::cell::RefCell::new([(0,0);50])};}
pub(super) fn original(id: i32) -> Option<(i32, i32)> {
    (500..550)
        .contains(&id)
        .then(|| Y.with(|v| v.borrow()[(id - 500) as usize]))
}
pub(super) unsafe fn arrange(parent: HWND, l: &Layout, controls: &[ViewControl]) {
    let policy = DocumentWidth::new(l.client.w, crate::dpi::window_dpi(parent), l.left);
    let wide = policy.wide;
    let x = l.left + if wide { 28 } else { 18 };
    let w = (l.client.w - x - if wide { 28 } else { 33 }).max(100);
    let split = policy.content >= 780;
    let left = if split { (w - 18) * 115 / 200 } else { w };
    let cols = DocumentWidth::cols(if split { (policy.content - 18) * 115 / 200 } else { policy.content }, 2);
    let cw = (left + 16) / cols - 16;
    let ch = if cw >= 405 { 190 } else { 243 };
    let count = (516..526)
        .filter(|id| child_shown(parent, *id))
        .count() as i32;
    let top = l.top;
    let banner = top + if wide { 101 } else { 95 };
    let band_h = if split { 59 } else { 110 };
    let search = banner + band_h + 20;
    let grid = search + 54;
    let rows = (count + cols - 1) / cols;
    let past = grid + rows * (ch + 16);
    let paged = child_shown(parent, 537);
    let lower = past + if paged { 46 } else { 0 };
    let dx = if split { x + left + 18 } else { x };
    let dw = if split { w - left - 18 } else { w };
    let dy = if split { grid } else { lower };
    let json_y = dy + 144;
    let actions = json_y + 522;
    let inspector = (actions + 58).max(lower);
    let end = inspector + 466;
    let scroll = HOME_SCROLL.get().clamp(0, (end - l.bottom).max(0));
    HOME_SCROLL.set(scroll);
    let bar = GetDlgItem(parent, 548);
    let si = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as _,
        fMask: SIF_PAGE | SIF_RANGE | SIF_POS,
        nMin: 0,
        nMax: end - top - 1,
        nPage: (l.bottom - top).max(1) as _,
        nPos: scroll,
        ..Default::default()
    };
    SetScrollInfo(bar, SB_CTL, &si, 1);
    for c in controls {
        let (xx, yy, ww, hh) = match c.id {
            512 => (x, top + 21, w, 32),
            513 => (x, top + 57, w, 35),
            510 => (x, banner, w, band_h),
            511 => {
                if split {
                    (x + w - 201, banner + 12, 184, 34)
                } else {
                    (x + 16, banner + 64, 184, 34)
                }
            }
            501 => (x, search + 6, 177.min(w / 2), 26),
            504 => (x + 181.min(w / 2 + 4), search, 126, 35),
            516..=535 => {
                let b = c.id >= 526;
                let n = c.id - if b { 526 } else { 516 };
                if n >= count {
                    continue;
                }
                let y = grid + n / cols * (ch + 16);
                let xx = x + n % cols * (cw + 16);
                if b {
                    (xx + 18, y + ch - 52, cw - 36, 34)
                } else {
                    (xx, y, cw, ch)
                }
            }
            536 => (dx, dy, dw, 146),
            539 => (dx + 19, json_y - 4, dw - 38, 526),
            506 => (x, inspector + 205, w, 218),
            507 => (dx + 16, actions, (dw / 2 - 20).min(182), 34),
            508 => (dx + dw / 2, actions, (dw / 2 - 16).min(182), 34),
            537 | 538 => (x + (c.id - 537) * 136, past, 130, 32),
            500 => (x, inspector, w, 20),
            502 | 503 => (x + (c.id - 502) * 84, inspector + 26, 78, 30),
            505 => (x, inspector + 66, w, 129),
            950 => (x, end - 28, w, 22),
            548 => {
                place(
                    parent,
                    bar,
                    Rect::new(l.client.w - 16, top, 16, l.bottom - top),
                    Sizing::Fixed,
                );
                continue;
            }
            _ => continue,
        };
        let y = yy - scroll;
        let cut = (top - y).clamp(0, hh);
        let bot = (l.bottom - y).clamp(0, hh);
        let mut t = Rect::new(xx, y, ww, hh);
        if bot == 0 || cut == hh {
            t.y = -hh - 4;
        } else if bot < hh {
            t.h = bot;
        }
        if (500..550).contains(&c.id) {
            Y.with(|v| v.borrow_mut()[(c.id - 500) as usize] = (y, hh));
        }
        place(parent, c.hwnd, t, c.sizing);
        let rg = if cut == 0 && bot == hh {
            std::ptr::null_mut()
        } else {
            CreateRectRgn(0, cut, ww, bot)
        };
        if SetWindowRgn(c.hwnd, rg, 1) == 0 && !rg.is_null() {
            DeleteObject(rg);
        }
    }
}
