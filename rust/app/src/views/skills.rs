#[path = "fixture_replay/ui.rs"]
mod fixture_replay;
pub(crate) use fixture_replay::tab_within_fixture;
#[path = "skills_ui/mod.rs"]
pub(crate) mod skills_ui;

use super::{
    btn,
    data::{sample_skills, validate_declarative_skill, SkillRecord, ALLOWED_SKILL_ACTIONS},
    edit_line, edit_multi, get_list_sel, get_text, lbl, listbox,
    set_enabled, set_list_items, set_multi_text, set_text,
    state::{save_prefs, SkillCreatorForm, STATE},
};
use windows_sys::Win32::Foundation::HWND;

const ID_LBL_SEARCH: usize = 500;
const ID_SEARCH_EDIT: usize = 501;
const ID_FILTER_BTN: usize = 502;
const ID_CLEAR_BTN: usize = 503;
const ID_NEW_BTN: usize = 504;
const ID_LIST: usize = 505;
const ID_DETAIL: usize = 506;
const ID_LOAD_BTN: usize = 507;
const ID_DELETE_BTN: usize = 508;
const ID_RECORDER_NOTICE: usize = 510;
const ID_FIXTURE_REPLAY: usize = 511;

fn filtered_skills(drafts: &[SkillRecord], query: &str) -> Vec<SkillRecord> {
    let q = query.trim().to_lowercase();
    let mut all = sample_skills();
    all.extend(drafts.iter().cloned());
    all.into_iter()
        .filter(|s| {
            if q.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {} {} {}",
                s.name, s.scope, s.purpose, s.action, s.target_name
            )
            .to_lowercase();
            hay.contains(&q)
        })
        .collect()
}

fn format_skill_detail(skill: Option<&SkillRecord>) -> (String, bool, bool) {
    let Some(s) = skill else {
        return (
            "No skills match your filter. Clear the search or create a new skill draft.".into(),
            false,
            false,
        );
    };
    let is_draft = s.status == "local_draft";
    let tag = if is_draft {
        "Unapproved local draft | Demo only"
    } else {
        "Demo sample (read-only)"
    };
    let check = validate_declarative_skill(s);
    let val_line = if check.valid {
        format!(
            "Dry-run validation: PASSED ({} warnings)",
            check.warnings.len()
        )
    } else {
        format!("Dry-run validation: FAILED ({})", check.errors.join(" "))
    };
    let json_text = serde_json::to_string_pretty(&s.to_json_value()).unwrap_or_default();
    let detail = format!(
        "{}\n[{}]\n\nPurpose: {}\n{}\n\nSpec JSON:\n{}",
        s.name, tag, s.purpose, val_line, json_text
    );
    (detail, true, is_draft)
}

fn list_labels(skills: &[SkillRecord]) -> Vec<String> {
    skills
        .iter()
        .map(|s| {
            let tag = if s.status == "local_draft" {
                "Draft"
            } else {
                "Sample"
            };
            format!("[{}] {} (v{})", tag, s.name, s.version)
        })
        .collect()
}

pub unsafe fn render(hwnd: HWND) {
    let (query, skills, sel_idx) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let list = filtered_skills(&st.prefs.skill_drafts, &st.skills_query);
        let idx = if let Some(ref sid) = st.skills_selected_id {
            list.iter().position(|x| &x.id == sid).unwrap_or(0)
        } else {
            st.skills_selected_idx.min(list.len().saturating_sub(1))
        };
        st.skills_selected_idx = idx;
        if let Some(sk) = list.get(idx) {
            st.skills_selected_id = Some(sk.id.clone());
        }
        (st.skills_query.clone(), list, idx)
    });

    super::skills_document::create(hwnd);super::skills_document::reset();super::skills_document::refresh(hwnd,&skills,sel_idx);
    let labels = list_labels(&skills);
    let (detail, has_sel, is_draft) = format_skill_detail(skills.get(sel_idx));

    lbl(hwnd, "Search:", 195, 153, 50, 20, ID_LBL_SEARCH);
    edit_line(hwnd, &query, 248, 150, 220, 24, ID_SEARCH_EDIT);
    btn(hwnd, "Filter", 476, 150, 65, 24, ID_FILTER_BTN);
    btn(hwnd, "Clear", 547, 150, 65, 24, ID_CLEAR_BTN);
    btn(hwnd, "New Skill Draft", 665, 150, 140, 24, ID_NEW_BTN);

    super::create_ctrl(
        hwnd,"STATIC",
        "Fixture only: practice recording and replay. No browser or desktop capture.",13,0,
        195,
        184,
        425,
        36,
        ID_RECORDER_NOTICE,
    );
    btn(
        hwnd,
        "Open replay fixture",
        628,
        185,
        177,
        26,
        ID_FIXTURE_REPLAY,
    );

    listbox(hwnd, 195, 224, 250, 248, ID_LIST, &labels, sel_idx);
    edit_multi(hwnd, &detail, 455, 224, 350, 248, ID_DETAIL, true);

    btn(
        hwnd,
        "Load into Skill Creator",
        455,
        480,
        170,
        26,
        ID_LOAD_BTN,
    );
    btn(hwnd, "Delete Local Draft", 635, 480, 170, 26, ID_DELETE_BTN);
    set_enabled(hwnd, ID_LOAD_BTN, has_sel);
    set_enabled(hwnd, ID_DELETE_BTN, is_draft);
    if let Some(target) = skills_ui::keyboard::take_pending_return_control() {
        skills_ui::keyboard::focus_control(hwnd, target);
    }
}

pub unsafe fn command(hwnd: HWND, id: usize) -> bool {
    use super::skills_document as doc;
    let sync=||{let (list,idx)=STATE.with(|s|{let st=s.borrow();(filtered_skills(&st.prefs.skill_drafts,&st.skills_query),st.skills_selected_idx)});doc::refresh(hwnd,&list,idx);};
    match id {
        526..=535=>{let idx=doc::page()*doc::PAGE_SIZE+id-526;windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd,505),super::LB_SETCURSEL,idx,0);command(hwnd,505);true}
        537|538=>{let n=STATE.with(|s|{let st=s.borrow();filtered_skills(&st.prefs.skill_drafts,&st.skills_query).len()});doc::advance(id==538,n);sync();true}
        ID_FIXTURE_REPLAY => { fixture_replay::open(hwnd); true },
        ID_SEARCH_EDIT | ID_FILTER_BTN | ID_CLEAR_BTN => {
            if windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, ID_DETAIL as i32)
                .is_null()
            {
                return true;
            }
            if id == ID_CLEAR_BTN {
                set_text(hwnd, ID_SEARCH_EDIT, "");
            }
            let new_q = get_text(hwnd, ID_SEARCH_EDIT);
            let (labels, detail, has_sel, is_draft, idx) = STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.skills_query = new_q;
                let list = filtered_skills(&st.prefs.skill_drafts, &st.skills_query);
                let idx = list
                    .iter()
                    .position(|item| Some(&item.id) == st.skills_selected_id.as_ref())
                    .unwrap_or(0);
                st.skills_selected_idx = idx;
                let item = list.get(idx);
                if let Some(item) = item {
                    st.skills_selected_id = Some(item.id.clone());
                }
                let (d, hs, idr) = format_skill_detail(item);
                (list_labels(&list), d, hs, idr, idx)
            });
            doc::reset();sync();
            set_list_items(hwnd, ID_LIST, &labels, idx);
            set_multi_text(hwnd, ID_DETAIL, &detail);
            set_enabled(hwnd, ID_LOAD_BTN, has_sel);
            set_enabled(hwnd, ID_DELETE_BTN, is_draft);
            true
        }
        ID_LIST => {
            if let Some(sel) = get_list_sel(hwnd, ID_LIST) {
                let update = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if sel == st.skills_selected_idx {
                        return None;
                    }
                    st.skills_selected_idx = sel;
                    let list = filtered_skills(&st.prefs.skill_drafts, &st.skills_query);
                    let chosen = list.get(sel);
                    st.skills_selected_id = chosen.map(|x| x.id.clone());
                    Some(format_skill_detail(chosen))
                });
                sync();
                if let Some((detail, has_sel, is_draft)) = update {
                    set_multi_text(hwnd, ID_DETAIL, &detail);
                    set_enabled(hwnd, ID_LOAD_BTN, has_sel);
                    set_enabled(hwnd, ID_DELETE_BTN, is_draft);
                }
            }
            true
        }
        ID_NEW_BTN => {
            skills_ui::keyboard::capture_return_control(ID_NEW_BTN);
            STATE.with(|s| {
                s.borrow_mut().skill_form = SkillCreatorForm::default();
            });
            crate::show_view(hwnd, 4);
            true
        }
        ID_LOAD_BTN => {
            skills_ui::keyboard::capture_return_control(ID_LOAD_BTN);
            let loaded = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let list = filtered_skills(&st.prefs.skill_drafts, &st.skills_query);
                let Some(sk) = list.get(st.skills_selected_idx).cloned() else {
                    return false;
                };
                let action_idx = ALLOWED_SKILL_ACTIONS
                    .iter()
                    .position(|&a| a == sk.action)
                    .unwrap_or(1);
                st.skill_form = SkillCreatorForm {
                    name: sk.name,
                    version: sk.version,
                    scope: sk.scope,
                    purpose: sk.purpose,
                    parameters: sk.parameters.join(", "),
                    preconditions: sk.preconditions.join(", "),
                    target_role: sk.target_role,
                    target_name: sk.target_name,
                    bounded_wait_ms: sk.bounded_wait_ms.to_string(),
                    action_index: action_idx,
                    verification: sk.verification,
                    require_confirmation: sk.require_confirmation,
                    exclude_passwords: sk.exclude_passwords,
                    output_text: "Loaded skill into Skill Creator.".into(),
                };
                true
            });
            if loaded {
                crate::show_view(hwnd, 4);
            }
            true
        }
        ID_DELETE_BTN => {
            let (labels, detail, has_sel, is_draft) = STATE.with(|s| {
                let mut st = s.borrow_mut();
                if let Some(ref sid) = st.skills_selected_id.clone() {
                    st.prefs.skill_drafts.retain(|d| &d.id != sid);
                    save_prefs(&st.prefs);
                }
                st.skills_selected_idx = 0;
                let list = filtered_skills(&st.prefs.skill_drafts, &st.skills_query);
                st.skills_selected_id = list.first().map(|x| x.id.clone());
                let (d, hs, idr) = format_skill_detail(list.first());
                (list_labels(&list), d, hs, idr)
            });
            sync();
            set_list_items(hwnd, ID_LIST, &labels, 0);
            set_multi_text(hwnd, ID_DETAIL, &detail);
            set_enabled(hwnd, ID_LOAD_BTN, has_sel);
            set_enabled(hwnd, ID_DELETE_BTN, is_draft);
            true
        }
        _ => false,
    }
}
