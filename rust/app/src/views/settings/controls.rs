//! Native hue control and exact-width trackbar routing for Settings.
use super::{
    super::{create_ctrl, lbl, set_text},
    Tint,
};
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Controls::*, WindowsAndMessaging::*},
};

const ID_HUE: i32 = 769;
const ID_HUE_VALUE: usize = 770;
// CommCtrl.h defines TBM_GETPOS as WM_USER; windows-sys does not export it.
const TBM_GETPOS: u32 = WM_USER;

thread_local! { static PREVIEW_DIRTY: Cell<bool> = const { Cell::new(false) }; }

pub(super) unsafe fn render(parent: HWND, tint: Tint) {
    PREVIEW_DIRTY.set(false);
    let classes = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES,
    };
    if InitCommonControlsEx(&classes) == 0 {
        lbl(parent, "Custom hue is unavailable.", 195, 212, 335, 22, 768);
        return;
    }
    lbl(parent, "Custom &hue:", 195, 214, 85, 21, 768);
    let slider = create_ctrl(
        parent,
        "msctls_trackbar32",
        "Custom hue",
        WS_TABSTOP | TBS_NOTICKS,
        0,
        285,
        208,
        275,
        26,
        ID_HUE as usize,
    );
    if slider.is_null() {
        return;
    }
    SendMessageW(slider, TBM_SETRANGEMAX, 0, 360);
    SendMessageW(slider, TBM_SETLINESIZE, 0, 1);
    SendMessageW(slider, TBM_SETPAGESIZE, 0, 30);
    lbl(parent, "", 571, 214, 207, 21, ID_HUE_VALUE);
    sync(parent, tint, true);
}

pub(super) fn cancel_preview() {
    PREVIEW_DIRTY.set(false);
}

pub(super) fn should_persist(preview: bool, changed: bool) -> bool {
    if preview {
        if changed {
            PREVIEW_DIRTY.set(true);
        }
        false
    } else {
        let dirty = PREVIEW_DIRTY.replace(false);
        dirty || changed
    }
}

pub(super) unsafe fn sync(parent: HWND, tint: Tint, reposition: bool) {
    let slider = GetDlgItem(parent, ID_HUE);
    if slider.is_null() {
        return;
    }
    if reposition {
        SendMessageW(slider, TBM_SETPOS, 1, tint.hue() as isize);
    }
    let label = if tint.index().is_some() {
        "Preset"
    } else {
        "Custom"
    };
    set_text(
        parent,
        ID_HUE_VALUE,
        &format!("{label} · {}", tint.color_label()),
    );
}

pub(super) unsafe fn hue_scroll(parent: HWND, control: HWND, command: u32) -> Option<(u64, bool)> {
    if control.is_null()
        || control != GetDlgItem(parent, ID_HUE)
        || IsWindowVisible(control) == 0
        || command > TB_ENDTRACK
    {
        return None;
    }
    let hue = u64::try_from(SendMessageW(control, TBM_GETPOS, 0, 0)).ok()?;
    (hue <= 360).then_some((hue, command == TB_THUMBTRACK))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_persists_once_on_commit_not_at_every_preview() {
        cancel_preview();
        assert!(!should_persist(true, true));
        assert!(!should_persist(true, false));
        assert!(should_persist(false, false));
        assert!(!should_persist(false, false));
        assert!(should_persist(false, true));
        assert!(!should_persist(true, true));
        cancel_preview();
        assert!(!should_persist(false, false));
    }
}
