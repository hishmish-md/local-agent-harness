use super::keyboard::{
    capture_return_control, first_invalid_control_id, mark_return_to_skills, step_selection,
    take_pending_return_control, FocusReturnTracker, ID_CREATOR_ACTION, ID_CREATOR_NAME,
    ID_CREATOR_OUTPUT, ID_CREATOR_PURPOSE, ID_CREATOR_TARGET, ID_CREATOR_VERIFY, ID_CREATOR_WAIT,
    ID_SKILLS_LIST,
};
use super::validation::{
    is_editable_field_id, DraftFingerprint, DraftValidationSession, EDITABLE_FIELD_IDS,
};
use crate::views::state::SkillCreatorForm;

fn sample_valid_draft() -> SkillCreatorForm {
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
        action_index: 3,
        verification: "Status banner updates to Exported".into(),
        require_confirmation: true,
        exclude_passwords: true,
        output_text: String::new(),
    }
}

#[test]
fn valid_draft_then_same_size_invalid_edit_shows_current_rejection_not_stale_success() {
    let mut session = DraftValidationSession::new();
    let valid_form = sample_valid_draft();

    let ok_snap = session.evaluate(&valid_form, None).clone();
    assert!(ok_snap.valid, "valid draft should pass");
    assert!(ok_snap
        .display_text
        .contains("Status: VALID declarative skill"));
    assert!(session.is_current_for(&valid_form));

    // Same-size invalid edit: "250" (3 bytes) -> "abc" (3 bytes).
    let mut invalid_wait = valid_form.clone();
    invalid_wait.bounded_wait_ms = "abc".into();
    assert_eq!(
        invalid_wait.bounded_wait_ms.len(),
        valid_form.bounded_wait_ms.len()
    );
    assert_ne!(
        DraftFingerprint::from_form(&invalid_wait),
        DraftFingerprint::from_form(&valid_form)
    );
    assert!(!session.is_current_for(&invalid_wait));

    let bad_snap = session.evaluate(&invalid_wait, None).clone();
    assert!(!bad_snap.valid);
    assert!(bad_snap.revision > ok_snap.revision);
    assert!(bad_snap.display_text.contains("Status: VALIDATION FAILED"));
    assert!(bad_snap.display_text.contains("boundedWaitMs"));
    assert!(!bad_snap
        .display_text
        .contains("Status: VALID declarative skill"));
    assert!(session.is_current_for(&invalid_wait));

    // Same-size invalid edit on target_name: "Export" (6 bytes) -> 6 spaces.
    let mut invalid_target = valid_form.clone();
    invalid_target.target_name = "      ".into();
    assert_eq!(
        invalid_target.target_name.len(),
        valid_form.target_name.len()
    );
    let bad_target = session.evaluate(&invalid_target, None);
    assert!(!bad_target.valid);
    assert!(bad_target
        .display_text
        .contains("Status: VALIDATION FAILED"));
    assert!(!bad_target
        .display_text
        .contains("Status: VALID declarative skill"));
}

#[test]
fn editable_field_ids_cover_all_text_inputs_for_live_revalidation() {
    assert_eq!(EDITABLE_FIELD_IDS.len(), 10);
    for id in EDITABLE_FIELD_IDS {
        assert!(is_editable_field_id(id), "expected editable id {}", id);
    }
    for non_edit in [505, 574, 575, 576, 577, 578, 579, 580, 581] {
        assert!(!is_editable_field_id(non_edit));
    }
}

#[test]
fn keyboard_selection_and_focus_return_roundtrip() {
    assert_eq!(step_selection(0, 0, 1), 0);
    assert_eq!(step_selection(0, 3, -1), 0);
    assert_eq!(step_selection(0, 3, 1), 1);
    assert_eq!(step_selection(2, 3, 5), 2);

    let mut tracker = FocusReturnTracker::default();
    assert_eq!(tracker.target_id(), ID_SKILLS_LIST);
    tracker.capture(507);
    assert_eq!(tracker.take_pending_target(), None);
    tracker.request_return();
    assert_eq!(tracker.take_pending_target(), Some(507));
    assert_eq!(tracker.take_pending_target(), None);

    capture_return_control(504);
    assert_eq!(take_pending_return_control(), None);
    mark_return_to_skills();
    assert_eq!(take_pending_return_control(), Some(504));
    assert_eq!(take_pending_return_control(), None);
}

#[test]
fn first_invalid_control_id_targets_exact_offending_field() {
    assert_eq!(
        first_invalid_control_id(&["Skill name is required.".into()]),
        Some(ID_CREATOR_NAME)
    );
    assert_eq!(
        first_invalid_control_id(&["Purpose is required.".into()]),
        Some(ID_CREATOR_PURPOSE)
    );
    assert_eq!(
        first_invalid_control_id(&["targetName is required.".into()]),
        Some(ID_CREATOR_TARGET)
    );
    assert_eq!(
        first_invalid_control_id(&["boundedWaitMs must be a finite number.".into()]),
        Some(ID_CREATOR_WAIT)
    );
    assert_eq!(
        first_invalid_control_id(&["action must be declarative.".into()]),
        Some(ID_CREATOR_ACTION)
    );
    assert_eq!(
        first_invalid_control_id(&["verification is required.".into()]),
        Some(ID_CREATOR_VERIFY)
    );
    assert_eq!(
        first_invalid_control_id(&["Unknown policy failure.".into()]),
        Some(ID_CREATOR_OUTPUT)
    );
    assert_eq!(first_invalid_control_id(&[]), None);
}
