//! Retained Win32 document cards. Text is the real source for both MSAA and painting.
use super::isolation::{self, OutcomeFilter};
use super::{create_ctrl, set_text};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Controls::*, WindowsAndMessaging::*},
};
thread_local! {static GEOMETRY:std::cell::RefCell<[(i32,i32);47]>=const{std::cell::RefCell::new([(0,0);47])};}
pub fn remember(id: i32, y: i32, h: i32) {
    if (650..=696).contains(&id) {
        GEOMETRY.with(|v| v.borrow_mut()[(id - 650) as usize] = (y, h));
    }
}
pub fn original(id: i32) -> Option<(i32, i32)> {
    (650..=696)
        .contains(&id)
        .then(|| GEOMETRY.with(|v| v.borrow()[(id - 650) as usize]))
}
#[repr(usize)]
#[derive(Clone, Copy)]
pub(super) enum Font {
    Heading,
    Title,
    Body,
    Small,
    Code,
}
struct Fonts([HFONT; 5]);
impl Drop for Fonts {
    fn drop(&mut self) {
        for h in self.0 {
            unsafe {
                DeleteObject(h as _);
            }
        }
    }
}
thread_local! {static FONTS:Fonts=Fonts([(22,600,"Segoe UI"),(15,600,"Segoe UI"),(13,400,"Segoe UI"),(12,500,"Segoe UI"),(12,400,"Consolas")].map(|(px,weight,name)|unsafe{CreateFontW(-px,0,0,0,weight,0,0,0,DEFAULT_CHARSET as _,0,0,CLEARTYPE_QUALITY as _,0,crate::w(name).as_ptr())}));}
pub(super) fn font(f: Font) -> HFONT {
    FONTS.with(|v| v.0[f as usize])
}
/// Preserve the native clipboard, accessibility and high-contrast paths.
pub(super) unsafe fn pane(control: HWND, face: Font) {
    SendMessageW(control, WM_SETFONT, font(face) as _, 0);
    let pad = crate::dpi::scale_for(control, 8) as isize;
    SendMessageW(control, EM_SETMARGINS, 3, pad | (pad << 16));
    super::home::tab_exit::install(control);
}
pub unsafe fn height(parent: HWND, id: i32, width: i32) -> i32 {
    let dc = GetDC(parent);
    let save = SaveDC(dc);
    let title = super::get_text(parent, id as _);
    let mut parts = title.lines();

    let measure = |s: &str, f| {
        SelectObject(dc, font(f) as _);
        let mut r = RECT {
            left: 0,
            top: 0,
            right: width - 38,
            bottom: 0,
        };
        DrawTextW(
            dc,
            crate::w(s).as_ptr(),
            -1,
            &mut r,
            DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT,
        );
        r.bottom
    };
    let th = measure(parts.next().unwrap_or(""), Font::Title);
    let body = parts.nth(2).unwrap_or("");
    let bh = measure(body, Font::Body);
    RestoreDC(dc, save);
    ReleaseDC(parent, dc);
    19 + th + 12 + 36 + 37 + bh + 19
}
const SS_OWNERDRAW: u32 = 0x000d;
const BOUNDARIES:[(&str,&str);4]=[
 ("Single-Target Grounding","Approved target count must equal 1; sibling controls are verified unchanged via read-back."),
 ("Explicit Session Consent","No browser dispatch occurs without explicit session consent; revoking consent halts queued steps."),
 ("Fail-Closed Disconnects","Worker loss or unconfirmed dispatch surfaces unknown/error state rather than faking completion."),
 ("Disconnected OS Guest","Disposable headless guest VM/container isolation remains in progress (stubbed).")];
pub unsafe fn create(parent: HWND) {
    for (i, (title, note)) in BOUNDARIES.iter().enumerate() {
        create_ctrl(
            parent,
            "STATIC",
            &format!("{title}\n{note}"),
            SS_OWNERDRAW,
            0,
            195,
            150,
            264,
            134,
            663 + i,
        );
    }
    for i in 0..21 {
        create_ctrl(
            parent,
            "STATIC",
            "",
            SS_OWNERDRAW,
            0,
            195,
            150,
            264,
            220,
            670 + i,
        );
    }
    create_ctrl(
        parent,
        "SCROLLBAR",
        "Isolation scroll",
        SBS_VERT as u32,
        0,
        195,
        150,
        16,
        100,
        691,
    );
    create_ctrl(
        parent,
        "STATIC",
        "Browser && Isolation",
        0,
        0,
        195,
        150,
        430,
        30,
        662,
    );
    create_ctrl(
        parent,
        "STATIC",
        "Sandbox boundaries, failure mode scenarios, and diagnostic CLI commands.",
        0,
        0,
        195,
        150,
        520,
        20,
        667,
    );

    super::lbl(
        parent,
        "Offline Scenario Runner CLI",
        195,
        150,
        400,
        32,
        692,
    );
    let commands = [
        "python -B -m apps.employee_preview --demo",
        "python -B -m apps.employee_preview --scenario all --json",
        "python -B -m apps.employee_preview --browser-fixture --scenario all --json",
    ].join("\n");
    pane(super::edit_multi(parent, &commands, 195, 150, 500, 100, 693, true), Font::Code);
    super::lbl(
        parent,
        "Fixture only · no live browser or guest",
        195,
        150,
        270,
        24,
        696,
    );
    for (id, f) in [
        (662, Font::Heading),
        (667, Font::Body),
        (692, Font::Title),
        (696, Font::Small),
    ] {
        SendMessageW(GetDlgItem(parent, id), WM_SETFONT, font(f) as _, 0);
    }
}
pub unsafe fn refresh(parent: HWND, suite: usize, outcome: OutcomeFilter) {
    let entries = isolation::collect_scenarios(suite, outcome);
    for i in 0..21 {
        let id = 670 + i;
        if let Some(s) = entries.get(i) {
            set_text(
                parent,
                id,
                &format!(
                    "{}\n{} · {}\n{}\n{}",
                    s.title, s.suite, s.category, s.id, s.note
                ),
            );
        }
        ShowWindow(
            GetDlgItem(parent, id as _),
            if i < entries.len() {
                SW_SHOWNA
            } else {
                SW_HIDE
            },
        );
    }
}
pub unsafe fn draw(lp: LPARAM) -> bool {
    if lp == 0 {
        return false;
    }
    let d = &*(lp as *const DRAWITEMSTRUCT);
    let id = d.CtlID;
    if d.CtlType != ODT_STATIC || !matches!(id,450|460..=464|471..=492|510|516..=525|536|663..=666|670..=690) {
        return false;
    }
    let dc = d.hDC;
    let saved = SaveDC(dc);
    if saved == 0 {
        return false;
    }
    let hc = crate::chrome::high_contrast();
    let c = |r: u32, g: u32, b: u32| r | (g << 8) | (b << 16);
    let color = |i, rgb| if hc { GetSysColor(i) } else { rgb };
    let bg = color(COLOR_WINDOW, c(23, 25, 31));
    let fg = color(COLOR_WINDOWTEXT, c(238, 240, 246));
    let muted = color(COLOR_WINDOWTEXT, c(172, 180, 196));
    let edge = color(COLOR_WINDOWFRAME, c(39, 41, 47));
    let r = d.rcItem;
    let box_at = |a: RECT, fill, line, radius| {
        SelectObject(dc, GetStockObject(DC_PEN));
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SetDCPenColor(dc, line);
        SetDCBrushColor(dc, fill);
        RoundRect(dc, a.left, a.top, a.right, a.bottom, radius, radius);
    };
    box_at(r, bg, edge, 24);
    SetBkMode(dc, TRANSPARENT as _);
    let text = super::get_text(GetParent(d.hwndItem), id as _);
    let text=if (460..=492).contains(&id) {text.replace("&&","&")}else{text};
    let mut fields = text.lines();
    let title = fields.next().unwrap_or("");
    let mut y = 19;
    let width = r.right - 38;

    let line = |s: &str, f: Font, t: i32, l: i32, w: i32, ink: u32| {
        SelectObject(dc, font(f) as _);
        let data = crate::w(s);
        let mut rect = RECT {
            left: l,
            top: t,
            right: l + w,
            bottom: t,
        };
        let flags = DT_WORDBREAK | DT_NOPREFIX;
        DrawTextW(dc, data.as_ptr(), -1, &mut rect, flags | DT_CALCRECT);
        let h = rect.bottom - t;
        rect.right = l + w;
        SetTextColor(dc, ink);
        DrawTextW(dc, data.as_ptr(), -1, &mut rect, flags);
        h
    };
    if id == 450 || id==510 {
        line(title, Font::Body, 14, 16, width, muted);
        RestoreDC(dc, saved);
        return true;
    }
    if (460..=492).contains(&id) || (516..=525).contains(&id) || id==536 {
        if id == 464 {
            line(title, Font::Title, 19, 19, width, fg);
            box_at(
                RECT {
                    left: 19,
                    top: 54,
                    right: r.right - 19,
                    bottom: r.bottom - 19,
                },
                color(COLOR_WINDOW, c(10, 11, 15)),
                edge,
                10,
            );
            let body = fields.collect::<Vec<_>>().join("\n");
            line(&body, Font::Code, 67, 34, width - 30, muted);
        } else {
            let badge = fields.next().unwrap_or("");
            let measure = |s: &str, f| {
                SelectObject(dc, font(f) as _);
                let mut rect = RECT::default();
                DrawTextW(
                    dc,
                    crate::w(s).as_ptr(),
                    -1,
                    &mut rect,
                    DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
                );
                rect.right
            };
            let tw = measure(title, Font::Title);
            let bw = measure(badge, Font::Small) + 16;
            let h = line(title, Font::Title, y, 19, width, fg);
            let bx = if tw + 10 + bw <= width {
                19 + tw + 10
            } else {
                y += h + 8;
                19
            };
            let tone = if id == 460 {
                c(241, 186, 64)
            } else if id == 462 {
                c(242, 120, 130)
            } else {
                c(174, 182, 195)
            };
            box_at(
                RECT {
                    left: bx,
                    top: y,
                    right: bx + bw.min(width),
                    bottom: y + 22,
                },
                color(COLOR_WINDOW, c(50, 44, 38)),
                edge,
                22,
            );
            line(
                badge,
                Font::Small,
                y + 3,
                bx + 8,
                width - 8,
                color(COLOR_WINDOWTEXT, tone),
            );
            y += 35;
            for (i, field) in fields.enumerate() {
                y += line(
                    field,
                    if i == 2 { Font::Code } else { Font::Body },
                    y,
                    19,
                    width,
                    if i == 2 { fg } else { muted },
                ) + 12;
            }
        }
        RestoreDC(dc, saved);
        return true;
    }
    y += line(title, Font::Title, y, 19, width, fg) + 12;
    if id >= 670 {
        let tag = fields.next().unwrap_or("");
        let code = fields.next().unwrap_or("");
        let tag_col = color(COLOR_WINDOWTEXT, c(235, 186, 77));
        let data = crate::w(tag);
        SelectObject(dc, font(Font::Small) as _);
        let mut tr = RECT::default();
        DrawTextW(
            dc,
            data.as_ptr(),
            -1,
            &mut tr,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        let tw = (tr.right + 18).min(width);
        box_at(
            RECT {
                left: 19,
                top: y,
                right: 19 + tw,
                bottom: y + 22,
            },
            color(COLOR_WINDOW, c(55, 46, 31)),
            color(COLOR_WINDOWFRAME, c(88, 67, 34)),
            22,
        );
        line(tag, Font::Small, y + 3, 27, width - 8, tag_col);
        y += 36;
        box_at(
            RECT {
                left: 19,
                top: y,
                right: 19 + width,
                bottom: y + 24,
            },
            color(COLOR_WINDOW, c(15, 17, 23)),
            edge,
            14,
        );
        line(code, Font::Code, y + 4, 26, width - 10, fg);
        y += 37;
    }
    line(fields.next().unwrap_or(""), Font::Body, y, 19, width, muted);
    RestoreDC(dc, saved);
    true
}
