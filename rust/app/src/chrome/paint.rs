use super::*;
use std::ptr::null_mut;

pub(super) unsafe fn rounded(dc: HDC, r: RECT, bg: COLORREF, stroke: COLORREF, radius: i32) {
    let old_pen = SelectObject(dc, GetStockObject(DC_PEN));
    let old_brush = SelectObject(dc, brush(dc, bg));
    SetDCPenColor(dc, stroke);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, 2 * radius, 2 * radius);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
}

pub(super) unsafe fn label(
    dc: HDC,
    caption: &[u16],
    mut r: RECT,
    px: i32,
    weight: i32,
    fg: COLORREF,
    align: u32,
) {
    let font = CreateFontW(
        -px,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        crate::w("Segoe UI Variable Text").as_ptr(),
    );
    let old = if font.is_null() {
        null_mut()
    } else {
        SelectObject(dc, font)
    };
    let color = SetTextColor(dc, fg);
    DrawTextW(
        dc,
        caption.as_ptr(),
        caption.len() as i32,
        &mut r,
        align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    SetTextColor(dc, color);
    if !old.is_null() {
        SelectObject(dc, old);
    }
    if !font.is_null() {
        DeleteObject(font);
    }
}

// Pre-rasterized alpha only: backgrounds, tint and contrast are resolved for this HWND.
const ICONS: &[u8; 32 * 32 + 9 * 18 * 18] = include_bytes!("icons.alpha");
pub(super) unsafe fn glyph(dc: HDC, id: usize, x: i32, y: i32, bg: COLORREF, fg: COLORREF) {
    let (s, offset) = if id == 0 {
        (32, 0)
    } else {
        (18, 1024 + (id - 1) * 324)
    };
    let mut pixels = [0u32; 1024];
    for (p, &a) in pixels.iter_mut().zip(&ICONS[offset..offset + s * s]) {
        let c = blend(bg, fg, (a as u32 * 100 + 127) / 255);
        *p = ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255);
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = s as i32;
    info.bmiHeader.biHeight = -(s as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    SetDIBitsToDevice(
        dc,
        x,
        y,
        s as u32,
        s as u32,
        0,
        0,
        0,
        s as u32,
        pixels.as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
    );
}

pub(super) unsafe fn brand(dc: HDC, x: i32, right: i32, accent: COLORREF) {
    let save = SaveDC(dc);
    if save == 0 {
        return;
    }
    SetBkMode(dc, TRANSPARENT as i32);
    let bg = blend(RAIL, accent, 14);
    rounded(
        dc,
        RECT {
            left: x,
            top: 17,
            right: x + 34,
            bottom: 51,
        },
        bg,
        blend(RAIL, accent, 45),
        10,
    );
    // Preserve the rounded badge corners while drawing the transparent mark.
    IntersectClipRect(dc, x + 4, 20, x + 30, 48);
    glyph(dc, 0, x + 1, 18, bg, TEXT);
    RestoreDC(dc, save);
    let save = SaveDC(dc);
    if save == 0 {
        return;
    }
    SetBkMode(dc, TRANSPARENT as i32);
    let r = RECT {
        left: x + 44,
        top: 16,
        right,
        bottom: 38,
    };
    label(
        dc,
        &"Agent Harness".encode_utf16().collect::<Vec<_>>(),
        r,
        18,
        700,
        TEXT,
        DT_LEFT,
    );
    label(
        dc,
        &"Offline workbench".encode_utf16().collect::<Vec<_>>(),
        RECT {
            top: 37,
            bottom: 51,
            ..r
        },
        11,
        400,
        rgb(108, 116, 134),
        DT_LEFT,
    );
    RestoreDC(dc, save);
}

// Subclass observes mouse transitions only. All native input still reaches the button.
#[repr(C)]
struct MouseTrack {
    size: u32,
    flags: u32,
    hwnd: HWND,
    hover: u32,
}
#[link(name = "user32")]
extern "system" {
    fn TrackMouseEvent(track: *mut MouseTrack) -> i32;
}
type ButtonProc =
    Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT>;
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: HWND, proc: ButtonProc, id: usize, data: usize) -> i32;
    fn RemoveWindowSubclass(hwnd: HWND, proc: ButtonProc, id: usize) -> i32;
    fn GetWindowSubclass(hwnd: HWND, proc: ButtonProc, id: usize, data: *mut usize) -> i32;
    fn DefSubclassProc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
}
const HOVER_SUBCLASS: usize = 0x435248;
unsafe extern "system" fn hover_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    hot: usize,
) -> LRESULT {
    if msg == WM_MOUSEMOVE && hot == 0 {
        let mut track = MouseTrack {
            size: size_of::<MouseTrack>() as u32,
            flags: 2,
            hwnd,
            hover: 0,
        };
        if TrackMouseEvent(&mut track) != 0 {
            SetWindowSubclass(hwnd, Some(hover_proc), id, 1);
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    } else if msg == 0x02A3 && hot != 0 {
        // WM_MOUSELEAVE
        SetWindowSubclass(hwnd, Some(hover_proc), id, 0);
        InvalidateRect(hwnd, std::ptr::null(), 0);
    } else if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(hover_proc), id);
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
pub(super) unsafe fn track_hover(hwnd: HWND) -> bool {
    let mut hot = 0;
    if GetWindowSubclass(hwnd, Some(hover_proc), HOVER_SUBCLASS, &mut hot) == 0 {
        SetWindowSubclass(hwnd, Some(hover_proc), HOVER_SUBCLASS, 0);
    }
    hot != 0
}
