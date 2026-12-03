//! Native text for the Models and Skill Creator documents. Sizes are design pixels
//! at 96 DPI, not points. No font is installed and no smoothing preference is set.
use std::{cell::RefCell, collections::HashMap, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::*,
    UI::{Controls::EM_SETMARGINS, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Role {
    Heading,
    Section,
    Body,
    Code,
}
fn role(id: i32) -> Option<Role> {
    Some(match id {
        582 | 622 => Role::Heading,
        583 | 585 | 610 | 613 | 614 | 619 | 626 | 627 => Role::Section,
        579 | 606 | 620 | 628 => Role::Code,
        550..=585 | 600..=628 => Role::Body,
        _ => return None,
    })
}
struct Font {
    handle: HFONT,
    line: i32,
}
impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.handle);
        }
    }
}
thread_local! {static FONTS: RefCell<HashMap<(Role,i32),Font>> = RefCell::new(HashMap::new());}

unsafe fn make(role: Role, px: i32) -> Option<Font> {
    let name = if role == Role::Code {
        "Consolas"
    } else {
        "Segoe UI"
    };
    let weight = if matches!(role, Role::Heading | Role::Section) {
        FW_SEMIBOLD
    } else {
        FW_NORMAL
    };
    let handle = CreateFontW(
        -px,
        0,
        0,
        0,
        weight as _,
        0,
        0,
        0,
        DEFAULT_CHARSET as _,
        0,
        0,
        DEFAULT_QUALITY as _,
        0,
        crate::w(name).as_ptr(),
    );
    if handle.is_null() {
        return None;
    }
    let mut font = Font { handle, line: 0 };
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return None;
    }
    let old = SelectObject(dc, handle);
    let mut metrics = TEXTMETRICW::default();
    let ok = !old.is_null() && GetTextMetricsW(dc, &mut metrics) != 0;
    if !old.is_null() {
        SelectObject(dc, old);
    }
    DeleteDC(dc);
    font.line = metrics.tmHeight;
    ok.then_some(font)
}

unsafe fn fitted(role: Role, dpi: u32, available: i32) -> Option<HFONT> {
    let dip = match role {
        Role::Heading => 22,
        Role::Section => 15,
        _ => 14,
    };
    let ideal = crate::dpi::scale(dip, dpi).clamp(9, 96);
    FONTS.with_borrow_mut(|fonts| {
        for px in (9..=ideal.min(available.max(9))).rev() {
            let font = match fonts.entry((role, px)) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => e.insert(make(role, px)?),
            };
            if font.line <= available || px == 9 {
                return Some(font.handle);
            }
        }
        None
    })
}

/// Measure at the intended role size, before the layout has assigned a height.
pub(crate) unsafe fn design_font(id: i32, dpi: u32) -> Option<HFONT> {
    fitted(role(id)?, dpi, i32::MAX)
}

/// Called with the final physical control height, including on a DPI transition.
/// WM_SETFONT does not recreate the HWND, move the caret or replace its UTF-16 text.
/// Fonts are borrowed by controls; keep them alive for the UI thread's lifetime.
pub(crate) unsafe fn apply(hwnd: HWND, id: i32, height: i32) {
    let Some(role) = role(id) else {
        return;
    };
    let dpi = crate::dpi::window_dpi(hwnd);
    let inset = match id {
        551 | 553 | 555 | 557 | 559 | 561 | 563 | 565 | 567 | 569 | 571 | 602 | 604 => 4,
        _ => 0,
    };
    let Some(font) = fitted(role, dpi, height - inset) else {
        return;
    };
    if SendMessageW(hwnd, WM_GETFONT, 0, 0) != font as isize {
        SendMessageW(hwnd, WM_SETFONT, font as _, 1);
        if matches!(id, 579 | 584 | 606 | 609 | 620 | 628) {
            let pad = crate::dpi::scale(8, dpi) as isize;
            SendMessageW(hwnd, EM_SETMARGINS, 3, pad | (pad << 16));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn document_metrics_match_roles_at_96_and_120_and_fit_dense_rows() {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            for (dpi, body, heading) in [(96, 14, 22), (120, 18, 28)] {
                for (id, px, face) in [
                    (620, body, "Consolas"),
                    (579, body, "Consolas"),
                    (584, body, "Segoe UI"),
                    (622, heading, "Segoe UI"),
                ] {
                    let role = role(id).unwrap();
                    let f = fitted(role, dpi, 72).unwrap();
                    assert_eq!(Some(f), fitted(role, dpi, 72));
                    let old = SelectObject(dc, f);
                    let mut name = [0u16; 32];
                    let n = GetTextFaceW(dc, 32, name.as_mut_ptr());
                    assert!(n > 0);
                    assert_eq!(
                        String::from_utf16_lossy(
                            &name[..name.iter().position(|&c| c == 0).unwrap()]
                        ),
                        face
                    );
                    let mut tm = TEXTMETRICW::default();
                    assert_ne!(GetTextMetricsW(dc, &mut tm), 0);
                    assert_eq!(tm.tmHeight - tm.tmInternalLeading, px);
                    SelectObject(dc, old);
                }
                let old = SelectObject(dc, fitted(Role::Body, dpi, 18).unwrap());
                let mut tm = TEXTMETRICW::default();
                assert_ne!(GetTextMetricsW(dc, &mut tm), 0);
                assert!(tm.tmHeight <= 18);
                SelectObject(dc, old);
            }
            DeleteDC(dc);
        }
    }
}

pub(crate) fn owns(id: i32) -> bool {
    role(id).is_some()
}
