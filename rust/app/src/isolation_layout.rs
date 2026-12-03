//! Scrollable responsive fixture document; all operative controls keep their native HWND.
use super::*;
use windows_sys::Win32::{
    Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn},
    UI::{Controls::SetScrollInfo, WindowsAndMessaging::*},
};
pub(super) unsafe fn arrange(parent: HWND, l: &Layout, controls: &[ViewControl]) {
    let policy = DocumentWidth::new(l.client.w, crate::dpi::window_dpi(parent), l.left);
    let pad = if policy.wide { 28 } else { 18 };
    let x = l.left + pad;
    let w = (l.client.w - x - pad - if !policy.wide { 15 } else { 0 }).max(90);
    let cols = DocumentWidth::cols(policy.content, 4);
    let cell = (w + 16) / cols;
    let cw = cell - 16;
    let count = (670..691)
        .filter(|&i| child_shown(parent, i))
        .count() as i32;
    let start = l.top + 21;
    let bound = start + if w < 520 { 93 } else { 80 };
    let bh = if cw < 240 {
        170
    } else if cw >= 400 {
        113
    } else {
        132
    };
    let sy = bound + (4 + cols - 1) / cols * (bh + 16) + 4;
    let rows = (count + 1 + cols - 1) / cols;
    let mut ys = vec![sy];
    for row in 0..rows {
        let mut height = 64;
        for n in 0..count {
            if (n + 1) / cols == row {
                height = height.max(crate::views::isolation_cards::height(parent, 670 + n, cw));
            }
        }
        ys.push(ys[row as usize] + height + 16);
    }
    let row_y = |i: i32| ys[i as usize];
    let cli_y = row_y(rows) + 12;
    let bottom = cli_y + 168;
    let list_y = bottom + 116;
    let list_h = 200;
    let stacked = policy.content < 620;
    let dy = if stacked {
        list_y + list_h + 12
    } else {
        list_y
    };
    let end = dy + list_h + 42;
    let scroll = HOME_SCROLL.get().clamp(0, (end - l.bottom).max(0));
    HOME_SCROLL.set(scroll);
    let bar = GetDlgItem(parent, 691);
    let si = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as _,
        fMask: SIF_PAGE | SIF_RANGE | SIF_POS,
        nMin: 0,
        nMax: end - l.top - 1,
        nPage: (l.bottom - l.top).max(1) as _,
        nPos: scroll,
        ..Default::default()
    };
    SetScrollInfo(bar, SB_CTL, &si, 1);
    let suite = |i: i32| {
        let wrap = cw < 310;
        if wrap && i == 2 {
            (x, sy + 37, 155, 32)
        } else {
            let dx = match i {
                0 => 0,
                1 => 83,
                _ => 235,
            };
            (
                x + dx,
                sy,
                match i {
                    0 => 77,
                    1 => 145,
                    _ => 155,
                },
                32,
            )
        }
    };
    for c in controls {
        let (xx, yy, ww, hh) = match c.id {
            692 => (x, cli_y, w, 24),
            693 => (x, cli_y + 34, w, 104),
            696 => {
                let visible = l.client.w >= 900 && l.top == 52;
                ShowWindow(c.hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
                if visible {
                    place(parent, c.hwnd, Rect::new(x, 17, 265, 22), Sizing::Fixed);
                }
                continue;
            }
            650 => {
                ShowWindow(c.hwnd, SW_HIDE);
                continue;
            }
            662 => (x, start, w, 32),
            667 => (x, start + 36, w, 49),
            663..=666 => {
                let n = c.id - 663;
                (x + n % cols * cell, bound + n / cols * (bh + 16), cw, bh)
            }
            651..=653 => suite(c.id - 651),
            670..=690 => {
                let n = c.id - 670 + 1;
                if n > count {
                    continue;
                }
                (
                    x + n % cols * cell,
                    row_y(n / cols),
                    cw,
                    if n <= count {
                        ys[(n / cols + 1) as usize] - ys[(n / cols) as usize] - 16
                    } else {
                        20
                    },
                )
            }
            661 => (x, bottom, w, 24),
            656 => (x, bottom + 30, w, 21),
            657..=660 => {
                let k = c.id - 657;
                let sw = (w / 4).min(132);
                (x + k * sw, bottom + 56, sw - 3, 33)
            }
            654 => (x, list_y, if stacked { w } else { w / 2 - 6 }, list_h),
            655 => (
                if stacked { x } else { x + w / 2 + 6 },
                dy,
                if stacked { w } else { w - w / 2 - 6 },
                list_h,
            ),
            950 => (x, end - 30, w, 22),
            691 => {
                place(
                    parent,
                    bar,
                    Rect::new(l.client.w - 16, l.top, 16, l.bottom - l.top),
                    Sizing::Fixed,
                );
                continue;
            }
            _ => continue,
        };
        let y = yy - scroll;
        let top = (l.top - y).clamp(0, hh);
        let bot = (l.bottom - y).clamp(0, hh);
        let mut target = Rect::new(xx, y, ww, hh);
        if bot == 0 || top == hh {
            target.y = -hh - 4;
        } else if bot < hh {
            target.h = bot;
        }
        crate::views::isolation_cards::remember(c.id, y, hh);
        place(parent, c.hwnd, target, c.sizing);
        let region = if top == 0 && bot == hh {
            std::ptr::null_mut()
        } else {
            CreateRectRgn(0, top, ww, bot)
        };
        if SetWindowRgn(c.hwnd, region, 1) == 0 && !region.is_null() {
            DeleteObject(region);
        }
    }
}
