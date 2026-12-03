//! Scroll only the Models document. Rail, operator status and roadmap stay fixed.
use super::*;
use std::mem::size_of;
use windows_sys::Win32::UI::{Controls::SetScrollInfo, WindowsAndMessaging::*};

pub(super) fn document(
    l: &Layout,
    dpi: u32,
    wide: bool,
    mut measure: impl FnMut(i32, i32) -> (i32, i32),
    token: i32,
) -> (Plan, i32) {
    let normal = plan(l, dpi, wide, &mut measure, token);
    if wide || normal.items.iter().all(|(_, r)| r.bottom() <= l.bottom) {
        return (normal, 0);
    }
    let mut doc = l.clone();
    doc.right -= crate::dpi::scale(18, dpi);
    // Measure again at the narrower document width; reserve space for the full
    // wrapped commands, plus a useful multi-line manifest/diagnostics row.
    let tight = plan(&doc, dpi, false, &mut measure, token);
    let rect = |id| tight.items.iter().find(|(i, _)| *i == id).unwrap().1;
    let cli = rect(620);
    let command =
        measure(620, (cli.w - crate::dpi::scale(36, dpi) - 4).max(1)).1 + crate::dpi::scale(6, dpi);
    doc.bottom = rect(950).bottom()
        + (command - cli.h).max(0)
        + (crate::dpi::scale(84, dpi) - rect(606).h).max(0)
        + 3;
    let result = plan(&doc, dpi, false, measure, token);
    let end = result.items.last().unwrap().1.bottom();
    (result, (end - l.bottom).max(0))
}
#[derive(Default)]
struct State {
    top: i32,
    bottom: i32,
    extent: i32,
    items: Vec<(i32, Rect)>,
}
thread_local! {static STATE:RefCell<State>=RefCell::default();}
pub(crate) fn scrolling() -> bool {
    STATE.with_borrow(|s| s.extent > 0)
}
pub(crate) unsafe fn focus_offset(owner: HWND) -> Option<i32> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as _,
        ..Default::default()
    };
    if GetGUIThreadInfo(GetWindowThreadProcessId(owner, null_mut()), &mut info) == 0
        || GetParent(info.hwndFocus) != owner
    {
        return None;
    }
    let id = GetDlgCtrlID(info.hwndFocus);
    STATE.with_borrow(|s| {
        if s.extent == 0 {
            return None;
        }
        let r = s.items.iter().find(|(i, _)| *i == id)?.1;
        let current = HOME_SCROLL.get();
        let target = if r.y - current < s.top {
            r.y - s.top
        } else {
            (r.bottom() - s.bottom).max(current)
        }
        .clamp(0, s.extent);
        (current != target).then_some(target)
    })
}
pub(super) unsafe fn apply(
    hwnd: HWND,
    l: &Layout,
    dpi: u32,
    controls: &[ViewControl],
    p: &Plan,
    extent: i32,
) {
    let offset = HOME_SCROLL.get().clamp(0, extent);
    HOME_SCROLL.set(offset);
    let bar = GetDlgItem(hwnd, 629);
    ShowWindow(bar, if extent > 0 { SW_SHOWNA } else { SW_HIDE });
    if extent > 0 {
        let page = (l.bottom - l.top).max(1);
        let si = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as _,
            fMask: SIF_PAGE | SIF_RANGE | SIF_POS,
            nMax: page + extent - 1,
            nPage: page as _,
            nPos: offset,
            ..Default::default()
        };
        SetScrollInfo(bar, SB_CTL, &si, 1);
        let width = crate::dpi::scale(16, dpi);
        place(
            hwnd,
            bar,
            Rect::new(l.right - width, l.top, width, page),
            Sizing::Fixed,
        );
    }
    for &(id, mut r) in &p.items {
        let Some(c) = controls.iter().find(|c| c.id == id) else {
            continue;
        };
        r.y -= offset;
        // Preserve the full height (and thus font and tab stop) of every HWND.
        // Clip partial rows to the document viewport, never to the roadmap.
        let a = (l.top - r.y).clamp(0, r.h);
        let b = (l.bottom - r.y).clamp(0, r.h);
        if extent > 0 && (a > 0 || b < r.h) {
            // Owner-drawn actions can paint outside SetWindowRgn even when
            // hit-testing obeys it. Park partial buttons like partial combos;
            // their full document rect is retained for keyboard focus reveal.
            if a == b
                || matches!(id, 607 | 608 | 611 | 612)
                || matches!(c.sizing, Sizing::DropDown { .. })
            {
                r.y = -r.h - 10;
                SetWindowRgn(c.hwnd, null_mut(), 1);
            } else {
                let region = CreateRectRgn(0, a, r.w, b);
                if SetWindowRgn(c.hwnd, region, 1) == 0 {
                    DeleteObject(region);
                }
            }
        } else if scrolling() || extent > 0 {
            SetWindowRgn(c.hwnd, null_mut(), 1);
        }
        place(hwnd, c.hwnd, r, c.sizing);
    }
    STATE.with_borrow_mut(|s| {
        *s = State {
            top: l.top,
            bottom: l.bottom,
            extent,
            items: if extent > 0 {
                p.items.clone()
            } else {
                Vec::new()
            },
        }
    });
}
