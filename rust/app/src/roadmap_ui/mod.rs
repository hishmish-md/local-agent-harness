#![allow(dead_code)]
pub mod data;
pub mod dialog;
pub mod layout;

use windows_sys::Win32::Foundation::HWND;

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

pub fn is_roadmap_cmd(cmd: usize) -> bool {
    (CMD_ROADMAP_BASE..=CMD_ROADMAP_LAST).contains(&cmd)
}

pub fn destination_by_cmd(cmd: usize) -> Option<&'static RoadmapDestination> {
    ROADMAP_DESTINATIONS.iter().find(|d| d.cmd_id == cmd)
}

pub fn destination_by_id(id: &str) -> Option<&'static RoadmapDestination> {
    ROADMAP_DESTINATIONS.iter().find(|d| d.id == id)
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
}
