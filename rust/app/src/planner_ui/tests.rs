//! Unit, restart persistence, same-count assignment regression, and dialog capture tests.

use super::agent_dialog::capture_agent_dialog;
use super::state::{format_display_day, is_valid_iso_day, PlannerState};
use super::store::{load_or_default, save_atomic};
use super::task_dialog::capture_today_tasks;
use std::fs;

#[test]
fn canonical_names_and_custom_names_are_unique() {
    let mut s = PlannerState::default();
    assert!(s.create_agent(" cOdEr ", "offline").is_err());
    let id = s.create_agent("Mira", "review").unwrap();
    assert!(s.create_agent("mIRA", "other").is_err());
    assert!(s.edit_agent(&id, "Chief", "other").is_err());
    assert!(s.edit_agent(&id, "MIRA", "other").is_ok());
}

#[test]
fn old_profiles_use_first_icon_and_unknown_icon_falls_back() {
    let mut s = PlannerState::default();
    s.create_agent("Mira", "Review").unwrap();
    let mut j = super::store::to_json_value(&s);
    j["agents"][0]["icon"] = 99.into();
    let loaded = super::store::from_json_value(&j).unwrap();
    assert_eq!(super::store::to_json_value(&loaded)["agents"][0]["icon"], 0);
}

fn temp_profile(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("crew_planner_{tag}_{}.json", std::process::id()))
}

#[test]
fn test_private_profile_full_journey_and_restart_persistence() {
    let path = temp_profile("journey");
    let _ = fs::remove_file(&path);

    let mut st = load_or_default(&path).expect("default state");
    let a1 = st.create_agent("Ada", "Coder").expect("create a1");
    let a2 = st.create_agent("Lin", "Auditor").expect("create a2");
    st.edit_agent(&a1, "Ada Lovelace", "Researcher")
        .expect("rename a1");

    let t1 = st
        .create_task("Auditor schema review", "2026-11-30")
        .expect("create t1");
    let t2 = st
        .create_task("Researcher prompt check", "2026-11-30")
        .expect("create t2");
    st.edit_task(&t1, "Auditor schema review v2", "2026-11-30")
        .expect("edit t1");

    let sug1 = st.suggest_assignment(&t1).expect("suggest t1");
    let sug2 = st.suggest_assignment(&t2).expect("suggest t2");
    assert_eq!(sug1.as_deref(), Some(a2.as_str()));
    assert_eq!(sug2.as_deref(), Some(a1.as_str()));

    // Explicitly override t1 to a1, assign then unassign t2, complete then reopen t1.
    st.override_assignment(&t1, &a1).expect("override t1");
    st.override_assignment(&t2, &a2).expect("assign t2");
    st.unassign_task(&t2).expect("unassign t2");
    st.set_completed(&t1, true).expect("complete t1");
    assert!(st.tasks[0].completed);
    st.set_completed(&t1, false).expect("reopen t1");
    assert!(!st.tasks[0].completed);

    save_atomic(&path, &st).expect("save atomic");
    let expected = st.clone();
    drop(st);

    // Full app restart reload from private profile.
    let reloaded = load_or_default(&path).expect("reload after restart");
    assert_eq!(reloaded, expected);
    assert_eq!(reloaded.agents[0].name, "Ada Lovelace");
    assert_eq!(reloaded.tasks[0].task_day, "2026-11-30");
    assert_eq!(
        reloaded.tasks[0].assigned_agent_id.as_deref(),
        Some("agent-001")
    );
    assert!(reloaded.tasks[0].override_explicit);
    assert_eq!(reloaded.tasks[1].assigned_agent_id, None);

    let _ = fs::remove_file(&path);
}

#[test]
fn test_wrong_same_count_assignment_detected() {
    let mut st = PlannerState::default();
    let a1 = st.create_agent("Ada", "Coder").unwrap();
    let a2 = st.create_agent("Lin", "Auditor").unwrap();
    let t1 = st.create_task("Task one", "2026-11-30").unwrap();
    let t2 = st.create_task("Task two", "2026-11-30").unwrap();
    st.override_assignment(&t1, &a1).unwrap();
    st.override_assignment(&t2, &a2).unwrap();

    let exact = vec![
        (t1.clone(), Some(a1.clone())),
        (t2.clone(), Some(a2.clone())),
    ];
    let swapped_same_count = vec![(t1, Some(a2)), (t2, Some(a1))];
    assert!(st.verify_assignments_exact(&exact));
    assert!(!st.verify_assignments_exact(&swapped_same_count));
}

#[test]
fn test_comparable_dialog_captures_and_locale_day_separation() {
    let mut st = PlannerState::default();
    let a1 = st.create_agent("Ada", "Coder").unwrap();
    let t1 = st.create_task("Check plan", "2026-11-30").unwrap();
    st.override_assignment(&t1, &a1).unwrap();

    let add_cap = capture_agent_dialog(None);
    let edit_cap = capture_agent_dialog(Some(&st.agents[0]));
    assert_eq!(add_cap.title, "Create an agent");
    assert_eq!(edit_cap.title, "Agent profile");
    assert_eq!(edit_cap.initial_name, "Ada");
    assert_eq!(
        add_cap.tab_order,
        &[
            "name_edit",
            "role_edit",
            "icon_1",
            "icon_2",
            "icon_3",
            "icon_4",
            "icon_5",
            "icon_6",
            "icon_7",
            "icon_8",
            "save_button",
            "cancel_button"
        ][..]
    );

    let us = capture_today_tasks(&st, "en-US");
    let gb = capture_today_tasks(&st, "en-GB");
    assert_eq!(us.surface_title, "Today's tasks");
    assert_eq!(format_display_day("2026-11-30", "en-US"), "11/30/2026");
    assert_eq!(format_display_day("2026-11-30", "en-GB"), "30/11/2026");
    assert!(us.rows[0].contains("day=2026-11-30 (11/30/2026)"));
    assert!(gb.rows[0].contains("day=2026-11-30 (30/11/2026)"));
    assert_eq!(st.tasks[0].task_day, "2026-11-30");
}

#[test]
fn test_validation_rejects_empty_and_non_iso_task_day() {
    let mut st = PlannerState::default();
    assert!(st.create_agent("   ", "Coder").is_err());
    assert!(st.create_task("", "2026-11-30").is_err());
    assert!(!is_valid_iso_day("11/30/2026"));
    assert!(st.create_task("Bad day", "11/30/2026").is_err());
    let t1 = st.create_task("Good", "2026-11-30").unwrap();
    assert!(st.override_assignment(&t1, "agent-999").is_err());
}

#[test]
fn test_dynamic_local_day_and_cross_day_restart_preserves_task_day_and_assignee() {
    let live_day = super::clock::system_local_iso_day();
    assert!(
        is_valid_iso_day(&live_day),
        "invalid live day: {}",
        live_day
    );

    let profile =
        std::env::temp_dir().join(format!("planner_cross_day_{}.json", std::process::id()));
    let _ = std::fs::remove_file(&profile);

    let mut day1 = PlannerState::default();
    let a1 = day1.create_agent("Ada", "Coder").unwrap();
    let a2 = day1.create_agent("Lin", "Auditor").unwrap();
    let t1 = day1.create_task("Review release", "2026-12-01").unwrap();
    day1.override_assignment(&t1, &a2).unwrap();
    save_atomic(&profile, &day1).unwrap();

    // Reopen on next calendar day: persisted task_day & assignee must survive unchanged.
    let day2 = load_or_default(&profile).unwrap();
    assert_eq!(day2.tasks.len(), 1);
    assert_eq!(day2.tasks[0].task_day, "2026-12-01");
    assert_eq!(
        day2.tasks[0].assigned_agent_id.as_deref(),
        Some(a2.as_str())
    );
    assert!(day2.verify_assignments_exact(&[(t1.clone(), Some(a2))]));
    assert!(!day2.verify_assignments_exact(&[(t1, Some(a1))]));
    let _ = std::fs::remove_file(&profile);
}

#[test]
fn test_command_ids_cover_create_edit_assign_and_toggle() {
    let ids = [
        super::CMD_ADD_AGENT,
        super::CMD_EDIT_AGENT,
        super::CMD_TODAY_TASKS,
        super::CMD_EDIT_TASK,
        super::CMD_ASSIGN_TASK,
        super::CMD_TOGGLE_TASK_DONE,
    ];
    for (i, &id) in ids.iter().enumerate() {
        assert!(id >= 5100);
        assert!(!ids[i + 1..].contains(&id), "duplicate cmd id {}", id);
    }
}
