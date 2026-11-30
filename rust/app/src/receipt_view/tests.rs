use super::*;

#[test]
fn sample_uses_both_canonical_rows_in_order() {
    let html = include_str!("../../../../apps/crew_workspace/sample-stop-receipt.html");
    let rows: Vec<_> = html
        .lines()
        .filter_map(|line| line.strip_prefix("<li>")?.strip_suffix("</li>"))
        .collect();
    assert_eq!(rows.len(), 2);
    let view = View::sample();
    assert_eq!(view.title, "Sample Stop receipt");
    assert_eq!(
        view.body,
        format!(
            "Sample only — not a receipt from your session.\nOffline simulation.\n\n1. {}\n\n2. {}",
            rows[0], rows[1]
        )
    );
}

#[test]
fn saved_view_preserves_order_and_binds_identity_to_exact_bytes() {
    let context = Saved {
        path: PathBuf::from("saved.json"),
        digest: [1; 32],
        run_id: Some("run-test-2".into()),
    };
    let summary = "1. Stop requested; not confirmed.\n2. Stop confirmed.";
    let same = View::saved(summary.into(), [1; 32], Some((1, &context)));
    assert_eq!(same.title, "Saved run receipt");
    assert!(same.body.contains("Seat: Chief\nRun ID: run-test-2"));
    assert!(same.body.ends_with(summary));
    assert!(!same.body.contains("Sample"));
    let changed = View::saved(summary.into(), [2; 32], Some((1, &context)));
    assert_eq!(changed, View::unavailable());
    let external = View::saved(summary.into(), [1; 32], None);
    assert!(external.body.contains("Seat and run ID not recorded"));
    assert!(!external.body.contains("run-test-2") && external.body.ends_with(summary));
}

#[test]
fn pending_summary_never_promotes_stop_or_completion() {
    let view = View::saved(
        "Stop requested; not confirmed. Completion not reported.".into(),
        [0; 32],
        None,
    );
    assert!(view
        .body
        .contains("Stop requested; not confirmed. Completion not reported."));
    assert!(!view.body.contains("Stop confirmed."));
    assert!(!View::unavailable().body.contains("Stop confirmed."));
}
