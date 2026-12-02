#[test]
fn self_test_is_nonmutating_and_fixture_only() {
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_sol-operator-evidence"))
        .arg("--self-test")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(0));
    assert!(result.stderr.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["mode"], "synthetic");
    assert_eq!(report["actual_qat"], "not_evaluated");
    assert_eq!(report["guest_isolation"], "not_evaluated");
    assert_eq!(report["in_memory_effects"], 2);
    assert_eq!(report["before_send"], "no_write");
    assert_eq!(report["after_loss"], "write_sent_result_unknown");
}

fn project(raw: &[u8]) -> std::process::Output {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_sol-operator-evidence"))
        .arg("--project")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(raw).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn projector_is_stateless_and_redacts_receipt_payload() {
    let input = br#"{"simulated":true,"status":"blocked","initial_queued":0,"dispatches":[],"completed":null,"code":"INVENTED_PRIVATE_INPUT_SOL_1"}"#;
    let a = project(input);
    let b = project(input);
    assert_eq!(a.status.code(), Some(0));
    assert_eq!(a.stdout, b.stdout);
    assert!(a.stderr.is_empty() && b.stderr.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&a.stdout).unwrap();
    assert_eq!(
        report,
        serde_json::json!({"status":"blocked","dispatch_count":0,"completed":null,
        "last_reported_in_flight":null,"current_in_flight":null})
    );
}

#[test]
fn changed_order_cannot_project_same_dispatch_count() {
    let good = project(br#"{"simulated":true,"status":"dispatched","initial_queued":2,"dispatches":["first","second"],"completed":null}"#);
    let bad = project(br#"{"simulated":true,"status":"dispatched","initial_queued":2,"dispatches":["second","first"],"completed":null}"#);
    assert_eq!(good.status.code(), Some(0));
    assert_eq!(bad.status.code(), Some(2));
    assert!(bad.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bad.stdout).unwrap(),
        serde_json::json!({"verdict":"refused","reason":"receipt_refused"})
    );
}
