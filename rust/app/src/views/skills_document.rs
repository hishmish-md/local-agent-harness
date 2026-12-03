//! Native paged card list; the original list and selected-record actions remain available.
use super::{
    data::{validate_declarative_skill, SkillRecord},
    isolation_cards::{font, Font},
    *,
};
use std::cell::Cell;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
thread_local! {static PAGE:Cell<usize>=const{Cell::new(0)};}
pub const PAGE_SIZE: usize = 10;
pub fn page() -> usize {
    PAGE.get()
}
pub fn reset() {
    PAGE.set(0)
}
pub fn advance(next: bool, len: usize) {
    let last = len.saturating_sub(1) / PAGE_SIZE;
    PAGE.set(if next {
        page().saturating_add(1).min(last)
    } else {
        page().saturating_sub(1)
    });
}
pub unsafe fn create(hwnd: HWND) {
    for (id, text, f) in [
        (512, "Skills   in progress", Font::Heading),
        (
            513,
            "Inspect local skill specs and draft browser automation workflows offline.",
            Font::Body,
        ),
    ] {
        let h = lbl(hwnd, text, 195, 150, 420, 32, id);
        SendMessageW(h, WM_SETFONT, font(f) as _, 0);
    }
    for i in 0..PAGE_SIZE {
        create_ctrl(hwnd, "STATIC", "", 13, 0, 195, 150, 260, 230, 516 + i);
        let inspect=btn(hwnd, "Inspect spec", 195, 150, 100, 32, 526 + i);
        SetWindowPos(inspect,HWND_TOP,0,0,0,0,SWP_NOACTIVATE|SWP_NOMOVE|SWP_NOSIZE);
    }
    let spec = edit_multi(hwnd, "", 195, 150, 300, 240, 539, true);
    SendMessageW(spec, WM_SETFONT, font(Font::Code) as _, 0);
    create_ctrl(hwnd, "STATIC", "", 13, 0, 195, 150, 300, 160, 536);
    btn(hwnd, "Previous cards", 195, 150, 120, 32, 537);
    btn(hwnd, "Next cards", 195, 150, 120, 32, 538);
    create_ctrl(
        hwnd,
        "SCROLLBAR",
        "Skills library scroll",
        SBS_VERT as _,
        0,
        195,
        150,
        16,
        100,
        548,
    );
}
pub unsafe fn refresh(hwnd: HWND, list: &[SkillRecord], idx: usize) {
    if GetDlgItem(hwnd, 548).is_null() {
        return;
    }
    PAGE.set(page().min(list.len().saturating_sub(1) / PAGE_SIZE));
    let base = page() * PAGE_SIZE;
    for i in 0..PAGE_SIZE {
        let sk = list.get(base + i);
        if let Some(s) = sk {
            set_text(hwnd, 526+i, if base+i == idx { "Selected spec" } else { "Inspect spec" });
            let tag = if s.status == "local_draft" {
                "Local draft"
            } else {
                "Demo sample"
            };
            set_text(
                hwnd,
                516 + i,
                &format!(
                    "{}\n{}\nv{} · {} · {}\n{}",
                    s.name, tag, s.version, s.scope, s.action, s.purpose
                ),
            );
        }
        for id in [516 + i, 526 + i] {
            ShowWindow(
                GetDlgItem(hwnd, id as _),
                if sk.is_some() { SW_SHOWNA } else { SW_HIDE },
            );
        }
    }
    for id in [537, 538] {
        ShowWindow(
            GetDlgItem(hwnd, id),
            if list.len() > PAGE_SIZE {
                SW_SHOWNA
            } else {
                SW_HIDE
            },
        );
    }
    set_enabled(hwnd, 537, base > 0);
    set_enabled(hwnd, 538, base + PAGE_SIZE < list.len());
    let text = if let Some(s) = list.get(idx) {
        let result = validate_declarative_skill(s);
        format!(
            "{}\n{}\n{}\nDry-run validation: {}",
            s.name,
            if s.status == "local_draft" {
                "Unapproved local draft"
            } else {
                "Demo sample (read-only)"
            },
            s.purpose,
            if result.valid {
                format!("PASSED ({} warnings)", result.warnings.len())
            } else {
                format!("FAILED ({})", result.errors.join("; "))
            }
        )
    } else {
        "Select a skill\nNo match\nNo skills match your filter.".into()
    };
    let spec = list
        .get(idx)
        .map(|s| {
            let val = s.to_json_value();
            let keys = [
                "id",
                "name",
                "version",
                "scope",
                "status",
                "purpose",
                "parameters",
                "preconditions",
                "targetRole",
                "targetName",
                "boundedWaitMs",
                "action",
                "verification",
                "requireConfirmation",
                "excludePasswords",
            ];
            let rows = keys
                .iter()
                .map(|k| {
                    format!(
                        "  \"{}\": {}",
                        k,
                        serde_json::to_string_pretty(&val[*k])
                            .unwrap_or_default()
                            .replace('\n', "\n  ")
                    )
                })
                .collect::<Vec<_>>();
            format!("{{\n{}\n}}", rows.join(",\n"))
        })
        .unwrap_or_default();
    set_multi_text(hwnd, 539, &spec);
    set_text(hwnd, 536, &text);
}
