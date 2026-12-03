//! Presentation adapter for app-owned popup HWNDs. No command or input routing.
use crate::{chrome, dpi};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Controls::*, WindowsAndMessaging::*},
};

/// Each popup owns two reusable fonts until its children are destroyed.
pub unsafe fn font(owner: HWND, heading: bool) -> HFONT {
    let key = crate::w(if heading {
        "Crew.Interior.Heading"
    } else {
        "Crew.Interior.Body"
    });
    let saved = GetPropW(owner, key.as_ptr());
    if !saved.is_null() {
        return saved;
    }
    let f = dpi::create_ui_font(
        dpi::window_dpi(owner),
        if heading { -18 } else { -14 },
        heading,
    );
    if !f.is_null() && SetPropW(owner, key.as_ptr(), f) != 0 {
        return f;
    }
    if !f.is_null() {
        DeleteObject(f);
    }
    GetStockObject(DEFAULT_GUI_FONT)
}

pub unsafe fn paint(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_NCDESTROY => {
            for name in ["Crew.Interior.Heading", "Crew.Interior.Body"] {
                let f = RemovePropW(h, crate::w(name).as_ptr());
                if !f.is_null() {
                    DeleteObject(f);
                }
            }
            None
        }
        WM_ERASEBKGND => {
            let dc = wp as HDC;
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let brush = if chrome::high_contrast() {
                GetSysColorBrush(COLOR_WINDOW)
            } else {
                SetDCBrushColor(dc, chrome::CANVAS);
                GetStockObject(DC_BRUSH)
            };
            FillRect(dc, &r, brush);
            Some(1)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => chrome::control_color(msg, wp as _, lp as _),
        WM_NOTIFY if lp != 0 => {
            let hdr = &*(lp as *const NMHDR);
            if hdr.code != NM_CUSTOMDRAW {
                return None;
            }
            let n = &*(lp as *const NMCUSTOMDRAW);
            if n.dwDrawStage != CDDS_PREPAINT || chrome::high_contrast() {
                return None;
            }
            // Only standard push buttons in these popups issue custom draw.
            let mut state = 0;
            for (from, to) in [
                (CDIS_SELECTED, ODS_SELECTED),
                (CDIS_DISABLED, ODS_DISABLED),
                (CDIS_FOCUS, ODS_FOCUS),
            ] {
                if n.uItemState & from != 0 {
                    state |= to;
                }
            }
            let item = DRAWITEMSTRUCT {
                CtlType: ODT_BUTTON,
                CtlID: 0,
                hwndItem: hdr.hwndFrom,
                itemState: state,
                hDC: n.hdc,
                rcItem: n.rc,
                ..Default::default()
            };
            chrome::draw_button(
                &item as *const _ as isize,
                usize::MAX,
                false,
                chrome::tint("violet"),
            )
            .then_some(CDRF_SKIPDEFAULT as isize)
        }
        _ => None,
    }
}

/// Classic checkbox rendering respects WM_CTLCOLORSTATIC; themed captions otherwise
/// use the light-theme black text on the application's dark background.
pub unsafe fn checkbox_style(child: HWND) {
    if !child.is_null() && !chrome::high_contrast() {
        let empty = [0u16];
        SetWindowTheme(child, empty.as_ptr(), empty.as_ptr());
    }
}

/// Place a logical-size popup on the owner's monitor, including negative origins.
pub unsafe fn bounds(owner: HWND, width: i32, height: i32) -> [i32; 4] {
    let mut anchor = RECT::default();
    GetWindowRect(owner, &mut anchor);
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        mi.rcWork = anchor;
    }
    let work = mi.rcWork;
    let d = dpi::window_dpi(owner);
    let w = dpi::scale(width, d).min((work.right - work.left).max(1));
    let h = dpi::scale(height, d).min((work.bottom - work.top).max(1));
    [
        ((anchor.left + anchor.right - w) / 2).clamp(work.left, (work.right - w).max(work.left)),
        ((anchor.top + anchor.bottom - h) / 2).clamp(work.top, (work.bottom - h).max(work.top)),
        w,
        h,
    ]
}
