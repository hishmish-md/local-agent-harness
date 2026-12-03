use super::{
    btn, checkbox, combo,
    data::{
        sample_skills, validate_declarative_skill, SkillRecord, SkillValidation,
        ALLOWED_SKILL_ACTIONS,
    },
    edit_line, edit_multi, get_check, get_combo_sel, get_text, lbl,
    set_check, set_combo_sel, set_enabled, set_multi_text, set_text,
    skills::skills_ui::{keyboard, validation},
    state::{
        data_dir, load_prefs_into_state, save_prefs, AppState, SkillCreatorForm, WorkbenchPrefs,
        STATE,
    },
};
use std::{fs, io::Write, path::Path};
use windows_sys::Win32::Foundation::HWND;

const ID_LBL_NAME: usize = 550;
const ID_NAME: usize = 551;
const ID_LBL_VER: usize = 552;
const ID_VER: usize = 553;
const ID_LBL_SCOPE: usize = 554;
const ID_SCOPE: usize = 555;
const ID_LBL_PURPOSE: usize = 556;
const ID_PURPOSE: usize = 557;
const ID_LBL_PARAMS: usize = 558;
const ID_PARAMS: usize = 559;
const ID_LBL_PRECOND: usize = 560;
const ID_PRECOND: usize = 561;
const ID_LBL_ROLE: usize = 562;
const ID_ROLE: usize = 563;
const ID_LBL_TNAME: usize = 564;
const ID_TNAME: usize = 565;
const ID_LBL_WAIT: usize = 566;
const ID_WAIT: usize = 567;
const ID_LBL_ACTION: usize = 568;
const ID_ACTION: usize = 569;
const ID_LBL_VERIFY: usize = 570;
const ID_VERIFY: usize = 571;
const ID_CHK_CONFIRM: usize = 572;
const ID_CHK_EXCL_PW: usize = 573;
const ID_VALIDATE_BTN: usize = 574;
const ID_SAVE_BTN: usize = 575;
const ID_EXPORT_BTN: usize = 576;
const ID_RESET_BTN: usize = 577;
const ID_APPROVE_BTN: usize = 578;
const ID_OUTPUT: usize = 579;
const ID_RELOAD_BTN: usize = 580;

fn parse_list(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.starts_with('[') {
        if let Ok(serde_json::Value::Array(items)) =
            serde_json::from_str::<serde_json::Value>(trimmed)
        {
            return items
                .into_iter()
                .filter_map(|item| match item {
                    serde_json::Value::Null => None,
                    serde_json::Value::String(s) => {
                        let t = s.trim().to_string();
                        if t.is_empty() {
                            None
                        } else {
                            Some(t)
                        }
                    }
                    other => {
                        let t = other.to_string().trim().to_string();
                        if t.is_empty() {
                            None
                        } else {
                            Some(t)
                        }
                    }
                })
                .collect();
        }
    }
    trimmed
        .split([',', '\n'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_wait_ms(raw: &str) -> Result<i64, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    match trimmed.parse::<f64>() {
        Ok(v) if v.is_finite() => {
            let rounded = v.round();
            if rounded < (i64::MIN as f64) {
                Ok(i64::MIN)
            } else if rounded > (i64::MAX as f64) {
                Ok(i64::MAX)
            } else {
                Ok(rounded as i64)
            }
        }
        _ => Err("boundedWaitMs must be a finite number between 100 and 30000.".into()),
    }
}

unsafe fn read_form(hwnd: HWND) -> SkillCreatorForm {
    SkillCreatorForm {
        name: get_text(hwnd, ID_NAME),
        version: get_text(hwnd, ID_VER),
        scope: get_text(hwnd, ID_SCOPE),
        purpose: get_text(hwnd, ID_PURPOSE),
        parameters: get_text(hwnd, ID_PARAMS),
        preconditions: get_text(hwnd, ID_PRECOND),
        target_role: get_text(hwnd, ID_ROLE),
        target_name: get_text(hwnd, ID_TNAME),
        bounded_wait_ms: get_text(hwnd, ID_WAIT),
        action_index: get_combo_sel(hwnd, ID_ACTION).unwrap_or(usize::MAX),
        verification: get_text(hwnd, ID_VERIFY),
        require_confirmation: get_check(hwnd, ID_CHK_CONFIRM),
        exclude_passwords: get_check(hwnd, ID_CHK_EXCL_PW),
        output_text: String::new(),
    }
}

fn form_to_record(f: &SkillCreatorForm) -> SkillRecord {
    let wait = parse_wait_ms(&f.bounded_wait_ms).unwrap_or(3000);
    let action = ALLOWED_SKILL_ACTIONS
        .get(f.action_index)
        .copied()
        .unwrap_or("");
    SkillRecord {
        id: "draft-skill".into(),
        name: f.name.clone(),
        version: f.version.clone(),
        scope: f.scope.clone(),
        status: "local_draft".into(),
        purpose: f.purpose.clone(),
        parameters: parse_list(&f.parameters),
        preconditions: parse_list(&f.preconditions),
        target_role: f.target_role.clone(),
        target_name: f.target_name.clone(),
        bounded_wait_ms: wait,
        action: action.into(),
        verification: f.verification.clone(),
        require_confirmation: f.require_confirmation,
        exclude_passwords: f.exclude_passwords,
    }
}

fn validate_form(f: &SkillCreatorForm) -> SkillValidation {
    let mut res = validate_declarative_skill(&form_to_record(f));
    if let Err(msg) = parse_wait_ms(&f.bounded_wait_ms) {
        res.errors.push(msg);
        res.valid = false;
    }
    res
}

fn format_record_output(
    valid: bool,
    errors: &[String],
    warnings: &[String],
    record: &SkillRecord,
    extra: Option<&str>,
) -> String {
    let mut lines = Vec::new();
    lines.push(if valid {
        "Status: VALID declarative skill".into()
    } else {
        "Status: VALIDATION FAILED".into()
    });
    for e in errors {
        lines.push(format!("Error: {}", e));
    }
    for w in warnings {
        lines.push(format!("Warning: {}", w));
    }
    if let Some(msg) = extra {
        lines.push(msg.into());
    }
    let json_text = serde_json::to_string_pretty(&record.to_json_value()).unwrap_or_default();
    lines.push(format!("\nNormalized JSON:\n{}", json_text));
    lines.join("\n")
}

fn format_validation_output(
    f: &SkillCreatorForm,
    extra: Option<&str>,
) -> (bool, SkillRecord, String) {
    let res = validate_form(f);
    let out = format_record_output(
        res.valid,
        &res.errors,
        &res.warnings,
        &res.normalized,
        extra,
    );
    (res.valid, res.normalized, out)
}

fn record_to_form(sk: &SkillRecord) -> SkillCreatorForm {
    let action_index = ALLOWED_SKILL_ACTIONS
        .iter()
        .position(|&a| a == sk.action)
        .unwrap_or(1);
    SkillCreatorForm {
        name: sk.name.clone(),
        version: if sk.version.is_empty() {
            "0.1.0".into()
        } else {
            sk.version.clone()
        },
        scope: if sk.scope.is_empty() {
            "workspace".into()
        } else {
            sk.scope.clone()
        },
        purpose: sk.purpose.clone(),
        parameters: sk.parameters.join(", "),
        preconditions: sk.preconditions.join(", "),
        target_role: sk.target_role.clone(),
        target_name: sk.target_name.clone(),
        bounded_wait_ms: sk.bounded_wait_ms.to_string(),
        action_index,
        verification: sk.verification.clone(),
        require_confirmation: sk.require_confirmation,
        exclude_passwords: sk.exclude_passwords,
        output_text: String::new(),
    }
}

fn save_draft_to_prefs(
    form: &SkillCreatorForm,
    prefs: &mut WorkbenchPrefs,
    ts_ms: u128,
) -> (bool, Option<String>, String) {
    let res = validate_form(form);
    if !res.valid {
        let out =
            format_record_output(res.valid, &res.errors, &res.warnings, &res.normalized, None);
        return (false, None, out);
    }

    let base_id = format!("draft-{}", ts_ms);
    let mut saved_id = base_id.clone();
    let mut suffix = 1usize;
    while prefs.skill_drafts.iter().any(|d| d.id == saved_id) {
        saved_id = format!("{}-{}", base_id, suffix);
        suffix += 1;
    }

    let mut norm = res.normalized;
    norm.id = saved_id.clone();
    norm.status = "local_draft".into();
    let out = format_record_output(
        true,
        &res.errors,
        &res.warnings,
        &norm,
        Some("Saved locally as Unapproved local draft | Demo only."),
    );
    prefs.skill_drafts.push(norm);
    (true, Some(saved_id), out)
}

fn export_slug(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let clean_slug = slug.trim_matches('-');
    format!(
        "{}.json",
        if clean_slug.is_empty() {
            "skill-draft"
        } else {
            clean_slug
        }
    )
}

fn export_draft_to_dir(form: &SkillCreatorForm, exports_dir: &Path) -> (bool, String) {
    let (valid, norm, out) = format_validation_output(form, None);
    if !valid {
        return (false, out);
    }
    let filename = export_slug(&norm.name);
    let msg = if fs::create_dir_all(exports_dir).is_ok() {
        let p = exports_dir.join(&filename);
        let json_text = serde_json::to_string_pretty(&norm.to_json_value()).unwrap_or_default();
        match fs::File::create(&p).and_then(|mut f| f.write_all(json_text.as_bytes())) {
            Ok(_) => format!("Exported local JSON file: {}", filename),
            Err(_) => "Could not write local JSON export file.".into(),
        }
    } else {
        "Could not create local exports directory.".into()
    };
    let (_, _, final_out) = format_validation_output(form, Some(&msg));
    (true, final_out)
}

fn reload_draft_from_state(st: &AppState) -> Option<(SkillCreatorForm, String)> {
    let chosen = st
        .skills_selected_id
        .as_ref()
        .and_then(|sid| {
            st.prefs
                .skill_drafts
                .iter()
                .find(|d| &d.id == sid)
                .cloned()
                .or_else(|| sample_skills().into_iter().find(|s| &s.id == sid))
        })
        .or_else(|| st.prefs.skill_drafts.last().cloned())?;

    let mut form = record_to_form(&chosen);
    let (_, _, out) =
        format_validation_output(&form, Some("Reloaded saved draft into Skill Creator."));
    form.output_text = out.clone();
    Some((form, out))
}

// The state and export keep the complete record. Only the display is split.
unsafe fn present_output(hwnd: HWND, full: &str) {
    let (status, json) = full.rsplit_once("\n\nNormalized JSON:\n").unwrap_or((full, ""));
    set_multi_text(hwnd, 584, status);
    set_multi_text(hwnd, ID_OUTPUT, json);
}

unsafe fn apply_form_to_controls(hwnd: HWND, f: &SkillCreatorForm) {
    set_text(hwnd, ID_NAME, &f.name);
    set_text(hwnd, ID_VER, &f.version);
    set_text(hwnd, ID_SCOPE, &f.scope);
    set_text(hwnd, ID_PURPOSE, &f.purpose);
    set_text(hwnd, ID_PARAMS, &f.parameters);
    set_text(hwnd, ID_PRECOND, &f.preconditions);
    set_text(hwnd, ID_ROLE, &f.target_role);
    set_text(hwnd, ID_TNAME, &f.target_name);
    set_text(hwnd, ID_WAIT, &f.bounded_wait_ms);
    set_combo_sel(hwnd, ID_ACTION, f.action_index);
    set_text(hwnd, ID_VERIFY, &f.verification);
    set_check(hwnd, ID_CHK_CONFIRM, f.require_confirmation);
    set_check(hwnd, ID_CHK_EXCL_PW, f.exclude_passwords);
    present_output(hwnd, &f.output_text);
}

pub unsafe fn render(hwnd: HWND) {
    let f = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let default_placeholder = SkillCreatorForm::default().output_text;
        if st.skill_form.output_text.is_empty()
            || st.skill_form.output_text == default_placeholder
            || st.skill_form.output_text
                == "Loaded into Skill Creator. Click Validate or Save Draft."
        {
            let (_, _, preview) = format_validation_output(&st.skill_form, None);
            st.skill_form.output_text = preview;
        }
        st.skill_form.clone()
    });

    use super::isolation_cards::{font, Font};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_SETFONT};
    let heading = lbl(hwnd, "Skill Creator", 195, 150, 610, 28, 582);
    SendMessageW(heading, WM_SETFONT, font(Font::Heading) as _, 0);
    lbl(hwnd, "Skill name", 195, 185, 82, 18, ID_LBL_NAME);
    edit_line(hwnd, &f.name, 281, 182, 155, 22, ID_NAME);
    lbl(hwnd, "Version", 446, 185, 63, 18, ID_LBL_VER);
    edit_line(hwnd, &f.version, 512, 182, 65, 22, ID_VER);
    lbl(hwnd, "Scope", 585, 185, 52, 18, ID_LBL_SCOPE);
    edit_line(hwnd, &f.scope, 641, 182, 164, 22, ID_SCOPE);

    lbl(hwnd, "Purpose", 195, 212, 82, 18, ID_LBL_PURPOSE);
    edit_line(hwnd, &f.purpose, 281, 209, 524, 22, ID_PURPOSE);

    lbl(hwnd, "Parameters", 195, 239, 82, 18, ID_LBL_PARAMS);
    edit_line(hwnd, &f.parameters, 281, 236, 184, 22, ID_PARAMS);
    lbl(hwnd, "Preconditions", 475, 239, 102, 18, ID_LBL_PRECOND);
    edit_line(hwnd, &f.preconditions, 582, 236, 223, 22, ID_PRECOND);

    lbl(hwnd, "Target role", 195, 266, 82, 18, ID_LBL_ROLE);
    edit_line(hwnd, &f.target_role, 281, 263, 98, 22, ID_ROLE);
    lbl(hwnd, "Target name", 387, 266, 91, 18, ID_LBL_TNAME);
    edit_line(hwnd, &f.target_name, 482, 263, 120, 22, ID_TNAME);
    lbl(hwnd, "Wait (ms)", 610, 266, 75, 18, ID_LBL_WAIT);
    edit_line(hwnd, &f.bounded_wait_ms, 690, 263, 115, 22, ID_WAIT);

    lbl(hwnd, "Action", 195, 293, 82, 18, ID_LBL_ACTION);
    combo(
        hwnd,
        281,
        290,
        140,
        140,
        ID_ACTION,
        &ALLOWED_SKILL_ACTIONS,
        f.action_index,
    );
    lbl(hwnd, "Verification", 430, 293, 94, 18, ID_LBL_VERIFY);
    edit_line(hwnd, &f.verification, 528, 290, 277, 22, ID_VERIFY);

    checkbox(
        hwnd,
        "Require confirmation",
        195,
        318,
        170,
        20,
        ID_CHK_CONFIRM,
        f.require_confirmation,
    );
    checkbox(
        hwnd,
        "Exclude passwords",
        375,
        318,
        160,
        20,
        ID_CHK_EXCL_PW,
        f.exclude_passwords,
    );
    btn(
        hwnd,
        "Back to Skills",
        545,
        316,
        125,
        22,
        keyboard::ID_CREATOR_RETURN_BTN,
    );

    btn(hwnd, "Validate", 195, 344, 85, 25, ID_VALIDATE_BTN);
    btn(hwnd, "Save Draft", 286, 344, 95, 25, ID_SAVE_BTN);
    btn(hwnd, "Export JSON", 387, 344, 100, 25, ID_EXPORT_BTN);
    btn(hwnd, "Reset", 493, 344, 75, 25, ID_RESET_BTN);
    btn(
        hwnd,
        "Approve (CLI only)",
        574,
        344,
        140,
        25,
        ID_APPROVE_BTN,
    );
    for id in [572, 573] { crate::roadmap_ui::interior::checkbox_style(windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd,id)); }
    set_enabled(hwnd, ID_APPROVE_BTN, false);
    btn(hwnd, "Reload", 720, 344, 85, 25, ID_RELOAD_BTN);

    use super::isolation_cards::pane;
    for (caption, label, field, x, width, face) in [
        ("Validation", 583, 584, 195, 218, Font::Body),
        ("Normalized JSON", 585, ID_OUTPUT, 425, 380, Font::Code),
    ] {
        let title = lbl(hwnd, caption, x, 376, width, 20, label);
        SendMessageW(title, WM_SETFONT, font(Font::Title) as _, 0);
        pane(edit_multi(hwnd, "", x, 400, width, 114, field, true), face);
    }
    present_output(hwnd, &f.output_text);
}

pub unsafe fn command(hwnd: HWND, id: usize) -> bool {
    match id {
        id if validation::is_editable_field_id(id) => {
            if windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd, ID_OUTPUT as i32)
                .is_null()
            {
                return true;
            }
            let mut form = read_form(hwnd);
            let (_, _, out) = format_validation_output(&form, None);
            form.output_text = out.clone();
            STATE.with(|s| s.borrow_mut().skill_form = form);
            present_output(hwnd, &out);
            true
        }
        keyboard::ID_CREATOR_RETURN_BTN => {
            keyboard::mark_return_to_skills();
            crate::show_view(hwnd, 3);
            crate::native_layout::reveal_focus(hwnd,crate::RAIL_COLLAPSED.get());
            true
        }
        ID_VALIDATE_BTN | ID_ACTION | ID_CHK_CONFIRM | ID_CHK_EXCL_PW => {
            let mut form = read_form(hwnd);
            let res = validation::validate_form_canonical(&form);
            let out = validation::format_validation_display(
                res.valid,
                &res.errors,
                &res.warnings,
                &res.normalized,
                None,
            );
            form.output_text = out.clone();
            STATE.with(|s| s.borrow_mut().skill_form = form);
            present_output(hwnd, &out);
            if id == ID_VALIDATE_BTN && !res.valid {
                if let Some(target) = keyboard::first_invalid_control_id(&res.errors) {
                    keyboard::focus_control(hwnd, target);
                }
            }
            true
        }
        ID_SAVE_BTN => {
            let mut form = read_form(hwnd);
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            let final_out = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let (saved, saved_id, out) = save_draft_to_prefs(&form, &mut st.prefs, ts);
                if saved {
                    if let Some(sid) = saved_id {
                        st.skills_selected_id = Some(sid);
                    }
                    save_prefs(&st.prefs);
                }
                form.output_text = out.clone();
                st.skill_form = form;
                out
            });
            present_output(hwnd, &final_out);
            true
        }
        ID_EXPORT_BTN => {
            let mut form = read_form(hwnd);
            let dir = data_dir().join("exports");
            let (_, final_out) = export_draft_to_dir(&form, &dir);
            form.output_text = final_out.clone();
            STATE.with(|s| s.borrow_mut().skill_form = form);
            present_output(hwnd, &final_out);
            true
        }
        ID_RELOAD_BTN => {
            let reloaded = STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.loaded = false;
                load_prefs_into_state(&mut st);
                if let Some((form, out)) = reload_draft_from_state(&st) {
                    st.skill_form = form.clone();
                    Some((form, out))
                } else {
                    None
                }
            });
            if let Some((form, _)) = reloaded {
                apply_form_to_controls(hwnd, &form);
            } else {
                let mut form = read_form(hwnd);
                let (_, _, out) =
                    format_validation_output(&form, Some("No saved draft selected to reload."));
                form.output_text = out.clone();
                STATE.with(|s| s.borrow_mut().skill_form = form);
                present_output(hwnd, &out);
            }
            true
        }
        ID_RESET_BTN => {
            let mut def = SkillCreatorForm::default();
            let (_, _, out) = format_validation_output(&def, None);
            def.output_text = out;
            apply_form_to_controls(hwnd, &def);
            STATE.with(|s| s.borrow_mut().skill_form = def);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_synthetic_form() -> SkillCreatorForm {
        SkillCreatorForm {
            name: "export-local-report".into(),
            version: "0.1.0".into(),
            scope: "workspace".into(),
            purpose: "Export a synthetic local report without network access.".into(),
            parameters: r#"["target_path", "format"]"#.into(),
            preconditions: "Workspace mounted read-only, Consent granted".into(),
            target_role: "button".into(),
            target_name: "Export".into(),
            bounded_wait_ms: "250".into(),
            action_index: 3, // click_target
            verification: "Status banner updates to Exported".into(),
            require_confirmation: true,
            exclude_passwords: true,
            output_text: String::new(),
        }
    }

    #[test]
    fn synthetic_positive_json_and_csv_lists_validate_and_save_reload_roundtrip() {
        let form = valid_synthetic_form();
        let res = validate_form(&form);
        assert!(res.valid, "Expected valid form, errors: {:?}", res.errors);
        assert_eq!(res.normalized.parameters, vec!["target_path", "format"]);
        assert_eq!(
            res.normalized.preconditions,
            vec!["Workspace mounted read-only", "Consent granted"]
        );
        assert_eq!(res.normalized.action, "click_target");
        assert_eq!(res.normalized.bounded_wait_ms, 250);

        let mut prefs = WorkbenchPrefs::default();
        let (saved1, id1, out1) = save_draft_to_prefs(&form, &mut prefs, 12345);
        assert!(saved1);
        let id1 = id1.expect("saved id");
        assert_eq!(id1, "draft-12345");
        assert!(out1.contains("Saved locally as Unapproved local draft | Demo only."));
        assert!(out1.contains("\"status\": \"local_draft\""));
        assert!(out1.contains("\"id\": \"draft-12345\""));

        // Duplicate timestamp collision produces unique ID
        let (saved2, id2, _) = save_draft_to_prefs(&form, &mut prefs, 12345);
        assert!(saved2);
        assert_eq!(id2.as_deref(), Some("draft-12345-1"));
        assert_eq!(prefs.skill_drafts.len(), 2);

        // Reload roundtrip from state
        let st = AppState {
            prefs,
            skills_selected_id: Some(id1),
            ..Default::default()
        };
        let (reloaded, reload_out) = reload_draft_from_state(&st).expect("reloaded draft");
        assert_eq!(reloaded.name, "export-local-report");
        assert_eq!(reloaded.parameters, "target_path, format");
        assert_eq!(reloaded.action_index, 3);
        assert!(reload_out.contains("Reloaded saved draft into Skill Creator."));
    }

    #[test]
    fn synthetic_positive_export_writes_private_temp_without_path_disclosure() {
        let form = valid_synthetic_form();
        let tmp_dir =
            std::env::temp_dir().join(format!("crew_skill_creator_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);

        let (ok, out) = export_draft_to_dir(&form, &tmp_dir);
        assert!(ok, "Expected export success, got: {}", out);
        assert!(out.contains("Exported local JSON file: export-local-report.json"));
        assert!(
            !out.contains(&tmp_dir.to_string_lossy().to_string()),
            "Export output must not disclose full filesystem path"
        );

        let exported_file = tmp_dir.join("export-local-report.json");
        let raw = fs::read_to_string(&exported_file).expect("exported json");
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        assert_eq!(parsed["name"], "export-local-report");
        assert_eq!(parsed["action"], "click_target");

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn invalid_counterexamples_rejected_and_never_saved_or_exported() {
        // 1. Non-numeric boundedWaitMs must not silently default to 250
        let mut bad_wait = valid_synthetic_form();
        bad_wait.bounded_wait_ms = "abc".into();
        let res = validate_form(&bad_wait);
        assert!(!res.valid);
        assert!(res
            .errors
            .iter()
            .any(|e| e.contains("boundedWaitMs must be a finite number")));

        // 2. Empty boundedWaitMs treated as 0 (out of 100..30000)
        let mut empty_wait = valid_synthetic_form();
        empty_wait.bounded_wait_ms = "".into();
        let res = validate_form(&empty_wait);
        assert!(!res.valid);
        assert!(res
            .errors
            .iter()
            .any(|e| e.contains("boundedWaitMs (0) must be within 100..30000")));

        // 3. Out-of-bounds action_index must not silently coerce to fill_text
        let mut bad_action = valid_synthetic_form();
        bad_action.action_index = 99;
        let res = validate_form(&bad_action);
        assert!(!res.valid);
        assert!(res
            .errors
            .iter()
            .any(|e| e.contains("not in the allowlisted declarative set")));

        // 4. exclude_passwords = false must fail
        let mut no_pw_excl = valid_synthetic_form();
        no_pw_excl.exclude_passwords = false;
        let res = validate_form(&no_pw_excl);
        assert!(!res.valid);
        assert!(res
            .errors
            .iter()
            .any(|e| e.contains("excludePasswords must be true")));

        // 5. Forbidden script/network marker must fail and refuse save/export
        let mut script_form = valid_synthetic_form();
        script_form.purpose = "Run powershell -Command Get-Process".into();
        let mut prefs = WorkbenchPrefs::default();
        let (saved, saved_id, save_out) = save_draft_to_prefs(&script_form, &mut prefs, 999);
        assert!(!saved);
        assert!(saved_id.is_none());
        assert!(prefs.skill_drafts.is_empty());
        assert!(save_out.contains("Status: VALIDATION FAILED"));
        assert!(save_out.contains("forbidden"));

        let tmp_dir =
            std::env::temp_dir().join(format!("crew_skill_creator_bad_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        let (exported, _) = export_draft_to_dir(&script_form, &tmp_dir);
        assert!(!exported);
        assert!(!tmp_dir.exists());
    }
}
