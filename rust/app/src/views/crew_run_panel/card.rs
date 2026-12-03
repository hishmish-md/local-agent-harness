//! Crew-specific painting of real BUTTONs; caption and focus stay native.
use super::FIRST_SEAT;
use windows_sys::Win32::{
    Foundation::{COLORREF, LPARAM, RECT},
    Graphics::Gdi::*,
    UI::{Accessibility::HIGHCONTRASTW, Controls::*, WindowsAndMessaging::*},
};

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | ((g as u32) << 8) | ((b as u32) << 16)
}
const INK: COLORREF = rgb(238, 240, 246);
const COLORS: [COLORREF; 4] = [
    rgb(169, 130, 255),
    rgb(105, 185, 253),
    rgb(100, 220, 179),
    rgb(248, 180, 117),
];

unsafe fn fill(dc: HDC, r: &RECT, color: COLORREF) {
    SetDCBrushColor(dc, color);
    FillRect(dc, r, GetStockObject(DC_BRUSH) as HBRUSH);
}

unsafe fn line(dc: HDC, text: &str, mut bounds: RECT, flags: u32) {
    let encoded: Vec<_> = text.encode_utf16().collect();
    DrawTextW(
        dc,
        encoded.as_ptr(),
        encoded.len() as i32,
        &mut bounds,
        flags | DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
}

pub(crate) unsafe fn draw(data: LPARAM) -> bool {
    if data == 0 {
        return false;
    }
    let item = &*(data as *const DRAWITEMSTRUCT);
    let id = item.CtlID as usize;
    if item.CtlType != ODT_BUTTON || !(FIRST_SEAT..FIRST_SEAT + 4).contains(&id) {
        return false;
    }
    let dc = item.hDC;
    let saved = SaveDC(dc);
    if saved == 0 {
        return false;
    }
    let mut caption = [0u16; 128];
    let len =
        GetWindowTextW(item.hwndItem, caption.as_mut_ptr(), caption.len() as i32).max(0) as usize;
    let text = String::from_utf16_lossy(&caption[..len]);
    let (title, state) = text.split_once('\n').unwrap_or((&text, "Ready"));
    let selected = title.ends_with(" · Selected");
    let mut contrast = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let high = SystemParametersInfoW(
        SPI_GETHIGHCONTRAST,
        contrast.cbSize,
        (&mut contrast as *mut HIGHCONTRASTW).cast(),
        0,
    ) != 0
        && contrast.dwFlags & 1 != 0;
    let accent = if high {
        GetSysColor(if selected {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_BTNTEXT
        })
    } else {
        COLORS[id - FIRST_SEAT]
    };
    let pressed = item.itemState & ODS_SELECTED != 0;
    let body = if high {
        GetSysColor(if selected || pressed {
            COLOR_HIGHLIGHT
        } else {
            COLOR_BTNFACE
        })
    } else if selected || pressed {
        rgb(49, 39, 69)
    } else {
        rgb(27, 30, 40)
    };
    let fg = if high {
        GetSysColor(if selected || pressed {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_BTNTEXT
        })
    } else {
        INK
    };
    let r = item.rcItem;
    fill(
        dc,
        &r,
        if selected || high {
            fg
        } else {
            rgb(59, 62, 74)
        },
    );
    fill(
        dc,
        &RECT {
            left: r.left + 1,
            top: r.top + 1,
            right: r.right - 1,
            bottom: r.bottom - 1,
        },
        body,
    );
    fill(
        dc,
        &RECT {
            left: r.left + 2,
            top: r.top + 2,
            right: r.left + 5,
            bottom: r.bottom - 2,
        },
        accent,
    );
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, fg);
    let bounds = |a, b| RECT {
        left: r.left + 12,
        top: r.top + a,
        right: r.right - 7,
        bottom: r.top + b,
    };
    line(dc, title, bounds(5, 23), DT_LEFT);
    SetTextColor(dc, if high { fg } else { accent });
    line(dc, state, bounds(22, 41), DT_LEFT);
    if item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0 {
        DrawFocusRect(
            dc,
            &RECT {
                left: r.left + 6,
                top: r.top + 3,
                right: r.right - 3,
                bottom: r.bottom - 3,
            },
        );
    }
    RestoreDC(dc, saved);
    true
}
