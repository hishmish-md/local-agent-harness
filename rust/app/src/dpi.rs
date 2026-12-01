use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{
        CreateFontW, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
        FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HFONT, OUT_DEFAULT_PRECIS,
    },
};

pub const BASE_DPI: u32 = 96;
pub const MIN_WIDTH_96: i32 = 760;
pub const MIN_HEIGHT_96: i32 = 520;

#[link(name = "user32")]
extern "system" {
    fn GetDpiForWindow(hwnd: HWND) -> u32;
}

/// Return the live Win32 DPI for `hwnd`, falling back to `BASE_DPI` (96).
pub unsafe fn window_dpi(hwnd: HWND) -> u32 {
    if hwnd.is_null() {
        return BASE_DPI;
    }
    let d = GetDpiForWindow(hwnd);
    if d == 0 {
        BASE_DPI
    } else {
        d
    }
}

/// Scale a 96-DPI logical pixel value to `dpi`, rounding to nearest integer
/// and preserving sign (important for negative `CreateFontW` heights).
pub fn scale(px: i32, dpi: u32) -> i32 {
    let d = if dpi == 0 { BASE_DPI } else { dpi } as i64;
    let v = (px as i64) * d;
    let half = (BASE_DPI as i64) / 2;
    if v >= 0 {
        ((v + half) / (BASE_DPI as i64)) as i32
    } else {
        ((v - half) / (BASE_DPI as i64)) as i32
    }
}

#[allow(dead_code)]
pub unsafe fn scale_for(hwnd: HWND, px: i32) -> i32 {
    scale(px, window_dpi(hwnd))
}

/// Return scaled minimum window track dimensions for `dpi`.
pub fn min_track_size(dpi: u32) -> (i32, i32) {
    (scale(MIN_WIDTH_96, dpi), scale(MIN_HEIGHT_96, dpi))
}

/// Create a DPI-scaled Segoe UI font from a 96-DPI pixel height (e.g. -14).
#[allow(dead_code)]
pub unsafe fn create_ui_font(dpi: u32, height_96: i32, bold: bool) -> HFONT {
    let face: Vec<u16> = "Segoe UI".encode_utf16().chain(Some(0)).collect();
    let weight = if bold { FW_SEMIBOLD } else { FW_NORMAL } as i32;
    let h = scale(height_96, dpi);
    let font = CreateFontW(
        h,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        (DEFAULT_PITCH | FF_DONTCARE) as u32,
        face.as_ptr(),
    );
    if font.is_null() {
        null_mut()
    } else {
        font
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_handles_standard_windows_dpi_steps() {
        assert_eq!(scale(100, 96), 100);
        assert_eq!(scale(100, 120), 125);
        assert_eq!(scale(100, 144), 150);
        assert_eq!(scale(100, 192), 200);
        assert_eq!(scale(100, 0), 100);
    }

    #[test]
    fn scale_preserves_negative_font_heights() {
        assert_eq!(scale(-14, 96), -14);
        assert_eq!(scale(-14, 144), -21);
        assert_eq!(scale(-14, 192), -28);
    }

    #[test]
    fn min_track_size_scales_above_96_dpi() {
        assert_eq!(min_track_size(96), (760, 520));
        assert_eq!(min_track_size(144), (1140, 780));
        assert_eq!(min_track_size(192), (1520, 1040));
    }
}
