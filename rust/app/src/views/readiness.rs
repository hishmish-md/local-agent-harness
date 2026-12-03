use super::{
    btn, combo,
    data::{
        readiness_fixture_meta_json, ScenarioDef, BROWSER_SCENARIOS, CAPABILITY_INVENTORY,
        MILESTONE_GATES, NORMAL_SCENARIOS, READINESS_BANNER, READINESS_ITEMS,
    },
    edit_multi, get_combo_sel, get_list_sel, lbl, listbox, set_enabled,
    set_list_items, set_multi_text,
    state::STATE,
    w, CB_ADDSTRING, CB_RESETCONTENT, CB_SETCURSEL,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM},
    UI::WindowsAndMessaging::{GetDlgItem, SendMessageW},
};

const ID_BANNER: usize = 450;
const ID_CAT_COMBO: usize = 451;
const ID_CAP_FILTER: usize = 452;
const ID_LIST: usize = 453;
const ID_DETAIL: usize = 454;
const ID_JUMP_TARGET: usize = 455;
const ID_START_CLI_ONLY: usize = 456;
const ID_QAT_STATUS: usize = 457;

const CATEGORIES: [&str; 4] = [
    "Readiness Items (4)",
    "Capability Inventory (16)",
    "Milestone Gates (6)",
    "Offline Scenarios (21)",
];

const CAP_FILTERS: [&str; 6] = [
    "All",
    "Connected",
    "Demo",
    "CLI",
    "In progress",
    "Unavailable",
];

const CAP_FILTER_KEYS: [&str; 6] = [
    "all",
    "connected",
    "demo",
    "cli",
    "in_progress",
    "unavailable",
];

const SCENARIO_FILTERS: [&str; 3] = ["All (21)", "Normal Demo (5)", "Browser Fixture (16)"];

fn is_real_inference_validated(qat_status: &str) -> bool {
    qat_status.contains("fresh generation validated this session")
}

fn filter_options_for_category(cat: usize) -> &'static [&'static str] {
    match cat {
        1 => &CAP_FILTERS,
        3 => &SCENARIO_FILTERS,
        _ => &CAP_FILTERS,
    }
}

fn category_uses_filter(cat: usize) -> bool {
    cat == 1 || cat == 3
}

fn filtered_caps(filter_idx: usize) -> Vec<usize> {
    let key = CAP_FILTER_KEYS.get(filter_idx).copied().unwrap_or("all");
    CAPABILITY_INVENTORY
        .iter()
        .enumerate()
        .filter(|(_, c)| key == "all" || c.status == key)
        .map(|(i, _)| i)
        .collect()
}

fn filtered_scenarios(filter_idx: usize) -> Vec<&'static ScenarioDef> {
    let mut list = Vec::new();
    if filter_idx == 0 || filter_idx == 1 {
        list.extend(NORMAL_SCENARIOS.iter());
    }
    if filter_idx == 0 || filter_idx == 2 {
        list.extend(BROWSER_SCENARIOS.iter());
    }
    list
}

fn inference_evidence_block(qat_status: &str) -> String {
    let gate_note = if is_real_inference_validated(qat_status) {
        "Session QAT generation validated (inert readiness fixtures remain read-only)."
    } else {
        "BLOCKED / NOT VERIFIED — absent or unverified weights cannot display successful inference. Fixture pass != real model/runtime evidence."
    };
    format!(
        "Real Model / Runtime Evidence:\n  {}\nInference Gate:\n  {}",
        qat_status, gate_note
    )
}

fn build_list_and_detail(
    cat: usize,
    filter_idx: usize,
    sel_idx: usize,
    qat_status: &str,
) -> (Vec<String>, String, Option<usize>) {
    let evidence = inference_evidence_block(qat_status);
    match cat {
        0 => {
            let items: Vec<String> = READINESS_ITEMS
                .iter()
                .map(|r| format!("[{}] {}", r.status_tag, r.title))
                .collect();
            let idx = sel_idx.min(READINESS_ITEMS.len().saturating_sub(1));
            let r = &READINESS_ITEMS[idx];
            let distinction = match r.key {
                "simulator" => "Distinction: Fixture pass ('AVAILABLE (DEMO)') proves inert UI/fixture readiness only, NOT real model/runtime evidence.",
                "local_inference" => "Distinction: Absent or unverified weights cannot display successful inference.",
                "consent" => "Distinction: Inert fixture never grants consent automatically.",
                _ => "Distinction: Stop/cancel availability requires an active run.",
            };
            let detail = format!(
                "{} [{}]\n{}\n\nNote: {}\n{}\nState code: {}\n\n{}\n\nFixture Metadata:\n{}",
                r.title,
                r.status_tag,
                r.fixed_text,
                r.tester_note,
                distinction,
                r.state_code,
                evidence,
                readiness_fixture_meta_json()
            );
            (items, detail, None)
        }
        1 => {
            let indices = filtered_caps(filter_idx);
            if indices.is_empty() {
                return (
                    vec!["(No matching capabilities)".into()],
                    format!("No capabilities match this filter.\n\n{}", evidence),
                    None,
                );
            }
            let items: Vec<String> = indices
                .iter()
                .map(|&i| {
                    let c = &CAPABILITY_INVENTORY[i];
                    format!("[{}] {}", c.status_label, c.title)
                })
                .collect();
            let idx = sel_idx.min(indices.len() - 1);
            let c = &CAPABILITY_INVENTORY[indices[idx]];
            let mut detail = format!(
                "{}\nStatus: {} ({})\nGroup: {} | Path: {}\n\n{}\n\n{}",
                c.title, c.status_label, c.status, c.group, c.repo_path, c.summary, evidence
            );
            if !c.commands.is_empty() {
                detail.push_str("\n\nOffline CLI Commands:");
                for cmd in c.commands {
                    detail.push_str(&format!("\n  {}", cmd));
                }
            }
            (items, detail, c.view_target)
        }
        2 => {
            let items: Vec<String> = MILESTONE_GATES
                .iter()
                .map(|g| format!("{}. {} [{}]", g.order, g.name, g.status))
                .collect();
            let idx = sel_idx.min(MILESTONE_GATES.len().saturating_sub(1));
            let g = &MILESTONE_GATES[idx];
            let detail = format!(
                "Gate {}: {}\nStatus: {}\nOwner: {}\n\n{}\n\n{}",
                g.order, g.name, g.status, g.owner, g.notes, evidence
            );
            (items, detail, None)
        }
        _ => {
            let scenarios = filtered_scenarios(filter_idx);
            if scenarios.is_empty() {
                return (
                    vec!["(No matching scenarios)".into()],
                    format!("No scenarios match this filter.\n\n{}", evidence),
                    None,
                );
            }
            let items: Vec<String> = scenarios
                .iter()
                .map(|s| format!("[{} | {}] {}", s.suite, s.category, s.title))
                .collect();
            let idx = sel_idx.min(scenarios.len() - 1);
            let s = scenarios[idx];
            let detail = format!(
                "{}\nSuite: {} | Category: {}\nID: {}\n\nExplanation:\n{}\n\nDistinction:\nFixture scenario pass is offline simulation only and does NOT prove real model/runtime inference.\n\n{}",
                s.title, s.suite, s.category, s.id, s.note, evidence
            );
            (items, detail, None)
        }
    }
}

unsafe fn set_combo_items(parent: HWND, id: usize, items: &[&str], selected: usize) {
    let h = GetDlgItem(parent, id as i32);
    if h.is_null() {
        return;
    }
    SendMessageW(h, CB_RESETCONTENT, 0, 0);
    for item in items {
        let ws = w(item);
        SendMessageW(h, CB_ADDSTRING, 0, ws.as_ptr() as LPARAM);
    }
    if !items.is_empty() {
        SendMessageW(h, CB_SETCURSEL, selected.min(items.len() - 1), 0);
    }
}

pub unsafe fn render(hwnd: HWND) {
    let (cat, cap_f, sel) = STATE.with(|s| {
        let st = s.borrow();
        (
            st.readiness_category.min(CATEGORIES.len() - 1),
            st.readiness_cap_filter,
            st.readiness_selected_idx,
        )
    });
    let qat_status = crate::qat::status_line();
    let (items, detail, target) = build_list_and_detail(cat, cap_f, sel, qat_status);
    let filter_opts = filter_options_for_category(cat);

    super::readiness_document::create(hwnd);
    super::create_ctrl(hwnd,"STATIC",READINESS_BANNER,13,0,195,150,610,46,ID_BANNER);
    lbl(hwnd, qat_status, 195, 170, 610, 18, ID_QAT_STATUS);
    combo(hwnd, 195, 192, 175, 120, ID_CAT_COMBO, &CATEGORIES, cat);
    combo(
        hwnd,
        376,
        192,
        140,
        140,
        ID_CAP_FILTER,
        filter_opts,
        cap_f.min(filter_opts.len().saturating_sub(1)),
    );
    set_enabled(hwnd, ID_CAP_FILTER, category_uses_filter(cat));
    btn(hwnd, "Open Target View", 522, 192, 135, 24, ID_JUMP_TARGET);
    set_enabled(hwnd, ID_JUMP_TARGET, target.is_some());
    btn(
        hwnd,
        "Start Run (CLI only)",
        663,
        192,
        142,
        24,
        ID_START_CLI_ONLY,
    );
    set_enabled(hwnd, ID_START_CLI_ONLY, false);

    listbox(hwnd, 195, 222, 260, 290, ID_LIST, &items, sel);
    edit_multi(hwnd, &detail, 465, 222, 340, 290, ID_DETAIL, true);
}

pub unsafe fn command(owner: HWND, id: usize) -> bool {
    let hwnd=GetDlgItem(owner,497);
    let qat_status = crate::qat::status_line();
    match id {
        ID_CAT_COMBO => {
            if let Some(sel) = get_combo_sel(hwnd, ID_CAT_COMBO) {
                let changed = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if sel != st.readiness_category {
                        st.readiness_category = sel;
                        st.readiness_cap_filter = 0;
                        st.readiness_selected_idx = 0;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    let (cat, cap_f, s_idx) = STATE.with(|s| {
                        let st = s.borrow();
                        (
                            st.readiness_category,
                            st.readiness_cap_filter,
                            st.readiness_selected_idx,
                        )
                    });
                    let filter_opts = filter_options_for_category(cat);
                    set_combo_items(hwnd, ID_CAP_FILTER, filter_opts, cap_f);
                    set_enabled(hwnd, ID_CAP_FILTER, category_uses_filter(cat));
                    let (items, detail, target) =
                        build_list_and_detail(cat, cap_f, s_idx, qat_status);
                    set_list_items(hwnd, ID_LIST, &items, s_idx);
                    set_multi_text(hwnd, ID_DETAIL, &detail);
                    set_enabled(hwnd, ID_JUMP_TARGET, target.is_some());
                }
            }
            true
        }
        ID_CAP_FILTER => {
            if let Some(sel) = get_combo_sel(hwnd, ID_CAP_FILTER) {
                let changed = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if sel != st.readiness_cap_filter {
                        st.readiness_cap_filter = sel;
                        st.readiness_selected_idx = 0;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    let (cat, cap_f, s_idx) = STATE.with(|s| {
                        let st = s.borrow();
                        (
                            st.readiness_category,
                            st.readiness_cap_filter,
                            st.readiness_selected_idx,
                        )
                    });
                    let (items, detail, target) =
                        build_list_and_detail(cat, cap_f, s_idx, qat_status);
                    set_list_items(hwnd, ID_LIST, &items, s_idx);
                    set_multi_text(hwnd, ID_DETAIL, &detail);
                    set_enabled(hwnd, ID_JUMP_TARGET, target.is_some());
                }
            }
            true
        }
        ID_LIST => {
            if let Some(sel) = get_list_sel(hwnd, ID_LIST) {
                let changed = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if sel != st.readiness_selected_idx {
                        st.readiness_selected_idx = sel;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    let (cat, cap_f, s_idx) = STATE.with(|s| {
                        let st = s.borrow();
                        (
                            st.readiness_category,
                            st.readiness_cap_filter,
                            st.readiness_selected_idx,
                        )
                    });
                    let (_, detail, target) = build_list_and_detail(cat, cap_f, s_idx, qat_status);
                    set_multi_text(hwnd, ID_DETAIL, &detail);
                    set_enabled(hwnd, ID_JUMP_TARGET, target.is_some());
                }
            }
            true
        }
        ID_JUMP_TARGET => {
            let target = STATE.with(|s| {
                let st = s.borrow();
                let (_, _, t) = build_list_and_detail(
                    st.readiness_category,
                    st.readiness_cap_filter,
                    st.readiness_selected_idx,
                    qat_status,
                );
                t
            });
            if let Some(v) = target {
                crate::show_view(owner, v);
            }
            true
        }
        465..=470 => {
            super::set_combo_sel(hwnd,ID_CAT_COMBO,1);command(owner,ID_CAT_COMBO);
            super::set_combo_sel(hwnd,ID_CAP_FILTER,id-465);command(owner,ID_CAP_FILTER);true
        }
        ID_START_CLI_ONLY => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_or_unverified_weights_cannot_display_successful_inference() {
        let unverified_statuses = [
            "Gemma QAT: local file and bytes not checked. No inference yet.",
            "Gemma QAT: file missing, refused or not verified. No inference ran.",
            "Gemma QAT: local bytes verified. No validated generation yet.",
        ];
        for status in unverified_statuses {
            assert!(!is_real_inference_validated(status));
            for idx in 0..READINESS_ITEMS.len() {
                let (_, detail, _) = build_list_and_detail(0, 0, idx, status);
                assert!(detail.contains(status));
                assert!(detail.contains("BLOCKED / NOT VERIFIED"));
                assert!(detail.contains("cannot display successful inference"));
                assert!(!detail.contains("fresh generation validated this session"));
            }
        }
    }

    #[test]
    fn capability_filters_match_expected_counts() {
        let all = filtered_caps(0);
        assert_eq!(all.len(), 16);
        let mut sum = 0;
        for (f_idx, &expected_key) in CAP_FILTER_KEYS.iter().enumerate().skip(1) {
            let subset = filtered_caps(f_idx);
            for &cap_idx in &subset {
                assert_eq!(CAPABILITY_INVENTORY[cap_idx].status, expected_key);
            }
            sum += subset.len();
        }
        assert_eq!(sum, 16);
    }

    #[test]
    fn scenario_filters_and_explanations_work() {
        let qat_status = crate::qat::status_line();
        let (all_items, all_detail, _) = build_list_and_detail(3, 0, 0, qat_status);
        assert_eq!(all_items.len(), 21);
        assert!(all_detail.contains("Explanation:"));
        assert!(all_detail.contains(NORMAL_SCENARIOS[0].note));
        assert!(all_detail.contains("NOT prove real model/runtime inference"));

        let (normal_items, _, _) = build_list_and_detail(3, 1, 0, qat_status);
        assert_eq!(normal_items.len(), 5);

        let (browser_items, browser_detail, _) = build_list_and_detail(3, 2, 0, qat_status);
        assert_eq!(browser_items.len(), 16);
        assert!(browser_detail.contains(BROWSER_SCENARIOS[0].note));
    }

    #[test]
    fn control_ids_stay_within_readiness_range() {
        for id in [
            ID_BANNER,
            ID_CAT_COMBO,
            ID_CAP_FILTER,
            ID_LIST,
            ID_DETAIL,
            ID_JUMP_TARGET,
            ID_START_CLI_ONLY,
            ID_QAT_STATUS,
        ] {
            assert!((450..=499).contains(&id));
        }
    }
}
