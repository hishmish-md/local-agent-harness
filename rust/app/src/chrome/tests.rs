use super::*;
use std::ptr::{null, null_mut};

// Exercise the same WM_DRAWITEM painter as a real BUTTON, in an off-screen DC.
#[test]
fn rail_button_pixels_and_accessible_caption() {
    unsafe {
        if high_contrast() {
            return;
        } // The system palette takes precedence.
        let label = crate::w("Readiness");
        let button = CreateWindowExW(
            0,
            crate::w("BUTTON").as_ptr(),
            label.as_ptr(),
            BS_OWNERDRAW as u32,
            0,
            0,
            251,
            38,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!button.is_null());
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 251, 38);
        let old = SelectObject(dc, bitmap);
        let mut item = DRAWITEMSTRUCT {
            CtlType: ODT_BUTTON,
            CtlID: 102,
            hwndItem: button,
            hDC: dc,
            rcItem: RECT {
                left: 0,
                top: 0,
                right: 251,
                bottom: 38,
            },
            ..Default::default()
        };
        let render = |item: &DRAWITEMSTRUCT, active, collapsed| {
            assert!(draw_button(
                item as *const _ as LPARAM,
                active,
                collapsed,
                ACCENT
            ))
        };
        render(&item, 2, false);
        assert_eq!(
            GetPixel(dc, 210, 19),
            rgb(33, 29, 53),
            "selected background is 14% violet over rail"
        );
        assert_eq!(GetPixel(dc, 0, 0), RAIL, "rounded corner reveals rail");
        render(&item, 0, true);
        assert_eq!(
            GetPixel(dc, 10, 0),
            RAIL,
            "resting navigation has no border"
        );
        assert!(
            (115..136).any(|x| (10..28).any(|y| GetPixel(dc, x, y) != RAIL)),
            "collapsed navigation retains a visible label"
        );
        item.itemState = ODS_FOCUS;
        render(&item, 0, true);
        assert_eq!(GetPixel(dc, 20, 2), FOCUS);
        let mut text = [0; 32];
        let len = GetWindowTextW(button, text.as_mut_ptr(), 32);
        assert_eq!(String::from_utf16_lossy(&text[..len as usize]), "Readiness");
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        DestroyWindow(button);
    }
}
