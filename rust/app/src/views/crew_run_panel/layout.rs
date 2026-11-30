//! Logical-pixel layout within the existing workbench content area.
use super::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
};

#[derive(Clone, Copy, Debug)]
struct Rect(i32, i32, i32, i32);

fn plan(left: i32, top: i32, right: i32, bottom: i32) -> Vec<(usize, Rect)> {
    let x = left + 12;
    let w = right - x - 8;
    let y = top + 8;
    let end = bottom - 8;
    let gap = 8;
    let mut out = Vec::with_capacity(25);
    let mut add = |id, l, t, width, height| out.push((id, Rect(l, t, width, height)));
    add(PAGE_TITLE, x, y, w, 22);
    add(NOTICE, x, y + 24, w, 19);
    for i in 0..4 {
        let a = (w + gap) * i / 4;
        let b = (w + gap) * (i + 1) / 4;
        add(FIRST_SEAT + i as usize, x + a, y + 45, b - a - gap, 46);
    }
    let body = y + 97;
    let fixture = end - 47;
    let content_end = fixture - 8;
    let stack = w < 720 && content_end - body >= 432;
    let dock_w = if stack {
        w
    } else {
        (w * 33 / 100).clamp(184, 330)
    };
    let well_w = if stack { w } else { w - dock_w - 14 };
    let well_end = if stack {
        body + (content_end - body) / 2
    } else {
        content_end
    };
    let dock_x = if stack { x } else { x + well_w + 14 };
    let dock_y = if stack { well_end + 12 } else { body };

    add(RUN_TITLE, x, body, well_w, 22);
    add(PROMPT, x, body + 23, well_w, 22);
    add(ACTIVITY_TITLE, x, body + 47, well_w, 18);
    let activity = body + 66;
    let divide = activity + (well_end - activity - 24) / 2;
    add(ACTIVITY, x, activity, well_w, divide - activity);
    add(LOG_TITLE, x, divide + 3, well_w, 18);
    add(LOG, x, divide + 22, well_w, well_end - divide - 22);
    add(RUN_STATUS, dock_x, dock_y, dock_w, 19);
    add(PRIMARY, dock_x, dock_y + 21, dock_w, 29);
    add(LOSS, dock_x, dock_y + 54, dock_w, 29);
    add(EVIDENCE_TITLE, dock_x, dock_y + 87, dock_w, 17);
    add(
        EVIDENCE,
        dock_x,
        dock_y + 105,
        dock_w,
        content_end - dock_y - 105,
    );

    add(FIXTURE_TITLE, x, fixture, w / 2, 17);
    add(FIXTURE_STATUS, x + w / 2, fixture, w - w / 2, 17);
    for i in 0..6 {
        let a = (w + 4) * i / 6;
        let b = (w + 4) * (i + 1) / 6;
        add(
            FIRST_FIXTURE + i as usize,
            x + a,
            fixture + 20,
            b - a - 4,
            27,
        );
    }
    out
}

pub(crate) unsafe fn arrange(hwnd: HWND, left: i32, top: i32, right: i32, bottom: i32) -> bool {
    if child(hwnd, PAGE_TITLE).is_null() {
        return false;
    }
    for (id, Rect(x, y, width, height)) in plan(left, top, right, bottom) {
        let control = child(hwnd, id);
        if !control.is_null() {
            SetWindowPos(
                control,
                std::ptr::null_mut(),
                x,
                y,
                width.max(0),
                height.max(0),
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
            );
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_controls_fit_without_overlap_in_both_layout_modes() {
        for &(l, t, r, b) in &[
            (195, 150, 725, 481),
            (102, 150, 725, 481),
            (195, 150, 791, 920),
            (276, 150, 1421, 1000),
        ] {
            let controls = plan(l, t, r, b);
            assert_eq!(controls.len(), 25);
            for (i, &(_, Rect(x, y, w, h))) in controls.iter().enumerate() {
                assert!(
                    x >= l && y >= t && w > 0 && h > 0 && x + w <= r && y + h <= b,
                    "{i} {x} {y} {w} {h}"
                );
                for &(_, Rect(a, c, d, e)) in &controls[..i] {
                    assert!(
                        x + w <= a || a + d <= x || y + h <= c || c + e <= y,
                        "overlapping controls: {i}"
                    );
                }
            }
            let get = |id| controls.iter().find(|pair| pair.0 == id).unwrap().1;
            let stacked = b == 920;
            assert_eq!(get(PRIMARY).0 == get(ACTIVITY).0, stacked);
        }
    }
}
