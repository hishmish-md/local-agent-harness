//! Logical-pixel layout within the existing workbench content area.
use super::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
};

#[derive(Clone, Copy, Debug)]
struct Rect(i32, i32, i32, i32);

// The shell supplies the free strip below its last rail control. Never place
// seats there when the rail is collapsed or the complete roster cannot fit.
fn plan(left: i32, top: i32, right: i32, bottom: i32, rail: Option<Rect>) -> Vec<(usize, Rect)> {
    if let Some(Rect(rx, ry, rw, rh)) = rail.filter(|r| r.2 >= 150 && r.3 >= 208) {
        let spacious = right - left >= 960 && bottom - top >= 620;
        let x = left + if spacious { 48 } else { 12 };
        let w = right - x - if spacious { 48 } else { 8 };
        if w >= 550 && bottom - top >= 435 {
            let gutter = if spacious { 52 } else { 14 };
            let dock = (w * 31 / 100).clamp(178, 320);
            let well = w - gutter - dock;
            let dx = x + well + gutter;
            let y = top + if spacious { 66 } else { 56 };
            let fy = bottom - 55;
            let mut rows = Vec::with_capacity(25);
            let mut add = |id, x, y, w, h| rows.push((id, Rect(x, y, w, h)));
            add(PAGE_TITLE, x, top + 6, 114, 22);
            add(NOTICE, x + 120, top + 6, w - 120, 40);
            let pitch = (rh / 4).min(74);
            for i in 0..4 { add(FIRST_SEAT+i, rx, ry+i as i32*pitch, rw, pitch-6); }
            add(RUN_TITLE, x, y, well, 30);
            add(PROMPT, x, y+40, well, 40);
            add(ACTIVITY_TITLE, x, y+92, well, 22);
            let ah = ((fy - y - 165) / 2).clamp(48, 116);
            add(ACTIVITY, x, y+118, well, ah);
            let ly = y + 130 + ah;
            add(LOG_TITLE, x, ly, well, 20);
            add(LOG, x, ly+24, well, (fy-ly-32).min(112));
            add(RUN_STATUS, dx, y, dock, 38);
            add(PRIMARY, dx, y+42, dock, 40);
            add(LOSS, dx, y+88, dock, 30);
            add(EVIDENCE_TITLE, dx, y+132, dock, 20);
            add(EVIDENCE, dx, y+156, dock, (fy-y-164).min(176));
            add(FIXTURE_TITLE, x, fy, w/2, 19);
            add(FIXTURE_STATUS, x+w/2, fy, w-w/2, 19);
            for i in 0..6 { let a=(w+4)*i/6; let b=(w+4)*(i+1)/6;
                add(FIRST_FIXTURE+i as usize, x+a, fy+20, b-a-4, 27); }
            return rows;
        }
    }
    // Pack label/action pairs horizontally when the roadmap takes two rows.
    if bottom - top < 307 {
        let mut rows = Vec::new();
        let x = left + 8; let w = right - x - 8;
        let base = [0,22,41,74,97,118,149,170,201,219,246];
        let yy = |i:usize| top + base[i] * (bottom-top) / 246;
        let mut cell = |id, row, col:i32, cols:i32| {
            rows.push((id, Rect(x + w*col/cols, yy(row), w*(col+1)/cols-w*col/cols-4, yy(row+1)-yy(row)-2)));
        };
        cell(PAGE_TITLE,0,0,1); cell(NOTICE,1,0,1);
        for i in 0..4 {cell(FIRST_SEAT+i,2,i as i32,4);}
        cell(RUN_TITLE,3,0,2);cell(RUN_STATUS,3,1,2);cell(PROMPT,4,0,1);
        cell(PRIMARY,5,0,2);cell(LOSS,5,1,2);
        for (i,(label,pane)) in [(ACTIVITY_TITLE,ACTIVITY),(LOG_TITLE,LOG),(EVIDENCE_TITLE,EVIDENCE)].into_iter().enumerate(){cell(label,6,i as i32,3);cell(pane,7,i as i32,3);}
        cell(FIXTURE_TITLE,8,0,2);cell(FIXTURE_STATUS,8,1,2);
        for i in 0..6 {cell(FIRST_FIXTURE+i,9,i as i32,6);} return rows;
    }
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

pub(crate) unsafe fn arrange(hwnd: HWND, left: i32, top: i32, right: i32, bottom: i32, rail: (i32,i32,i32,i32)) -> bool {
    if child(hwnd, PAGE_TITLE).is_null() {
        return false;
    }
    for (id, Rect(x, y, width, height)) in plan(left, top, right, bottom, Some(Rect(rail.0,rail.1,rail.2,rail.3))) {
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
    fn roomy_workspace_reserves_the_rail_for_seats_and_bounds_idle_panes() {
        let controls = plan(276, 150, 1421, 957, Some(Rect(12, 540, 251, 440)));
        let get = |id| controls.iter().find(|c| c.0 == id).unwrap().1;
        assert!(get(FIRST_SEAT).0 + get(FIRST_SEAT).2 <= 276);
        assert!(get(FIRST_SEAT).1 >= 510);
        assert!(get(RUN_TITLE).0 >= 324 && get(RUN_TITLE).1 <= 240);
        assert!(get(ACTIVITY).3 <= 116 && get(EVIDENCE).3 <= 176);
    }

    #[test]
    fn authored_controls_fit_without_overlap_in_both_layout_modes() {
        for &(l, t, r, b) in &[
            (195, 150, 725, 410),
            (195, 150, 725, 481),
            (102, 150, 725, 481),
            (195, 150, 791, 920),
            (276, 150, 1421, 1000),
        ] {
            let controls = plan(l, t, r, b, None);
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
            if b-t >= 307 { assert_eq!(get(PRIMARY).0 == get(ACTIVITY).0, stacked); }
        }
    }
}
