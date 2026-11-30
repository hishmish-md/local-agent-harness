//! Native dark surfaces from apps/crew_workspace (effective colors in
//! rust/WEBSITE-VISUAL-REFERENCE.md). Controls retain their HWNDs and messages.
use std::mem::size_of;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Accessibility::HIGHCONTRASTW, Controls::*, WindowsAndMessaging::*},
};

pub const CANVAS: COLORREF = rgb(0x11, 0x12, 0x16);
const RAIL: COLORREF = rgb(0x0f, 0x11, 0x17);
const FIELD: COLORREF = rgb(0x17, 0x19, 0x1f);
const PANEL: COLORREF = rgb(0x1a, 0x1e, 0x29);
const BORDER: COLORREF = rgb(0x36, 0x39, 0x46);
const ACCENT: COLORREF = rgb(0x91, 0x67, 0xea);
const TEXT: COLORREF = rgb(0xee, 0xf0, 0xf6);
const MUTED: COLORREF = rgb(0xa1, 0xa8, 0xb8);
const FOCUS: COLORREF = rgb(0xf8, 0xfa, 0xfc);

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | ((g as u32) << 8) | ((b as u32) << 16)
}

// Effective preset values from workbench.js's accentForHue; Slate uses neutral chroma.
pub fn tint(preset: &str) -> COLORREF {
    match preset {
        "cobalt" => rgb(0x1d, 0x84, 0xf5),
        "mint" => rgb(0x00, 0x9e, 0x72),
        "slate" => rgb(0x7d, 0x88, 0x92),
        "sunset" => rgb(0xce, 0x64, 0x00),
        "rose" => rgb(0xdf, 0x46, 0x6c),
        _ => ACCENT,
    }
}

fn blend(base: COLORREF, accent: COLORREF, percent: u32) -> COLORREF {
    let channel = |shift: u32| {
        (((base >> shift) & 255) * (100 - percent) + ((accent >> shift) & 255) * percent + 50) / 100
    };
    channel(0) | (channel(8) << 8) | (channel(16) << 16)
}

unsafe fn high_contrast() -> bool {
    let mut flags = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    SystemParametersInfoW(
        SPI_GETHIGHCONTRAST,
        flags.cbSize,
        (&mut flags as *mut HIGHCONTRASTW).cast(),
        0,
    ) != 0
        && flags.dwFlags & 1 != 0
}

unsafe fn brush(dc: HDC, color: COLORREF) -> HBRUSH {
    SetDCBrushColor(dc, color);
    GetStockObject(DC_BRUSH) as HBRUSH
}

unsafe fn fill(dc: HDC, bounds: &RECT, color: COLORREF) {
    FillRect(dc, bounds, brush(dc, color));
}

pub unsafe fn surface(parent: HWND, dc: HDC, collapsed: bool) {
    let mut bounds = RECT::default();
    if GetClientRect(parent, &mut bounds) == 0 {
        return;
    }
    if high_contrast() {
        FillRect(dc, &bounds, GetSysColorBrush(COLOR_WINDOW));
        return;
    }
    fill(dc, &bounds, CANVAS);
    let rail_right = if collapsed { 97 } else { 185 };
    let rail = RECT {
        right: bounds.right.min(rail_right),
        ..bounds
    };
    fill(dc, &rail, RAIL);
    let divider = RECT {
        left: rail.right.saturating_sub(1),
        ..rail
    };
    fill(dc, &divider, BORDER);
}

pub unsafe fn control_color(msg: u32, dc: HDC, control: HWND) -> Option<LRESULT> {
    if high_contrast() {
        return None;
    }
    let mut class = [0u16; 24];
    let len = GetClassNameW(control, class.as_mut_ptr(), class.len() as i32);
    let kind = String::from_utf16_lossy(&class[..len.max(0) as usize]);
    let background = if matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX) || kind == "Edit" {
        FIELD
    } else {
        CANVAS
    };
    let disabled = GetWindowLongW(control, GWL_STYLE) as u32 & WS_DISABLED != 0;
    SetTextColor(dc, if disabled { MUTED } else { TEXT });
    SetBkColor(dc, background);
    Some(brush(dc, background) as LRESULT)
}

pub unsafe fn draw_button(data: LPARAM, active: usize, collapsed: bool, accent: COLORREF) -> bool {
    if data == 0 {
        return false;
    }
    // WM_DRAWITEM supplies a DRAWITEMSTRUCT valid until this callback returns.
    let item = &*(data as *const DRAWITEMSTRUCT);
    if item.CtlType != ODT_BUTTON {
        return false;
    }
    let id = item.CtlID as usize;
    let nav = (100..109).contains(&id);
    let rail = nav || id == 110;
    let selected = nav && id == 100 + active;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let focused = item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0;
    let dc = item.hDC;
    let saved = SaveDC(dc);
    if saved == 0 {
        return false;
    }
    let system = high_contrast();
    let (bg, fg, outline) = if system {
        if selected || pressed {
            (
                GetSysColor(COLOR_HIGHLIGHT),
                GetSysColor(COLOR_HIGHLIGHTTEXT),
                GetSysColor(COLOR_HIGHLIGHTTEXT),
            )
        } else {
            (
                GetSysColor(COLOR_BTNFACE),
                GetSysColor(if disabled {
                    COLOR_GRAYTEXT
                } else {
                    COLOR_BTNTEXT
                }),
                GetSysColor(COLOR_BTNTEXT),
            )
        }
    } else {
        (
            if pressed {
                blend(RAIL, accent, 18)
            } else if selected {
                blend(RAIL, accent, 26)
            } else if rail {
                RAIL
            } else {
                PANEL
            },
            if disabled { MUTED } else { TEXT },
            if selected { accent } else { BORDER },
        )
    };
    fill(dc, &item.rcItem, bg);
    FrameRect(dc, &item.rcItem, brush(dc, outline));
    if selected && !system {
        let mark = RECT {
            left: item.rcItem.left + 2,
            right: item.rcItem.left + 5,
            top: item.rcItem.top + 4,
            bottom: item.rcItem.bottom - 4,
        };
        fill(dc, &mark, accent);
    }
    let mut caption = [0u16; 256];
    let len = if nav && collapsed {
        let short = ["HC", "CR", "RE", "SK", "SC", "MO", "IS", "PO", "SE"][id - 100];
        for (i, c) in short.encode_utf16().enumerate() {
            caption[i] = c;
        }
        2
    } else {
        GetWindowTextW(item.hwndItem, caption.as_mut_ptr(), caption.len() as i32)
    };
    let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
    SelectObject(
        dc,
        if font == 0 {
            GetStockObject(DEFAULT_GUI_FONT)
        } else {
            font as HGDIOBJ
        },
    );
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, fg);
    let mut text = item.rcItem;
    text.left += if rail && !collapsed { 12 } else { 5 };
    text.right -= 5;
    let align = if rail && !collapsed {
        DT_LEFT
    } else {
        DT_CENTER
    };
    if len > 0 && text.left < text.right {
        DrawTextW(
            dc,
            caption.as_ptr(),
            len,
            &mut text,
            align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }
    if focused {
        let rect = RECT {
            left: item.rcItem.left + 2,
            top: item.rcItem.top + 2,
            right: item.rcItem.right - 2,
            bottom: item.rcItem.bottom - 2,
        };
        FrameRect(dc, &rect, brush(dc, if system { fg } else { FOCUS }));
    }
    RestoreDC(dc, saved);
    true
}
