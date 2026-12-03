//! Home's GDI surfaces. All interactive elements remain native child HWNDs.
use std::{cell::Cell, mem::size_of};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Accessibility::HIGHCONTRASTW, Controls::*, WindowsAndMessaging::*},
};
pub(crate) struct Card {
    pub id: usize,
    pub title: &'static str,
    pub status: &'static str,
    pub body: &'static str,
    pub action: &'static str,
}
pub(crate) const CARDS:[Card;6]=[Card{id:425,title:"Simulated Crew Runs",status:"Demo only",body:"Watch simulated agent steps, pending stop acknowledgments, and local run logs.",action:"Open Crew Runs"},
Card{id:412,title:"First-Run Readiness",status:"Connected · Local UI",body:"Inspect inert-first-run-v1 status, consent invariants, and the 6 milestone gates.",action:"Open Readiness"},
Card{id:413,title:"Models & Manifest Pin",status:"Connected · Local UI",body:"Exercise fail-closed SHA-256 manifest policy checks offline; live Gemma E2B is blocked.",action:"Open Models"},
Card{id:415,title:"Browser & Isolation",status:"Offline CLI",body:"Review all 21 offline scenarios (5 normal demo + 16 browser fixture) and CLI runners.",action:"Open Isolation"},
Card{id:416,title:"Portable Pack & Diagnostics",status:"Offline CLI",body:"Generate sanitized offline Python CLI commands for staging, verification, and diagnostics.",action:"Open Portable Pack"},
Card{id:414,title:"Skills & Skill Creator",status:"Unavailable (in progress)",body:"Draft and validate declarative skills locally; live recorder and replay remain unbuilt.",action:"Open Skills"}];
#[derive(Clone, Copy)]
pub(crate) enum Font {
    Hero,
    Body,
    Title,
    Small,
}
struct Fonts([HFONT; 4]);
impl Drop for Fonts {
    fn drop(&mut self) {
        for h in self.0 {
            unsafe {
                DeleteObject(h as _);
            }
        }
    }
}
unsafe fn make_font(name: &str, size: i32, weight: i32) -> HFONT {
    CreateFontW(
        -size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as _,
        0,
        0,
        CLEARTYPE_QUALITY as _,
        0,
        crate::w(name).as_ptr(),
    )
}
thread_local! {static FONTS:Fonts=unsafe{Fonts([make_font("Georgia",40,400),make_font("Segoe UI",14,400),make_font("Segoe UI",16,600),make_font("Segoe UI",12,500)])};static PANELS:Cell<(Box4,Box4,i32)>=const{Cell::new(((0,0,0,0),(0,0,0,0),0))};}
pub(crate) fn font(f: Font) -> HFONT {
    FONTS.with(|fonts| fonts.0[f as usize])
}
thread_local! {static CUTS:Cell<[i32;6]>=const{Cell::new([0;6])};}
pub(crate) fn card_clip(i: usize, cut: i32) {
    let mut cuts = CUTS.get();
    cuts[i] = cut;
    CUTS.set(cuts);
}
type Box4 = (i32, i32, i32, i32);
pub(crate) fn panels(hero: Box4, chat: Box4, top: i32) {
    PANELS.set((hero, chat, top));
}
fn rect((x, y, w, h): Box4) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
const fn color(rgb: u32) -> u32 {
    ((rgb & 255) << 16) | (rgb & 0xff00) | (rgb >> 16)
}
unsafe fn hc() -> bool {
    let mut info = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as _,
        ..Default::default()
    };
    SystemParametersInfoW(
        SPI_GETHIGHCONTRAST,
        info.cbSize,
        (&mut info as *mut HIGHCONTRASTW).cast(),
        0,
    ) != 0
        && info.dwFlags & 1 != 0
}
unsafe fn rounded(dc: HDC, r: RECT, fill: u32, line: u32, radius: i32) {
    SelectObject(dc, GetStockObject(DC_BRUSH));
    SetDCBrushColor(dc, fill);
    SelectObject(dc, GetStockObject(DC_PEN));
    SetDCPenColor(dc, line);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
}
unsafe fn text(dc: HDC, s: &str, r: RECT, f: Font, color: u32, style: u32) {
    SelectObject(dc, font(f) as _);
    SetTextColor(dc, color);
    let mut r = r;
    let mut data = crate::w(s);
    DrawTextW(dc, data.as_mut_ptr(), -1, &mut r, style | DT_NOPREFIX);
}
unsafe fn system_or(system: bool, index: SYS_COLOR_INDEX, rgb: u32) -> u32 {
    if system {
        GetSysColor(index)
    } else {
        color(rgb)
    }
}
pub(crate) unsafe fn greeting_height(hwnd: HWND, width: i32) -> i32 {
    let dc = GetDC(hwnd);
    if dc.is_null() {
        return 145;
    }
    let mut words = crate::w(&crate::views::get_text(hwnd, 400));
    let prev = SelectObject(dc, font(Font::Hero) as _);
    let mut bounds = rect((0, 0, width, 0));
    DrawTextW(
        dc,
        words.as_mut_ptr(),
        -1,
        &mut bounds,
        DT_WORDBREAK | DT_CALCRECT | DT_NOPREFIX,
    );
    SelectObject(dc, prev);
    ReleaseDC(hwnd, dc);
    bounds.bottom.max(48) + 2
}
pub(crate) unsafe fn background(hwnd: HWND, dc: HDC) {
    if GetDlgItem(hwnd, 448).is_null() || hc() {
        return;
    }
    let (hero, chat, top) = PANELS.get();
    let saved = SaveDC(dc);
    if saved == 0 {
        return;
    }
    let mut client = RECT::default();
    GetClientRect(hwnd, &mut client);
    IntersectClipRect(dc, 0, top, client.right, client.bottom);
    // Sample the CSS radial tint in document coordinates, independent of scroll.
    let (x, y, w, h) = hero;

    let (accent, minimal) = crate::views::state::STATE.with(|state| {
        state
            .try_borrow()
            .map(|s| {
                (
                    crate::views::settings::active_accent(&s.prefs),
                    s.prefs.backdrop_mode == "minimal",
                )
            })
            .unwrap_or((crate::chrome::tint("violet"), false))
    });
    if y + h > top && !minimal && w > 0 && h > 0 {
        // The CSS approximation is a grid of solid ten-pixel tiles. Upload
        // the same samples together rather than painting the grid cell by cell.
        let (cols, rows) = ((w + 9) / 10, (h + 9) / 10);
        let mut pixels = Vec::with_capacity((cols * rows) as usize);
        for iy in (0..h).step_by(10) {
            for ix in (0..w).step_by(10) {
                let nx = (ix as f32 / w as f32 - 0.16) / 0.84;
                let ny = (iy as f32 / h as f32 - 0.45) / 0.72;
                let a = (1.0 - (nx * nx + ny * ny).sqrt()).max(0.0) * 0.15;
                let ch = |b: f32, t: u32| (b + (t as f32 - b) * a).round() as u32;
                pixels.push((ch(17., accent & 255) << 16)
                    | (ch(18., (accent >> 8) & 255) << 8) | ch(22., (accent >> 16) & 255));
            }
        }
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _, biWidth: cols, biHeight: -rows,
            biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..Default::default()
        }, ..Default::default() };
        let clip = SaveDC(dc);
        if clip != 0 {
            IntersectClipRect(dc, x, y, x + w, y + h);
            SetStretchBltMode(dc, COLORONCOLOR);
            StretchDIBits(dc, x, y, cols * 10, rows * 10, 0, 0, cols, rows,
                pixels.as_ptr().cast(), &info, DIB_RGB_COLORS, SRCCOPY);
            RestoreDC(dc, clip);
        }
    }
    rounded(dc, rect(chat), color(0x17191f), color(0x363946), 12);
    RestoreDC(dc, saved);
}
pub(crate) unsafe fn colors(hwnd: HWND, msg: u32, dc: HDC, h: HWND) -> Option<LRESULT> {
    if GetDlgItem(hwnd, 448).is_null() || hc() {
        return None;
    }
    let id = GetDlgCtrlID(h);
    if matches!(id, 400 | 401 | 424 | 423 | 426 | 427 | 428) && msg == WM_CTLCOLORSTATIC {
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(
            dc,
            color(match id {
                400 => 0xeef0f6,
                423 => 0xf0b84c,
                _ => 0xb4bac7,
            }),
        );
        return Some(GetStockObject(NULL_BRUSH) as _);
    }
    if matches!(id, 407 | 408 | 419) && matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC) {
        SetBkColor(dc, color(0x090a0d));
        SetTextColor(dc, color(0xeef0f6));
        SetDCBrushColor(dc, color(0x090a0d));
        return Some(GetStockObject(DC_BRUSH) as _);
    }
    None
}
pub(crate) unsafe fn draw(hwnd: HWND, lp: LPARAM, accent: u32) -> bool {
    if lp == 0 || GetDlgItem(hwnd, 448).is_null() {
        return false;
    }
    let item = &*(lp as *const DRAWITEMSTRUCT);
    let id = item.CtlID as usize;
    if item.CtlType != ODT_BUTTON || !(400..=425).contains(&id) {
        return false;
    }
    let dc = item.hDC;
    let saved = SaveDC(dc);
    if saved == 0 {
        return false;
    }
    let system = hc();
    let mut r = item.rcItem;
    if let Some(i) = CARDS.iter().position(|card| card.id == id) {
        let cut = CUTS.get()[i];
        OffsetViewportOrgEx(dc, 0, -cut, std::ptr::null_mut());
        r.bottom += cut;
    }
    let w = r.right;
    let h = r.bottom;
    let surface = system_or(system, COLOR_BTNFACE, 0x17191f);
    let edge = system_or(system, COLOR_BTNSHADOW, 0x363946);
    let pressed = item.itemState & ODS_SELECTED != 0;
    let panel = if pressed {
        system_or(system, COLOR_HIGHLIGHT, 0x352d48)
    } else {
        system_or(system, COLOR_BTNFACE, 0x1a1e29)
    };
    let fg = system_or(
        system,
        if pressed {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_BTNTEXT
        },
        0xeef0f6,
    );
    let muted = system_or(system, COLOR_BTNTEXT, 0xb4bac7);
    SetBkMode(dc, TRANSPARENT as _);
    let center = DT_SINGLELINE | DT_CENTER | DT_VCENTER;
    if let Some(card) = CARDS.iter().find(|c| c.id == id) {
        SetDCBrushColor(dc, system_or(system, COLOR_WINDOW, 0x111216));
        FillRect(dc, &r, GetStockObject(DC_BRUSH) as _);
        rounded(dc, r, if pressed { panel } else { surface }, edge, 12);
        text(
            dc,
            card.title,
            rect((18, 16, w - 36, 44)),
            Font::Title,
            fg,
            DT_WORDBREAK,
        );
        let (bg, ink) = match id {
            425 => (0x302818, 0xf3bd50),
            412 | 413 => (0x152b25, 0x4cdda4),
            415 | 416 => (0x142b39, 0x67ccfa),
            _ => (0x341f25, 0xf58998),
        };
        let bw = ((card.status.chars().count() as i32) * 7 + 18).min(w - 36);
        let badge = rect((18, 63, bw, 22));
        rounded(dc, badge, system_or(system, COLOR_BTNFACE, bg), edge, 10);
        text(
            dc,
            card.status,
            badge,
            Font::Small,
            system_or(system, COLOR_BTNTEXT, ink),
            center,
        );
        text(
            dc,
            card.body,
            rect((18, 94, w - 36, h - 151)),
            Font::Body,
            muted,
            DT_WORDBREAK,
        );
        let cta = rect((18, h - 51, w - 36, 33));
        rounded(dc, cta, panel, edge, 5);
        text(dc, card.action, cta, Font::Body, fg, center);
    } else {
        let primary = id == 409 || id == 420;
        let fill = if primary && !system && !pressed {
            accent
        } else {
            panel
        };
        rounded(
            dc,
            r,
            fill,
            edge,
            if (404..=406).contains(&id) { 14 } else { 6 },
        );
        let s = crate::views::get_text(hwnd, id);
        let fg = if item.itemState & ODS_DISABLED != 0 {
            system_or(system, COLOR_GRAYTEXT, 0x969dab)
        } else {
            fg
        };
        let chip = (404..=406).contains(&id);
        let mut tr = rect((6, 0, w - 12, h));
        let f = if chip { Font::Small } else { Font::Body };
        let style = if chip {
            DT_CENTER | DT_WORDBREAK
        } else {
            center
        };
        if chip {
            SelectObject(dc, font(f) as _);
            let mut measured = tr;
            let mut data = crate::w(&s);
            DrawTextW(
                dc,
                data.as_mut_ptr(),
                -1,
                &mut measured,
                style | DT_CALCRECT | DT_NOPREFIX,
            );
            tr.top = ((h - measured.bottom) / 2).max(0);
        }
        text(dc, &s, tr, f, fg, style);
    }
    if item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0 {
        let mut focus = r;
        InflateRect(&mut focus, -3, -3);
        DrawFocusRect(dc, &focus);
    }
    RestoreDC(dc, saved);
    true
}
