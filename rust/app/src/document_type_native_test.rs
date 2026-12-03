#[test]
fn command_pane_uses_readable_native_font_without_losing_selection() {
    use windows_sys::Win32::{
        Graphics::Gdi::{GetObjectW, LOGFONTW},
        UI::WindowsAndMessaging::{HWND_MESSAGE, WM_GETFONT},
    };
    unsafe {
        let parent = CreateWindowExW(
            0,
            crate::w("STATIC").as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            640,
            400,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            std::ptr::null(),
        );
        assert!(!parent.is_null());
        crate::views::models::render(parent);
        let edit = GetDlgItem(parent, 620);
        assert!(!edit.is_null());
        crate::views::set_text(parent, 620, "Δ東京");
        SendMessageW(edit, 0xb1, 0, 3); // EM_SETSEL
        let rect = child_rect(parent, edit).unwrap();
        place(parent, edit, rect, Sizing::Scrollable);
        let mut lf = LOGFONTW::default();
        assert_ne!(
            GetObjectW(
                SendMessageW(edit, WM_GETFONT, 0, 0) as _,
                size_of::<LOGFONTW>() as _,
                (&mut lf as *mut LOGFONTW).cast()
            ),
            0
        );
        assert_eq!(
            lf.lfHeight,
            crate::dpi::scale(-14, crate::dpi::window_dpi(edit))
        );
        assert_ne!(
            GetWindowLongW(edit, GWL_STYLE) & crate::views::ES_READONLY as i32,
            0
        );
        assert_ne!(GetWindowLongW(edit, GWL_STYLE) as u32 & WS_TABSTOP, 0);
        assert_eq!(crate::views::get_text(parent, 620), "Δ東京");
        assert_eq!(SendMessageW(edit, 0xb0, 0, 0), 3 << 16); // EM_GETSEL
        crate::views::destroy_owned();
        DestroyWindow(parent);
    }
}
