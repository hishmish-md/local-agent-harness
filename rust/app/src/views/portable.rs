use super::{
    btn, checkbox, combo, data::is_safe_folder_path, edit_line, edit_multi, get_check,
    get_combo_sel, get_text, lbl, set_multi_text, state::STATE,
};
use windows_sys::Win32::Foundation::HWND;

const ID_LBL_FOLDER: usize = 700;
const ID_FOLDER_EDIT: usize = 701;
const ID_LBL_ROUTE: usize = 702;
const ID_ROUTE_COMBO: usize = 703;
const ID_LBL_MODE: usize = 704;
const ID_MODE_COMBO: usize = 705;
const ID_CHK_JSON: usize = 706;
const ID_GEN_BTN: usize = 707;
const ID_OUTPUT_EDIT: usize = 708;
const ID_LBL_CAVEAT: usize = 709;

const ROUTES: [&str; 2] = ["readiness", "simulator"];
const MODES: [&str; 2] = ["headless", "gui"];
const CAVEAT_TEXT: &str = "Unsigned INVENTORY.json caveat: Portable packs emit an unsigned INVENTORY.json inventory file. Verify artifact checksums out-of-band before trusting or redistributing a bundle.";

fn is_valid_portable_folder(raw: &str) -> bool {
    let folder = raw.trim();
    if !is_safe_folder_path(folder) {
        return false;
    }
    if folder.ends_with('/') {
        return false;
    }
    !folder
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
}

fn build_commands(folder_raw: &str, route_idx: usize, mode_idx: usize, use_json: bool) -> String {
    let folder = folder_raw.trim();
    if !is_valid_portable_folder(folder) {
        return "Invalid folder path.\n\nTarget folder must be a relative path using only letters, digits, '.', '_', '-', and '/' without '..', leading slashes, backslashes, or shell metacharacters.".into();
    }
    let json_flag = if use_json { " --json" } else { "" };
    let route = ROUTES.get(route_idx).copied().unwrap_or("readiness");
    let launch_flag = if MODES.get(mode_idx).copied().unwrap_or("headless") == "gui" {
        "--gui"
    } else {
        "--headless"
    };
    format!(
        "Preview Only (No Files Staged or Exported)\n\n\
        1. Stage Portable Tester Directory\n  python -B -m tools.portable_tester_stage --output \"{}\"\n\n\
        2. Verify Preview Bundle Integrity (Read-Only)\n  python -B -m tools.employee_preview_bundle.verify \"{}\"{}\n\n\
        3. Collect Sanitized Diagnostics (Read-Only)\n  python -B -m tools.portable_tester_diagnostics \"{}\"{}\n\n\
        4. Opt-In Tester Launcher\n  python -B -m tools.preview_tester_launch {} {}\n  (Run inside the staged folder \"{}\" or repo root.)",
        folder, folder, json_flag, folder, json_flag, route, launch_flag, folder
    )
}

pub unsafe fn render(hwnd: HWND) {
    let (folder, route_idx, mode_idx, use_json, out) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        if st.portable_output.is_empty() {
            st.portable_json = true;
            st.portable_output = build_commands(
                &st.portable_folder,
                st.portable_route_idx,
                st.portable_mode_idx,
                st.portable_json,
            );
        }
        (
            st.portable_folder.clone(),
            st.portable_route_idx,
            st.portable_mode_idx,
            st.portable_json,
            st.portable_output.clone(),
        )
    });

    use super::isolation_cards::{font, Font};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_SETFONT};
    let heading = lbl(hwnd, "Portable Pack", 195, 150, 610, 28, 710);
    SendMessageW(heading, WM_SETFONT, font(Font::Heading) as _, 0);
    lbl(hwnd, "Target Folder:", 195, 185, 85, 18, ID_LBL_FOLDER);
    edit_line(hwnd, &folder, 285, 182, 260, 22, ID_FOLDER_EDIT);
    checkbox(
        hwnd,
        "Include JSON manifest output",
        560,
        183,
        195,
        20,
        ID_CHK_JSON,
        use_json,
    );

    for id in [706] { crate::roadmap_ui::interior::checkbox_style(windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd,id)); }
    lbl(hwnd, "Route:", 195, 215, 50, 18, ID_LBL_ROUTE);
    combo(hwnd, 250, 212, 130, 100, ID_ROUTE_COMBO, &ROUTES, route_idx);
    lbl(hwnd, "Mode:", 395, 215, 45, 18, ID_LBL_MODE);
    combo(hwnd, 445, 212, 120, 100, ID_MODE_COMBO, &MODES, mode_idx);
    btn(hwnd, "Generate CLI Commands", 580, 212, 175, 24, ID_GEN_BTN);

    let caption = lbl(hwnd, "Command preview · no files staged", 195, 246, 610, 20, 711);
    SendMessageW(caption, WM_SETFONT, font(Font::Title) as _, 0);
    let output = edit_multi(hwnd, &out, 195, 268, 610, 208, ID_OUTPUT_EDIT, true);
    SendMessageW(output, WM_SETFONT, font(Font::Code) as _, 0);
    lbl(hwnd, CAVEAT_TEXT, 195, 482, 610, 34, ID_LBL_CAVEAT);
}

unsafe fn refresh(hwnd: HWND) {
    let folder = get_text(hwnd, ID_FOLDER_EDIT);
    let route_idx = get_combo_sel(hwnd, ID_ROUTE_COMBO).unwrap_or(0);
    let mode_idx = get_combo_sel(hwnd, ID_MODE_COMBO).unwrap_or(0);
    let use_json = get_check(hwnd, ID_CHK_JSON);
    let out = build_commands(&folder, route_idx, mode_idx, use_json);
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.portable_folder = folder;
        st.portable_route_idx = route_idx;
        st.portable_mode_idx = mode_idx;
        st.portable_json = use_json;
        st.portable_output = out.clone();
    });
    set_multi_text(hwnd, ID_OUTPUT_EDIT, &out);
}

pub unsafe fn command(hwnd: HWND, id: usize) -> bool {
    match id {
        ID_FOLDER_EDIT | ID_GEN_BTN | ID_CHK_JSON => {
            refresh(hwnd);
            true
        }
        ID_ROUTE_COMBO => {
            if let Some(sel) = get_combo_sel(hwnd, ID_ROUTE_COMBO) {
                let changed = STATE.with(|s| sel != s.borrow().portable_route_idx);
                if changed {
                    refresh(hwnd);
                }
            }
            true
        }
        ID_MODE_COMBO => {
            if let Some(sel) = get_combo_sel(hwnd, ID_MODE_COMBO) {
                let changed = STATE.with(|s| sel != s.borrow().portable_mode_idx);
                if changed {
                    refresh(hwnd);
                }
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_ids_stay_within_reserved_portable_range() {
        for id in [
            ID_LBL_FOLDER,
            ID_FOLDER_EDIT,
            ID_LBL_ROUTE,
            ID_ROUTE_COMBO,
            ID_LBL_MODE,
            ID_MODE_COMBO,
            ID_CHK_JSON,
            ID_GEN_BTN,
            ID_OUTPUT_EDIT,
            ID_LBL_CAVEAT,
        ] {
            assert!(
                (700..=749).contains(&id),
                "Portable control ID {id} outside 700..=749"
            );
        }
    }

    #[test]
    fn valid_synthetic_destination_renders_preview_only_commands() {
        let out = build_commands("dist/portable-pack", 0, 0, true);
        assert!(out.starts_with("Preview Only (No Files Staged or Exported)"));
        assert!(out
            .contains("python -B -m tools.portable_tester_stage --output \"dist/portable-pack\""));
        assert!(out.contains(
            "python -B -m tools.employee_preview_bundle.verify \"dist/portable-pack\" --json"
        ));
        assert!(out.contains(
            "python -B -m tools.portable_tester_diagnostics \"dist/portable-pack\" --json"
        ));
        assert!(out.contains("python -B -m tools.preview_tester_launch readiness --headless"));

        let out_sim_gui = build_commands("tmp/my-pack_v1.0", 1, 1, false);
        assert!(out_sim_gui
            .contains("python -B -m tools.portable_tester_stage --output \"tmp/my-pack_v1.0\""));
        assert!(out_sim_gui
            .contains("python -B -m tools.employee_preview_bundle.verify \"tmp/my-pack_v1.0\"\n"));
        assert!(out_sim_gui
            .contains("python -B -m tools.portable_tester_diagnostics \"tmp/my-pack_v1.0\"\n"));
        assert!(out_sim_gui.contains("python -B -m tools.preview_tester_launch simulator --gui"));
    }

    #[test]
    fn invalid_relative_dot_traversal_absolute_and_network_paths_refuse() {
        let bad_paths = [
            "",
            "   ",
            ".",
            "./portable-pack",
            "dist/./portable-pack",
            "dist/.",
            "dist//portable-pack",
            "dist/portable-pack/",
            "../escape",
            "dist/../escape",
            "..",
            "/tmp/portable-pack",
            "C:\\portable-pack",
            "C:/portable-pack",
            "\\\\server\\share\\pack",
            "//server/share/pack",
            "https://example.com/pack",
            "file:///c:/pack",
            "dist/pack;calc",
            "dist/pack name",
        ];
        for path in bad_paths {
            let out = build_commands(path, 0, 0, true);
            assert!(
                out.starts_with("Invalid folder path."),
                "Expected refusal for {path:?}, got: {out}"
            );
            assert!(
                !out.contains("tools.portable_tester_stage"),
                "Refused path {path:?} must not emit staging command"
            );
        }
    }

    #[test]
    fn preview_never_creates_destination_on_disk() {
        let temp_root = std::env::temp_dir().join("crew_portable_preview_only_test");
        let _ = std::fs::remove_dir_all(&temp_root);
        let rel_probe = "crew_portable_preview_only_probe";
        let cwd_probe = std::env::current_dir().unwrap().join(rel_probe);
        assert!(!cwd_probe.exists());

        let out = build_commands(rel_probe, 0, 0, true);
        assert!(out.contains("Preview Only"));
        assert!(
            !cwd_probe.exists(),
            "Preview must never create destination directory on disk"
        );
    }
}
