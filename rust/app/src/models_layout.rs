//! Measure native Models captions at their intended DPI size before allocating rows.
use super::*;
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};

struct Measure(HDC);
impl Drop for Measure {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.0);
        }
    }
}
impl Measure {
    unsafe fn text(&self, id: i32, dpi: u32, text: &str, width: i32) -> (i32, i32) {
        let saved = SaveDC(self.0);
        if let Some(font) = crate::document_type::design_font(id, dpi) {
            SelectObject(self.0, font);
        }
        let mut r = RECT {
            right: width.max(1),
            ..Default::default()
        };
        DrawTextW(
            self.0,
            crate::w(text).as_ptr(),
            -1,
            &mut r,
            DT_CALCRECT
                | DT_NOPREFIX
                | if width == i32::MAX {
                    DT_SINGLELINE
                } else {
                    DT_WORDBREAK
                },
        );
        RestoreDC(self.0, saved);
        (r.right, r.bottom)
    }
}
#[derive(Default)]
struct Plan {
    items: Vec<(i32, Rect)>,
    boxes: Vec<Rect>,
}
impl Plan {
    fn put(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32) {
        self.items.push((id, Rect::new(x, y, w, h)));
    }
}
fn plan(
    l: &Layout,
    dpi: u32,
    wide: bool,
    mut measure: impl FnMut(i32, i32) -> (i32, i32),
    token: i32,
) -> Plan {
    let mut p = Plan::default();
    let d = |n| crate::dpi::scale(n, dpi);
    let gap = if wide { d(6) } else { 3 };
    let pad = if wide { d(10) } else { 0 };
    let left = l.left + if wide { d(12) } else { 0 };
    let span = l.right - left;
    let x = left + pad;
    let w = span - 2 * pad;
    let line = |m: &mut dyn FnMut(i32, i32) -> (i32, i32), id| m(id, i32::MAX).1.max(1);
    let mut y = l.top + gap;
    if wide {
        let h = line(&mut measure, 622);
        p.put(622, left, y, span, h);
        y += h + gap;
    }
    let sh = measure(600, span).1;
    p.put(600, left, y, span, sh);
    y += sh + gap;
    let cw = (span - 2 * gap) / 3;
    let iw = cw - 2 * pad;
    let row = |m: &mut dyn FnMut(i32, i32) -> (i32, i32), ids: &[i32]| {
        ids.iter().map(|&i| m(i, iw).1).max().unwrap()
    };
    let th = row(&mut measure, &[610, 613, 614]);
    let bh = row(&mut measure, &[615, 616, 617]);
    let ph = if wide {
        row(&mut measure, &[623, 624, 625])
    } else {
        0
    };
    let ch = 2 * pad + th + gap + bh + if wide { gap + ph } else { 0 };
    for (i, title) in [610, 613, 614].into_iter().enumerate() {
        let cx = left + i as i32 * (cw + gap);
        if wide {
            p.boxes.push(Rect::new(cx, y, cw, ch));
        }
        p.put(title, cx + pad, y + pad, iw, th);
        p.put(615 + i as i32, cx + pad, y + pad + th + gap, iw, bh);
        if wide {
            p.put(
                623 + i as i32,
                cx + pad,
                y + pad + th + bh + 2 * gap,
                iw,
                ph,
            );
        }
    }
    y += ch + gap;
    let form_y = y;
    y += pad;
    // Pin and mode share a line. Reserve the full caption first, then distribute the space left to the fields.
    let (pw, lh) = measure(601, i32::MAX);
    let (mw, mh) = measure(603, i32::MAX);
    let fh = lh.max(mh) + d(8);
    let rest = w - pw - mw - 3 * gap;
    let combo = (rest / 3).min(d(165));
    let pin = rest - combo;
    let mut xx = x;
    for (id, width) in [(601, pw), (602, pin), (603, mw), (604, combo)] {
        p.put(id, xx, y, width, fh);
        xx += width + gap;
    }
    y += fh + gap;
    let buttons = [611, 612, 607, 608].map(|id| {
        let (tw, th) = measure(id, i32::MAX);
        (id, tw + d(16), th + d(6))
    });
    // Wrap between buttons only: the owner-draw caption must never be the item that wraps.
    let mut start = 0;
    while start < buttons.len() {
        let mut end = start + 1;
        let mut used = buttons[start].1;
        while end < buttons.len() && used + gap + buttons[end].1 <= w {
            used += gap + buttons[end].1;
            end += 1;
        }
        let h = buttons[start..end].iter().map(|b| b.2).max().unwrap();
        let mut xx = x;
        for &(id, width, _) in &buttons[start..end] {
            let width = width + (w - used) / (end - start) as i32;
            p.put(id, xx, y, width, h);
            xx += width + gap;
        }
        y += h + gap;
        start = end;
    }
    // Native EDIT reserves a vertical scrollbar, margins on both sides and a border.
    // Give the actual diagnostic identifier its unbroken width before sharing spare space.
    let inner = w - 2 * gap;
    let min_side = (inner / 4).min(d(100));
    let dw = (inner / 3)
        .max(token + d(16 + 20) + 4)
        .min(inner - 2 * min_side);
    let mw = (inner - dw) / 2;
    let widths = [mw, dw, inner - dw - mw];
    let titles = [605, 626, 627];
    let title_h = titles
        .iter()
        .zip(widths)
        .map(|(&id, ww)| measure(id, ww).1)
        .max()
        .unwrap();
    let mut xx = x;
    for (id, ww) in titles.into_iter().zip(widths) {
        p.put(id, xx, y, ww, title_h);
        xx += ww + gap;
    }
    y += title_h + gap;
    let footer = d(16);
    let cli_title = measure(619, w).1;
    let command = measure(620, (w - d(36) - 4).max(1)).1 + d(6);
    let free = l.bottom - y - 3 * pad - 4 * gap - footer - cli_title;
    let cli_h = (free / 3).max(command).min((free - d(32)).max(d(24)));
    let eh = (free - cli_h).max(d(24));
    let mut xx = x;
    for (id, ww) in [606, 609, 628].into_iter().zip(widths) {
        p.put(id, xx, y, ww, eh);
        xx += ww + gap;
    }
    y += eh + pad;
    if wide {
        p.boxes.push(Rect::new(left, form_y, span, y - form_y));
    }
    y += gap;
    let cli_y = y;
    y += pad;
    p.put(619, x, y, w, cli_title);
    y += cli_title + gap;
    p.put(620, x, y, w, cli_h);
    y += cli_h + pad;
    if wide {
        p.boxes.push(Rect::new(left, cli_y, span, y - cli_y));
    }
    y += gap;
    p.put(950, x, y, w, footer);
    p
}
#[path="models_viewport.rs"] mod viewport;
use viewport::document;
pub(super) use viewport::{focus_offset, scrolling};
thread_local! {static BACKS:RefCell<(HWND,Vec<Rect>)>=const{RefCell::new((null_mut(),Vec::new()))};}
pub(super) unsafe fn arrange(hwnd: HWND, l: &Layout, controls: &[ViewControl], wide: bool) {
    let dpi = crate::dpi::window_dpi(hwnd);
    let dc = Measure(CreateCompatibleDC(null_mut()));
    let text = |i| crate::views::get_text(hwnd, i as usize);
    let diag = text(609);
    let token = diag
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .map(|t| dc.text(609, dpi, t, i32::MAX).0)
        .max()
        .unwrap_or(0);
    let (p, extent) = document(l, dpi, wide, |i, w| dc.text(i, dpi, &text(i), w), token);
    viewport::apply(hwnd, l, dpi, controls, &p, extent);
    let changed = BACKS.with_borrow_mut(|b| {
        let changed = b.0 != hwnd || b.1 != p.boxes;
        *b = (hwnd, p.boxes);
        changed
    });
    if changed {
        InvalidateRect(hwnd, std::ptr::null(), 1);
    }

}
pub(super) unsafe fn paint(hwnd: HWND, dc: HDC) {
    BACKS.with_borrow(|(owner, boxes)| {
        if hwnd == *owner {
            for r in boxes {
                crate::chrome::card(
                    dc,
                    RECT {
                        left: r.x,
                        top: r.y,
                        right: r.right(),
                        bottom: r.bottom(),
                    },
                );
            }
        }
    });
}

#[cfg(test)]
#[path = "models_forced_fit_tests.rs"]
mod forced_fit_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn models_card_wraps_description_without_truncating_last_line() {
        unsafe {
            let dc = Measure(CreateCompatibleDC(null_mut()));
            for (dpi, width, height, wide) in [
                (96, 960, 690, false),
                (120, 1200, 862, true),
                (96, 1440, 1000, true),
                (120, 1440, 1000, true),
                (96, 760, 560, false),
                (120, 950, 700, false),
            ] {
                let mut l = Layout::new(width, height, false);
                if wide {
                    l.top = 52;
                }
                l.bottom -= crate::roadmap_ui::layout::compute_band(l.left, l.right, height, dpi).0;
                let text = |id| {
                    match id {610=>"Release Manifest Pin",613=>"Embedded Gemma Runtime",614=>"Browser Network Isolation",623=>"Policy shape only; file identity is not verified.",624=>"Use Check readiness for the local runtime status.",625=>"Offline fixture; no browser session started.",607=>"Check Manifest Policy",611=>"Check readiness",612=>"Cancel check",608=>"Reset Sample",626=>"Policy diagnostics",620=>"python -B -m workstreams.inference.model_startup_check --help\r\npython -B -m apps.employee_preview --scenario normal-mode-blocked --json",_=>"Native"}
                };
                let measure = |id, w| dc.text(id, dpi, text(id), w);
                let token = dc.text(609, dpi, "manifest_pin_missing", i32::MAX).0;
                let p = plan(&l, dpi, wide, measure, token);
                for (n, &(id, r)) in p.items.iter().enumerate() {
                    assert!(
                        r.w > 0 && r.h > 0 && r.bottom() <= l.bottom && r.right() <= l.right,
                        "{dpi}/{width} {id} {r:?} bounds {}",
                        l.bottom
                    );
                    for &(_, q) in &p.items[..n] {
                        assert!(
                            !(r.x < q.right()
                                && q.x < r.right()
                                && r.y < q.bottom()
                                && q.y < r.bottom()),
                            "{id} {r:?} vs {q:?}"
                        );
                    }
                    if matches!(id, 610 | 613 | 614 | 623..=625) {
                        assert!(r.h >= measure(id, r.w).1);
                    }
                    if matches!(id, 607 | 608 | 611 | 612) {
                        assert!(r.w >= measure(id, i32::MAX).0 + 6);
                    }
                    if id == 609 {
                        assert!(r.w >= token + crate::dpi::scale(36, dpi) + 4);
                    }
                    if id == 620 {
                        assert!(
                            r.h >= measure(id, r.w - crate::dpi::scale(36, dpi) - 4).1 + 4,
                            "CLI {width} {dpi}: {r:?}"
                        );
                    }
                }
            }
        }
    }
}
