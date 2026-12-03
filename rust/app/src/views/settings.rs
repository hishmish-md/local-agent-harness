mod controls;
mod tint;

use super::{
    btn, combo,
    data::{sanitize_display_name, REMAINING_GAPS},
    edit_line, edit_multi, get_combo_sel, get_text, lbl, set_combo_sel, set_enabled,
    set_multi_text, set_text,
    state::{reset_all_prefs, save_prefs, AppState, WorkbenchPrefs, STATE},
};
use std::cell::Cell;
use tint::Tint;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};

const ID_LBL_NAME: usize = 750;
const ID_NAME_EDIT: usize = 751;
const ID_SAVE_NAME_BTN: usize = 752;
const ID_LBL_AGENT: usize = 753;
const ID_AGENT_COMBO: usize = 754;
const ID_LBL_BACKDROP: usize = 755;
const ID_BACKDROP_COMBO: usize = 756;
const ID_LBL_TINT: usize = 757;
const ID_TINT_COMBO: usize = 758;
const ID_CLEAR_CHAT_BTN: usize = 759;
const ID_CLEAR_DRAFTS_BTN: usize = 760;
const ID_RESET_ALL_BTN: usize = 761;
const ID_OBSERVER_BTN: usize = 762;
const ID_PIPE_BTN: usize = 763;
const ID_STATUS_EDIT: usize = 764;
const ID_RESET_TINT_BTN: usize = 765;
const ID_CONFIRM_ACTION_BTN: usize = 766;
const ID_CANCEL_ACTION_BTN: usize = 767;

const BACKDROPS: [&str; 3] = ["standard", "subtle", "minimal"];
fn selected_tint(prefs: &WorkbenchPrefs) -> Tint {
    Tint::from_saved(&prefs.tint_preset, prefs.tint_hue.map(u64::from))
}

pub(super) fn normalized_tint(preset: &str, hue: Option<u64>) -> (&'static str, Option<u16>) {
    Tint::from_saved(preset, hue).parts()
}

pub(crate) fn active_accent(prefs: &WorkbenchPrefs) -> u32 {
    selected_tint(prefs).colorref()
}

fn update_tint(st: &mut AppState, tint: Tint) -> bool {
    let (preset, hue) = tint.parts();
    if st.prefs.tint_preset == preset && st.prefs.tint_hue == hue {
        return false;
    }
    preset.clone_into(&mut st.prefs.tint_preset);
    st.prefs.tint_hue = hue;
    true
}

pub(crate) unsafe fn handle_hue_scroll(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> bool {
    if STATE.with(|s| s.borrow().active_view) != 8 {
        return false;
    }
    let Some((hue, preview)) = controls::hue_scroll(hwnd, lp as HWND, (wp & 0xffff) as u32) else {
        return false;
    };
    let tint = Tint::from_saved("custom", Some(hue));
    let changed = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let changed = update_tint(&mut st, tint);
        if controls::should_persist(preview, changed) {
            save_prefs(&st.prefs);
            st.settings_status = format!("Custom hue saved: {}.", tint.color_label());
        } else if changed {
            st.settings_status = "Previewing custom hue.".into();
        }
        changed
    });
    if changed {
        set_pending_ui(hwnd, PendingAction::None);
        set_combo_sel(hwnd, ID_TINT_COMBO, usize::MAX);
        controls::sync(hwnd, tint, false);
    }
    update_status_box(hwnd);
    true
}

pub(crate) fn may_change_tint(id: usize) -> bool {
    matches!(
        id,
        ID_TINT_COMBO | ID_RESET_TINT_BTN | ID_CONFIRM_ACTION_BTN
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingAction {
    None,
    ClearChat,
    ClearDrafts,
    ResetAll,
}

thread_local! {
    static PENDING_ACTION: Cell<PendingAction> = const { Cell::new(PendingAction::None) };
}

fn format_settings_status(
    status_msg: &str,
    name: &str,
    agent: &str,
    backdrop: &str,
    tint: &str,
) -> String {
    let mut lines = Vec::new();
    lines.push(format!("Status: {}", status_msg));
    lines.push(format!(
        "Configured Prefs (persisted): displayName=\"{}\" | defaultAgent={} | backdrop={} | tint={}",
        name, agent, backdrop, tint
    ));
    lines.push(
        "Rendering Note: tint applies to the native rail unless Windows high contrast is enabled. Backdrop is saved but not rendered."
            .into(),
    );
    lines.push("\nActive Offline Guardrails:".into());
    lines.push("  - Zero network calls (offline native workbench)".into());
    lines.push(
        "  - No live model weights loaded (DEFAULT_RELEASE_CONFIG.manifest_sha256 = None)".into(),
    );
    lines.push("  - Password & secret fields excluded from declarative skill drafts".into());
    lines.push("\nRemaining Unbuilt Workstream Gaps:".into());
    for g in &REMAINING_GAPS {
        lines.push(format!("  - {} [{}]: {}", g.title, g.status, g.detail));
    }
    lines.join("\n")
}

fn apply_display_name(st: &mut AppState, raw: &str) -> String {
    let clean = sanitize_display_name(raw);
    st.prefs.display_name = clean.clone();
    st.settings_status = format!("Display name updated to \"{}\".", clean);
    clean
}

fn apply_default_agent(st: &mut AppState, sel: usize) -> bool {
    let rows=crate::roster::entries();let Some((key,name))=rows.get(sel) else{return false;};
    let next=if sel<4{name}else{key}; // preserve the legacy built-in preference encoding
    if &st.prefs.default_agent==next{return false;}
    st.prefs.default_agent=next.clone();st.chat_agent_index=sel;
    st.settings_status = format!("Default chat agent set to {}.", st.prefs.default_agent);
    true
}

fn apply_backdrop_mode(st: &mut AppState, sel: usize) -> bool {
    let next = BACKDROPS.get(sel).copied().unwrap_or("standard");
    if st.prefs.backdrop_mode == next {
        return false;
    }
    st.prefs.backdrop_mode = next.into();
    st.settings_status = format!(
        "Backdrop mode configured to {} (persisted; shared renderer does not repaint Win32 surface).",
        next
    );
    true
}

fn apply_tint_preset(st: &mut AppState, sel: usize) -> bool {
    let Some(tint) = Tint::from_index(sel) else {
        return false;
    };
    if !update_tint(st, tint) {
        return false;
    }
    st.settings_status = format!("Tint preset saved: {}.", tint.parts().0);
    true
}

fn reset_tint_to_violet(st: &mut AppState) {
    update_tint(st, Tint::DEFAULT);
    st.settings_status = "Tint preset reset to violet.".into();
}

fn request_pending_action(st: &mut AppState, action: PendingAction) -> PendingAction {
    st.settings_status = match action {
        PendingAction::None => return PendingAction::None,
        PendingAction::ClearChat => {
            "Confirm clearing local chat history? Click Confirm Action to proceed or Cancel to keep existing data."
                .into()
        }
        PendingAction::ClearDrafts => {
            "Confirm clearing local skill drafts? Click Confirm Action to proceed or Cancel to keep existing data."
                .into()
        }
        PendingAction::ResetAll => {
            "Confirm resetting all local data? Click Confirm Action to proceed or Cancel to keep existing data."
                .into()
        }
    };
    action
}

fn cancel_pending_action(st: &mut AppState) {
    st.settings_status = "Pending clear/reset cancelled. Existing local data preserved.".into();
}

fn apply_clear_chat(st: &mut AppState) {
    st.prefs.chat_history.clear();
    st.chat_last_suggested_view = None;
    st.settings_status = "Local chat history cleared.".into();
}

fn apply_clear_drafts(st: &mut AppState) {
    st.prefs.skill_drafts.clear();
    st.skills_selected_id = None;
    st.skills_selected_idx = 0;
    st.settings_status = "Local skill drafts cleared.".into();
}

/// Executes a confirmed destructive action against `st` and returns whether
/// preferences were cleared/reset (requiring persistence or UI control sync).
fn execute_pending_action(st: &mut AppState, action: PendingAction) -> bool {
    match action {
        PendingAction::None => false,
        PendingAction::ClearChat => {
            apply_clear_chat(st);
            save_prefs(&st.prefs);
            true
        }
        PendingAction::ClearDrafts => {
            apply_clear_drafts(st);
            save_prefs(&st.prefs);
            true
        }
        PendingAction::ResetAll => {
            reset_all_prefs(st);
            true
        }
    }
}

pub unsafe fn render(hwnd: HWND) {
    PENDING_ACTION.with(|p| p.set(PendingAction::None));

    let (name, agent_idx, backdrop_idx, tint, status_text) = STATE.with(|s| {
        let st = s.borrow();
        let a_idx=crate::roster::preference_index(&st.prefs.default_agent);
        let b_idx = BACKDROPS
            .iter()
            .position(|&b| b == st.prefs.backdrop_mode)
            .unwrap_or(0);
        let tint = selected_tint(&st.prefs);
        let txt = format_settings_status(
            &st.settings_status,
            &st.prefs.display_name,
            &st.prefs.default_agent,
            &st.prefs.backdrop_mode,
            &st.prefs.tint_preset,
        );
        (st.prefs.display_name.clone(), a_idx, b_idx, tint, txt)
    });

    lbl(hwnd, "Display Name:", 195, 153, 85, 18, ID_LBL_NAME);
    edit_line(hwnd, &name, 285, 150, 210, 22, ID_NAME_EDIT);
    btn(hwnd, "Save Name", 502, 150, 95, 24, ID_SAVE_NAME_BTN);

    let rows=crate::roster::entries();let agent_names:Vec<_>=rows.iter().map(|r|r.1.as_str()).collect();
    lbl(hwnd,"Appearance && Defaults",195,175,610,18,771);
    lbl(hwnd, "Default Agent:", 195, 199, 85, 18, ID_LBL_AGENT);
    combo(
        hwnd,
        285,
        196,
        120,
        120,
        ID_AGENT_COMBO,
        &agent_names,
        agent_idx,
    );

    lbl(hwnd, "Backdrop:", 415, 199, 60, 18, ID_LBL_BACKDROP);
    combo(
        hwnd,
        480,
        196,
        110,
        110,
        ID_BACKDROP_COMBO,
        &BACKDROPS,
        backdrop_idx,
    );

    lbl(hwnd, "Tint:", 600, 199, 35, 18, ID_LBL_TINT);
    combo(
        hwnd,
        640,
        196,
        110,
        130,
        ID_TINT_COMBO,
        &Tint::PRESETS,
        tint.index().unwrap_or(usize::MAX),
    );
    controls::render(hwnd, tint);

    btn(
        hwnd,
        "Clear Chat History",
        195,
        246,
        130,
        25,
        ID_CLEAR_CHAT_BTN,
    );
    btn(
        hwnd,
        "Clear Skill Drafts",
        332,
        246,
        130,
        25,
        ID_CLEAR_DRAFTS_BTN,
    );
    btn(
        hwnd,
        "Reset All Local Data",
        469,
        246,
        145,
        25,
        ID_RESET_ALL_BTN,
    );
    btn(
        hwnd,
        "Reset Tint to Violet",
        621,
        246,
        145,
        25,
        ID_RESET_TINT_BTN,
    );

    btn(
        hwnd,
        "Confirm Action",
        195,
        278,
        150,
        24,
        ID_CONFIRM_ACTION_BTN,
    );
    btn(hwnd, "Cancel", 352, 278, 110, 24, ID_CANCEL_ACTION_BTN);
    set_enabled(hwnd, ID_CONFIRM_ACTION_BTN, false);
    set_enabled(hwnd, ID_CANCEL_ACTION_BTN, false);

    btn(
        hwnd,
        "Admin Observer Mode (in progress)",
        195,
        308,
        240,
        24,
        ID_OBSERVER_BTN,
    );
    btn(
        hwnd,
        "OS Pipe Broker Policy (in progress)",
        442,
        308,
        240,
        24,
        ID_PIPE_BTN,
    );
    set_enabled(hwnd, ID_OBSERVER_BTN, false);
    set_enabled(hwnd, ID_PIPE_BTN, false);

    for (id,txt) in [(773,"Settings"),(774,"Local Data"),(775,"Active"),(776,"No network dispatch from this preferences page."),(777,"Local only"),(778,"Appearance preferences do not load a model."),(779,"Excluded"),(780,"Password and secret fields are excluded from skill drafts.")] {lbl(hwnd,txt,195,360+(id as i32-773)*17,610,16,id);}
    lbl(hwnd,"Offline Guardrails && Role Boundaries",195,338,610,18,772);
    super::home::tab_exit::install(edit_multi(
        hwnd,
        &status_text,
        195,
        359,
        610,
        153,
        ID_STATUS_EDIT,
        true,
    ));
}

unsafe fn set_pending_ui(hwnd: HWND, action: PendingAction) {
    PENDING_ACTION.with(|p| p.set(action));
    let active = action != PendingAction::None;
    set_enabled(hwnd, ID_CONFIRM_ACTION_BTN, active);
    set_enabled(hwnd, ID_CANCEL_ACTION_BTN, active);
}

unsafe fn update_status_box(hwnd: HWND) {
    let txt = STATE.with(|s| {
        let st = s.borrow();
        format_settings_status(
            &st.settings_status,
            &st.prefs.display_name,
            &st.prefs.default_agent,
            &st.prefs.backdrop_mode,
            &st.prefs.tint_preset,
        )
    });
    set_multi_text(hwnd, ID_STATUS_EDIT, &txt);
}

pub unsafe fn command(hwnd: HWND, id: usize) -> bool {
    match id {
        ID_SAVE_NAME_BTN => {
            set_pending_ui(hwnd, PendingAction::None);
            let raw = get_text(hwnd, ID_NAME_EDIT);
            let clean = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let clean = apply_display_name(&mut st, &raw);
                save_prefs(&st.prefs);
                clean
            });
            set_text(hwnd, ID_NAME_EDIT, &clean);
            update_status_box(hwnd);
            true
        }
        ID_AGENT_COMBO => {
            if let Some(sel) = get_combo_sel(hwnd, ID_AGENT_COMBO) {
                let changed = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if apply_default_agent(&mut st, sel) {
                        save_prefs(&st.prefs);
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    set_pending_ui(hwnd, PendingAction::None);
                    update_status_box(hwnd);
                }
            }
            true
        }
        ID_BACKDROP_COMBO => {
            if let Some(sel) = get_combo_sel(hwnd, ID_BACKDROP_COMBO) {
                let changed = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if apply_backdrop_mode(&mut st, sel) {
                        save_prefs(&st.prefs);
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    set_pending_ui(hwnd, PendingAction::None);
                    update_status_box(hwnd);
                }
            }
            true
        }
        ID_TINT_COMBO => {
            if let Some(sel) = get_combo_sel(hwnd, ID_TINT_COMBO) {
                let changed = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if apply_tint_preset(&mut st, sel) {
                        controls::cancel_preview();
                        save_prefs(&st.prefs);
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    set_pending_ui(hwnd, PendingAction::None);
                    if let Some(tint) = Tint::from_index(sel) {
                        controls::sync(hwnd, tint, true);
                    }
                    update_status_box(hwnd);
                }
            }
            true
        }
        ID_RESET_TINT_BTN => {
            controls::cancel_preview();
            set_pending_ui(hwnd, PendingAction::None);
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                reset_tint_to_violet(&mut st);
                save_prefs(&st.prefs);
            });
            set_combo_sel(hwnd, ID_TINT_COMBO, 0);
            controls::sync(hwnd, Tint::DEFAULT, true);
            update_status_box(hwnd);
            true
        }
        ID_CLEAR_CHAT_BTN => {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                request_pending_action(&mut st, PendingAction::ClearChat);
            });
            set_pending_ui(hwnd, PendingAction::ClearChat);
            update_status_box(hwnd);
            true
        }
        ID_CLEAR_DRAFTS_BTN => {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                request_pending_action(&mut st, PendingAction::ClearDrafts);
            });
            set_pending_ui(hwnd, PendingAction::ClearDrafts);
            update_status_box(hwnd);
            true
        }
        ID_RESET_ALL_BTN => {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                request_pending_action(&mut st, PendingAction::ResetAll);
            });
            set_pending_ui(hwnd, PendingAction::ResetAll);
            update_status_box(hwnd);
            true
        }
        ID_CANCEL_ACTION_BTN => {
            let had_pending = PENDING_ACTION.with(|p| p.get() != PendingAction::None);
            set_pending_ui(hwnd, PendingAction::None);
            if had_pending {
                STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    cancel_pending_action(&mut st);
                });
                update_status_box(hwnd);
            }
            true
        }
        ID_CONFIRM_ACTION_BTN => {
            let action = PENDING_ACTION.with(|p| p.get());
            set_pending_ui(hwnd, PendingAction::None);
            let def_name = STATE.with(|s| {
                let mut st = s.borrow_mut();
                execute_pending_action(&mut st, action);
                st.prefs.display_name.clone()
            });
            if action == PendingAction::ResetAll {
                controls::cancel_preview();
                controls::sync(hwnd, Tint::DEFAULT, true);
                set_text(hwnd, ID_NAME_EDIT, &def_name);
                set_combo_sel(hwnd, ID_AGENT_COMBO, 0);
                set_combo_sel(hwnd, ID_BACKDROP_COMBO, 0);
                set_combo_sel(hwnd, ID_TINT_COMBO, 0);
            }
            update_status_box(hwnd);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::data::sample_skills;
    use crate::views::state::ChatEntry;

    fn sample_populated_state() -> AppState {
        let mut st = AppState::default();
        st.prefs.display_name = "Synthetic Tester".into();
        st.prefs.default_agent = "Auditor".into();
        st.chat_agent_index = 3;
        st.prefs.backdrop_mode = "minimal".into();
        st.prefs.tint_preset = "rose".into();
        st.prefs.chat_history.push(ChatEntry {
            role: "user".into(),
            agent: "Auditor".into(),
            text: "Synthetic prompt".into(),
            suggested_view: None,
            suggested_commands: Vec::new(),
        });
        st.prefs.skill_drafts = sample_skills();
        st.skills_selected_id = Some("skill-sample-1".into());
        st.skills_selected_idx = 1;
        st
    }

    #[test]
    fn settings_preferences_update_and_sanitize_synthetically() {
        let mut st = AppState::default();
        assert_eq!(
            apply_display_name(&mut st, "  Kai \n Mercer  "),
            "Kai Mercer"
        );
        assert_eq!(st.prefs.display_name, "Kai Mercer");
        assert_eq!(apply_display_name(&mut st, "   \t\n "), "hish");

        assert!(apply_default_agent(&mut st, 2));
        assert_eq!(st.prefs.default_agent, "Researcher");
        assert_eq!(st.chat_agent_index, 2);
        assert!(!apply_default_agent(&mut st, 2));

        assert!(apply_backdrop_mode(&mut st, 1));
        assert_eq!(st.prefs.backdrop_mode, "subtle");

        assert!(apply_tint_preset(&mut st, 4));
        assert_eq!(st.prefs.tint_preset, "sunset");

        reset_tint_to_violet(&mut st);
        assert_eq!(st.prefs.tint_preset, "violet");
    }

    #[test]
    fn cancelled_reset_keeps_all_unrelated_data() {
        let mut st = sample_populated_state();
        let pending = request_pending_action(&mut st, PendingAction::ResetAll);
        assert_eq!(pending, PendingAction::ResetAll);
        assert_eq!(st.prefs.display_name, "Synthetic Tester");
        assert_eq!(st.prefs.chat_history.len(), 1);
        assert!(!st.prefs.skill_drafts.is_empty());

        cancel_pending_action(&mut st);
        assert_eq!(st.prefs.display_name, "Synthetic Tester");
        assert_eq!(st.prefs.default_agent, "Auditor");
        assert_eq!(st.prefs.backdrop_mode, "minimal");
        assert_eq!(st.prefs.tint_preset, "rose");
        assert_eq!(st.prefs.chat_history.len(), 1);
        assert!(!st.prefs.skill_drafts.is_empty());
        assert_eq!(st.skills_selected_id.as_deref(), Some("skill-sample-1"));
        assert!(st.settings_status.contains("cancelled"));
    }

    #[test]
    fn deliberate_clear_chat_and_drafts_preserve_other_settings() {
        let mut st = sample_populated_state();
        let draft_count = st.prefs.skill_drafts.len();

        let pending = request_pending_action(&mut st, PendingAction::ClearChat);
        assert_eq!(pending, PendingAction::ClearChat);
        assert_eq!(st.prefs.chat_history.len(), 1);

        apply_clear_chat(&mut st);
        assert!(st.prefs.chat_history.is_empty());
        assert_eq!(st.prefs.display_name, "Synthetic Tester");
        assert_eq!(st.prefs.default_agent, "Auditor");
        assert_eq!(st.prefs.backdrop_mode, "minimal");
        assert_eq!(st.prefs.tint_preset, "rose");
        assert_eq!(st.prefs.skill_drafts.len(), draft_count);

        let pending_drafts = request_pending_action(&mut st, PendingAction::ClearDrafts);
        assert_eq!(pending_drafts, PendingAction::ClearDrafts);
        assert_eq!(st.prefs.skill_drafts.len(), draft_count);

        apply_clear_drafts(&mut st);
        assert!(st.prefs.skill_drafts.is_empty());
        assert_eq!(st.skills_selected_id, None);
        assert_eq!(st.skills_selected_idx, 0);
        assert_eq!(st.prefs.display_name, "Synthetic Tester");
        assert_eq!(st.prefs.default_agent, "Auditor");
    }

    #[test]
    fn status_text_distinguishes_configured_tint_from_applied_rendering() {
        let txt = format_settings_status("Ready", "Kai", "Coder", "subtle", "cobalt");
        assert!(txt.contains("Configured Prefs (persisted):"));
        assert!(txt.contains("tint=cobalt"));
        assert!(txt.contains("tint applies to the native rail"));
        assert!(txt.contains("Backdrop is saved but not rendered"));
        assert!(!txt.contains("Active Prefs:"));
    }
}