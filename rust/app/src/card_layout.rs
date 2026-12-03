//! Wide desktop document layout. Child HWNDs remain the accessible controls.
use super::*;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::HDC;
fn settings(id: i32) -> Option<(i32, i32, i32, i32)> {
    Some(match id {
        773 => (0, 30, 600, 32),
        750 => (18, 121, 360, 22),
        751 => (18, 148, 504, 33),
        752 => (544, 142, 137, 34),
        771 => (18, 237, 260, 26),
        768 => (288, 238, 220, 20),
        769 => (288, 264, 245, 32),
        770 => (548, 238, 200, 20),
        757 => (548, 260, 70, 20),
        758 => (610, 260, 176, 30),
        755 => (809, 238, 190, 20),
        756 => (809, 262, 234, 30),
        753 => (18, 309, 255, 20),
        754 => (18, 335, 255, 30),
        765 => (288, 330, 180, 32),
        772 => (18, 431, 680, 26),
        775 | 777 | 779 => (18, 469 + ((id - 775) / 2) * 32, 90, 23),
        776 | 778 | 780 => (121, 469 + ((id - 776) / 2) * 32, 920, 25),
        762 => (18, 570, 284, 34),
        763 => (311, 570, 300, 34),
        774 => (18, 657, 230, 28),
        759 => (356, 657, 171, 31),
        760 => (536, 657, 176, 31),
        761 => (356, 696, 176, 31),
        766 => (545, 696, 149, 31),
        767 => (705, 696, 110, 31),
        764 => (18, 756, 1040, 78),
        950 => (18, 842, 680, 18),
        _ => return None,
    })
}
fn rect(l: &Layout, x: i32, y: i32, w: i32, h: i32) -> Rect {
    let left = l.left + 28;
    let span = l.client.w - left - 28;
    let height = (l.bottom - l.top).min(900);
    Rect::new(
        left + x * span / 1080,
        l.top + y * height / 900,
        w * span / 1080,
        (h * height / 900).max(12),
    )
}
pub(super) unsafe fn arrange(hwnd: HWND, l: &Layout, controls: &[ViewControl]) -> bool {
    if GetDlgItem(hwnd, 750).is_null() {
        return false;
    }
    for c in controls {
        if let Some((x, y, w, h)) = settings(c.id) {
            place(hwnd, c.hwnd, rect(l, x, y, w, h), c.sizing);
        }
    }
    true
}
pub(crate) unsafe fn paint(hwnd: HWND, dc: HDC, collapsed: bool) {
    let mut rc = RECT::default();
    GetClientRect(hwnd, &mut rc);
    if rc.right < 1080 || rc.bottom < 700 {
        return;
    }
    if !GetDlgItem(hwnd, 600).is_null() {
        models_layout::paint(hwnd, dc);
        return;
    }
    if GetDlgItem(hwnd, 750).is_null() {
        return;
    }
    let mut l = Layout::new(rc.right, rc.bottom, collapsed);
    if !TOOLS.get() {
        l.top = 52;
    }
    if !collapsed {
        l.bottom -= crate::roadmap_ui::layout::compute_band(
            l.left,
            l.right,
            l.bottom,
            crate::dpi::window_dpi(hwnd),
        )
        .0;
    }
    let boxes: &[(i32, i32, i32, i32)] = &[
        (0, 98, 1080, 99),
        (0, 218, 1080, 164),
        (0, 414, 1080, 205),
        (0, 643, 1080, 101),
    ];
    for &(x, y, w, h) in boxes {
        let r = rect(&l, x, y, w, h);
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
