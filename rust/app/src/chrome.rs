//! Native Build 23 shell; painting never replaces or moves a control.
mod paint;
#[cfg(test)]
mod tests;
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

pub(crate) unsafe fn high_contrast() -> bool {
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

unsafe fn child_rect(parent: HWND, id: i32) -> Option<RECT> {
    let hwnd = GetDlgItem(parent, id);
    let mut rect = RECT::default();
    if hwnd.is_null() || GetWindowRect(hwnd, &mut rect) == 0 {
        return None;
    }
    MapWindowPoints(
        std::ptr::null_mut(),
        parent,
        (&mut rect as *mut RECT).cast(),
        2,
    );
    Some(rect)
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
    // Follow actual child geometry, including layout changes from other views.
    let nav = child_rect(parent, 100);
    let rail_right = nav.map_or(if collapsed { 82 } else { 276 }, |r| r.right + r.left + 1);
    let rail = RECT {
        right: bounds.right.min(rail_right),
        ..bounds
    };
    fill(dc, &rail, RAIL);
    let divider = RECT {
        left: rail.right.saturating_sub(1),
        ..rail
    };
    fill(dc, &divider, blend(RAIL, rgb(255, 255, 255), 7));
    let bar = RECT {
        left: rail.right,
        bottom: bounds.bottom.min(52),
        ..bounds
    };
    fill(dc, &bar, RAIL);
    crate::native_layout::paint_cards(parent,dc,collapsed);
    fill(
        dc,
        &RECT {
            top: bar.bottom - 1,
            ..bar
        },
        blend(RAIL, rgb(255, 255, 255), 7),
    );
    if !collapsed && nav.is_some_and(|r| r.top >= 58) {
        if let Some(toggle) =
            child_rect(parent, 110).filter(|r| r.top < 55 && r.right + 50 < rail.right)
        {
            let accent = crate::views::state::STATE.with(|s| {
                s.try_borrow()
                    .map_or(ACCENT, |s| crate::views::settings::active_accent(&s.prefs))
            });
            paint::brand(dc, toggle.right + 8, rail.right - 12, accent);
        }
    }
}

pub(crate) unsafe fn card(dc:HDC,r:RECT){ paint::rounded(dc,r,rgb(24,25,31),BORDER,11); }
pub unsafe fn control_color(msg: u32, dc: HDC, control: HWND) -> Option<LRESULT> {
    if high_contrast() {
        return None;
    }
    let mut class = [0u16; 24];
    let len = GetClassNameW(control, class.as_mut_ptr(), class.len() as i32);
    let kind = String::from_utf16_lossy(&class[..len.max(0) as usize]);
    let id=GetDlgCtrlID(control);
    let badge=matches!(id,615..=617|775|777|779);
    let background = if id==539 {rgb(10,11,15)}else if badge {match id{615=>rgb(74,32,37),616=>rgb(70,57,30),_=>rgb(25,63,55)}} else if matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX) || kind == "Edit" {
        FIELD
    } else if matches!(id,600..=621|623..=625|750..=772|774..=780) {rgb(24,25,31)} else {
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
    let selected = (active==2 && (465..=470).contains(&id) && crate::views::state::STATE.with(|s|s.try_borrow().is_ok_and(|v| (if v.readiness_category==1{v.readiness_cap_filter}else{0})==id-465))) || (nav && id == 100 + active) || (active==6 && (651..=653).contains(&id) && crate::views::state::STATE.with(|s|s.try_borrow().is_ok_and(|v| v.iso_filter==id-651)));
    let pressed = item.itemState & ODS_SELECTED != 0;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let focused = item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0;
    let dc = item.hDC;
    let saved = SaveDC(dc);
    if saved == 0 {
        return false;
    }
    let system = high_contrast();
    let hot = rail && paint::track_hover(item.hwndItem);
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
                blend(RAIL, accent, 14)
            } else if id == 110 && hot {
                PANEL
            } else if hot {
                blend(RAIL, rgb(255, 255, 255), 4)
            } else if rail {
                RAIL
            } else {
                PANEL
            },
            if disabled || (nav && !selected && !hot) {
                MUTED
            } else {
                TEXT
            },
            if selected {
                blend(
                    blend(RAIL, accent, 14),
                    blend(accent, rgb(255, 255, 255), 16),
                    46,
                )
            } else if id == 110 && hot {
                blend(PANEL, rgb(255, 255, 255), 7)
            } else if nav {
                RAIL
            } else {
                BORDER
            },
        )
    };
    let r = item.rcItem;
    fill(
        dc,
        &r,
        if system {
            GetSysColor(COLOR_BTNFACE)
        } else if rail || (200..=204).contains(&id) {
            RAIL
        } else {
            CANVAS
        },
    );
    paint::rounded(
        dc,
        r,
        bg,
        if rail && !system && !selected && !(id == 110 && hot) {
            bg
        } else {
            outline
        },
        6,
    );
    SetBkMode(dc, TRANSPARENT as i32);
    let mut text = r;
    let mut caption = [0u16; 256];
    let len = if id==crate::roster::ADD as usize && collapsed {caption[0]='+' as u16;1}else{GetWindowTextW(item.hwndItem, caption.as_mut_ptr(), caption.len() as i32)};
    let center = (r.top + r.bottom) / 2;
    let icon_only =
        rail && (collapsed || r.right - r.left < 90 || (id == 110 && r.right - r.left < 115));
    if rail {
        let x = if icon_only {
            (r.left + r.right - 18) / 2
        } else {
            r.left + 11
        };
        if nav {
            // Use the caption initial instead of a bundled decorative icon.
            if icon_only && len > 0 {
                paint::label(dc, &caption[..1], r, 14, 600, fg, DT_CENTER);
            }
        } else {
            for y in [-5, 0, 5] {
                fill(
                    dc,
                    &RECT {
                        left: x + 2,
                        right: x + 16,
                        top: center + y,
                        bottom: center + y + 2,
                    },
                    fg,
                );
            }
        }
        text.left = x + 28;
        text.right -= 11;
        if !system && !icon_only && (103..=105).contains(&id) && text.right - text.left >= 175 {
            let tag = RECT {
                left: text.right - 68,
                right: text.right,
                top: center - 8,
                bottom: center + 8,
            };
            paint::rounded(dc, tag, PANEL, blend(PANEL, rgb(255, 255, 255), 7), 8);
            paint::label(
                dc,
                &"(in progress)".encode_utf16().collect::<Vec<_>>(),
                tag,
                10,
                600,
                rgb(108, 116, 134),
                DT_CENTER,
            );
            text.right = tag.left - 6;
        }
    } else {
        text.left += 3;
        text.right -= 3;
    }
    if crate::document_type::owns(id as i32) && len > 0 {
        // Match the actual native control font instead of creating a fixed 14px face.
        let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
        if font != 0 { SelectObject(dc, font as _); }
        SetTextColor(dc, fg);
        DrawTextW(dc, caption.as_ptr(), len, &mut text, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    } else if !icon_only && text.right > text.left && len > 0 {
        paint::label(
            dc,
            &caption[..len as usize],
            text,
            if rail { 13 } else { 14 },
            if rail { 500 } else { 400 },
            fg,
            if rail { DT_LEFT } else { DT_CENTER },
        );
    }
    if focused {
        let rect = RECT {
            left: item.rcItem.left + 2,
            top: item.rcItem.top + 2,
            right: item.rcItem.right - 2,
            bottom: item.rcItem.bottom - 2,
        };
        let ring = brush(dc, if system { fg } else { FOCUS });
        FrameRect(dc, &rect, ring);
        if rail {
            let inner = RECT {left: rect.left + 1, top: rect.top + 1, right: rect.right - 1, bottom: rect.bottom - 1};
            FrameRect(dc, &inner, ring);
        }
    }
    RestoreDC(dc, saved);
    true
}
