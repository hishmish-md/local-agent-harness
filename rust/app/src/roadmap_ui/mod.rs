#![allow(dead_code)]
pub mod data;
pub mod dialog;
pub(crate) mod interior;
pub mod layout;

use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        GetDlgCtrlID, GetNextDlgTabItem, SendMessageW, MSG, WM_COMMAND, WM_KEYDOWN,
    },
};

#[link(name = "user32")]
extern "system" {
    fn GetKeyState(vkey: i32) -> i16;
    fn SetFocus(hwnd: HWND) -> HWND;
}

pub(crate) unsafe fn shift_pressed() -> bool { GetKeyState(0x10) < 0 }

pub use data::{
    RoadmapDestination, CMD_ROADMAP_BASE, CMD_ROADMAP_LAST, READ_ONLY_DISCLAIMER,
    ROADMAP_DESTINATIONS,
};

pub unsafe fn create_entry_controls(owner: HWND) {
    dialog::create_entry_controls(owner);
}

pub unsafe fn handle_command(owner: HWND, cmd: usize) -> bool {
    if let Some(dest) = destination_by_cmd(cmd) {
        dialog::show_roadmap_dialog(owner, dest);
        return true;
    }
    false
}

/// Handles Enter on roadmap/rail buttons and prevents Tab trap in multiline Home prompt (408).
pub unsafe fn activate_enter(owner: HWND, msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN {
        return false;
    }
    let id = GetDlgCtrlID(msg.hwnd) as usize;
    if crate::views::skills::tab_within_fixture(msg) { return true; }
    if msg.wParam == 0x09 {
        let next = GetNextDlgTabItem(owner, msg.hwnd, i32::from(GetKeyState(0x10) < 0));
        if !next.is_null() {
            SetFocus(next);
            crate::native_layout::reveal_focus(owner, crate::RAIL_COLLAPSED.get());
            return true;
        }
    }
    if msg.wParam == 0x0D && (is_roadmap_cmd(id) || id == 110) {
        SendMessageW(owner, WM_COMMAND, id, msg.hwnd as isize);
        return true;
    }
    false
}

pub fn is_roadmap_cmd(cmd: usize) -> bool {
    (CMD_ROADMAP_BASE..=CMD_ROADMAP_LAST).contains(&cmd)
}

pub fn destination_by_cmd(cmd: usize) -> Option<&'static RoadmapDestination> {
    ROADMAP_DESTINATIONS.iter().find(|d| d.cmd_id == cmd)
}

pub fn destination_by_id(id: &str) -> Option<&'static RoadmapDestination> {
    ROADMAP_DESTINATIONS.iter().find(|d| d.id == id)
}

/// Computes `(body_rect, close_rect)` inside a dialog client area `(cw, ch)` at `dpi`.
pub fn compute_dialog_layout(cw: i32, ch: i32, dpi: u32) -> ([i32; 4], [i32; 4]) {
    let pad = crate::dpi::scale(14, dpi).min(cw / 10).min(ch / 10).max(4);
    let gap = crate::dpi::scale(10, dpi).max(4);
    let btn_w = crate::dpi::scale(80, dpi).min((cw - pad * 2).max(40));
    let btn_h = crate::dpi::scale(28, dpi).min((ch - pad * 2).max(20));
    let close_x = (cw - pad - btn_w).max(pad);
    let close_y = (ch - pad - btn_h).max(pad);
    let body_w = (cw - pad * 2).max(40);
    let body_h = (close_y - pad - gap).max(40);
    ([pad, pad, body_w, body_h], [close_x, close_y, btn_w, btn_h])
}

pub fn format_dialog_title(dest: &RoadmapDestination) -> String {
    format!("{} {}", dest.title, dest.status)
}

pub fn format_dialog_body(dest: &RoadmapDestination) -> String {
    let mut out = String::new();
    out.push_str(&format!("Gate: {}\r\n", dest.gate));
    out.push_str(&format!("Workstream: {}\r\n\r\n", dest.workstream));
    out.push_str(dest.summary);
    out.push_str("\r\n\r\n");
    out.push_str(READ_ONLY_DISCLAIMER);
    out.push_str("\r\n\r\nCURRENT CAPABILITIES\r\n");
    for item in dest.current_capabilities {
        out.push_str(&format!("- {}\r\n", item));
    }
    out.push_str("\r\nBLOCKERS\r\n");
    for item in dest.blockers {
        out.push_str(&format!("- {}\r\n", item));
    }
    out.push_str("\r\nACCEPTANCE CRITERIA\r\n");
    for item in dest.acceptance_criteria {
        out.push_str(&format!("- {}\r\n", item));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::data::STATUS_LABEL;
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn six_destinations_match_roadmap_js_order_and_ids() {
        let ids: Vec<&str> = ROADMAP_DESTINATIONS.iter().map(|d| d.id).collect();
        assert_eq!(
            ids,
            vec![
                "observer-consent",
                "recording-replay",
                "qualification-release",
                "runtime-settings",
                "vision",
                "rollback",
            ]
        );
    }

    #[test]
    fn command_ids_and_lookups_are_unique_and_bounded() {
        let mut seen_cmds = HashSet::new();
        let mut seen_titles = HashSet::new();
        for (idx, dest) in ROADMAP_DESTINATIONS.iter().enumerate() {
            let expected_cmd = CMD_ROADMAP_BASE + idx;
            assert_eq!(dest.cmd_id, expected_cmd);
            assert!(is_roadmap_cmd(dest.cmd_id));
            assert!(seen_cmds.insert(dest.cmd_id));
            assert!(seen_titles.insert(dest.title));
            assert_eq!(destination_by_cmd(dest.cmd_id), Some(dest));
            assert_eq!(destination_by_id(dest.id), Some(dest));
        }
        assert!(!is_roadmap_cmd(CMD_ROADMAP_BASE - 1));
        assert!(!is_roadmap_cmd(CMD_ROADMAP_LAST + 1));
        assert!(destination_by_cmd(CMD_ROADMAP_LAST + 1).is_none());
        assert!(destination_by_id("unknown").is_none());
    }

    #[test]
    fn formatted_dialogs_are_distinct_and_include_read_only_sections() {
        let mut bodies = HashSet::new();
        for dest in &ROADMAP_DESTINATIONS {
            let title = format_dialog_title(dest);
            let body = format_dialog_body(dest);
            assert!(title.contains(dest.title));
            assert!(title.contains(STATUS_LABEL));
            assert!(body.contains(dest.gate));
            assert!(body.contains(dest.workstream));
            assert!(body.contains(dest.summary));
            assert!(body.contains(READ_ONLY_DISCLAIMER));
            assert!(body.contains("CURRENT CAPABILITIES"));
            assert!(body.contains("BLOCKERS"));
            assert!(body.contains("ACCEPTANCE CRITERIA"));
            assert_eq!(dest.current_capabilities.len(), 3);
            assert_eq!(dest.blockers.len(), 3);
            assert_eq!(dest.acceptance_criteria.len(), 3);
            assert!(bodies.insert(body));
        }
    }

    #[test]
    fn dialog_layout_keeps_close_and_body_inside_client_at_all_dpis() {
        for &(cw, ch, dpi) in &[(544, 381, 96), (544, 381, 120), (680, 476, 120), (816, 572, 144)] {
            let (b, c) = compute_dialog_layout(cw, ch, dpi);
            assert!(b[0] >= 0 && b[1] >= 0 && b[0] + b[2] <= cw && b[1] + b[3] <= ch);
            assert!(c[0] >= 0 && c[1] >= 0 && c[0] + c[2] <= cw && c[1] + c[3] <= ch);
            assert!(b[1] + b[3] <= c[1], "body must stay above close button");
        }
    }
}
