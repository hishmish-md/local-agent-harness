//! Responsive layout and collapse isolation for the 6 roadmap entry buttons.

use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        GetDlgItem, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
        SW_HIDE, SW_SHOW,
    },
};

use super::CMD_ROADMAP_BASE;

#[link(name = "user32")]
extern "system" {
    fn EnableWindow(hwnd: HWND, enable: i32) -> i32;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RoadmapRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Compute non-overlapping responsive rects for the 6 roadmap buttons in the
/// bottom band of the content area (strictly to the right of the left rail).
/// Returns `(reserved_bottom_height, [RoadmapRect; 6])`.
pub fn compute_band(
    content_left: i32,
    content_right: i32,
    client_bottom: i32,
    dpi: u32,
) -> (i32, [RoadmapRect; 6]) {
    let gap = crate::dpi::scale(6, dpi).max(4);
    let margin = crate::dpi::scale(8, dpi).max(4);
    let btn_h = crate::dpi::scale(28, dpi).max(24);
    let min_single_row_w = crate::dpi::scale(104, dpi);
    let avail_w = (content_right - content_left).max(180);

    let (cols, rows) = if avail_w >= 6 * min_single_row_w + 5 * gap {
        (6, 1)
    } else {
        (3, 2)
    };
    let btn_w = ((avail_w - (cols - 1) * gap) / cols).max(60);
    let band_h = rows * btn_h + (rows - 1) * gap + margin;
    let top = (client_bottom - band_h).max(0);

    let mut out = [RoadmapRect {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    }; 6];
    for (idx, slot) in out.iter_mut().enumerate() {
        let c = (idx as i32) % cols;
        let r = (idx as i32) / cols;
        *slot = RoadmapRect {
            x: content_left + c * (btn_w + gap),
            y: top + r * (btn_h + gap),
            w: btn_w,
            h: btn_h,
        };
    }
    (band_h + gap, out)
}

/// Position or hide/disable the 6 roadmap entry buttons.
/// Returns the bottom height reserved in the content area (0 when collapsed).
///
/// # Safety
/// Must be called on the Win32 UI thread with a valid parent `HWND`.
pub unsafe fn arrange(
    parent: HWND,
    collapsed: bool,
    content_left: i32,
    content_right: i32,
    client_bottom: i32,
) -> i32 {
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    if collapsed {
        for i in 0..6 {
            let hwnd = GetDlgItem(parent, CMD_ROADMAP_BASE as i32 + i);
            if !hwnd.is_null() {
                EnableWindow(hwnd, 0);
                ShowWindow(hwnd, SW_HIDE);
                SetWindowPos(hwnd, null_mut(), 0, 0, 0, 0, flags);
            }
        }
        return 0;
    }
    let d = crate::dpi::window_dpi(parent);
    let (reserved, rects) = compute_band(content_left, content_right, client_bottom, d);
    for (i, r) in rects.iter().enumerate() {
        let hwnd = GetDlgItem(parent, CMD_ROADMAP_BASE as i32 + i as i32);
        if !hwnd.is_null() {
            EnableWindow(hwnd, 1);
            ShowWindow(hwnd, SW_SHOW);
            SetWindowPos(hwnd, null_mut(), r.x, r.y, r.w, r.h, flags);
        }
    }
    reserved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlaps(a: RoadmapRect, b: RoadmapRect) -> bool {
        a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
    }

    #[test]
    fn compact_and_normal_bands_never_overlap_and_fit_captions() {
        for (left, right, bottom, dpi) in [
            (195, 760, 520, 96),
            (270, 1120, 740, 96),
            (290, 1140, 780, 144),
            (380, 1680, 1110, 144),
        ] {
            let (reserved, rects) = compute_band(left, right, bottom, dpi);
            assert!(reserved > 0);
            for (i, r) in rects.iter().enumerate() {
                assert!(r.x >= left);
                assert!(r.x + r.w <= right);
                assert!(r.y + r.h <= bottom);
                assert!(r.w >= crate::dpi::scale(100, dpi));
                assert!(r.h >= crate::dpi::scale(24, dpi));
                for (j, other) in rects.iter().enumerate() {
                    if i != j {
                        assert!(!overlaps(*r, *other));
                    }
                }
            }
        }
    }
}
