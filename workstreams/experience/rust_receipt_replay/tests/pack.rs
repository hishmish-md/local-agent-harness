use rust_receipt_replay::{parse, render, replay, Scope};

const PACK: &[u8] = include_bytes!("../fixtures/four_seat.v1.tsv");
const CASES: [(&str, &str, &str); 4] = [
    (
        "seat-a",
        "run-shared",
        include_str!("../fixtures/seat-a.view.v1.tsv"),
    ),
    (
        "seat-b",
        "run-shared",
        include_str!("../fixtures/seat-b.view.v1.tsv"),
    ),
    (
        "seat-c",
        "run-c",
        include_str!("../fixtures/seat-c.view.v1.tsv"),
    ),
    (
        "seat-d",
        "run-d",
        include_str!("../fixtures/seat-d.view.v1.tsv"),
    ),
];

#[test]
fn all_ordered_views_and_labels_match_the_goldens() {
    let events = parse(PACK).unwrap();
    for (seat, run, expected) in CASES {
        assert_eq!(
            render(&replay(Scope { seat, run }, &events).unwrap()),
            expected.replace("\r\n", "\n")
        );
    }
}

#[test]
fn change_selection_mid_run_without_changing_any_other_history() {
    let events = parse(PACK).unwrap();
    let prefix = &events[..events.partition_point(|row| row.sequence <= 11)];
    let remaining = [CASES[0], CASES[1], CASES[3]];
    let before = remaining.map(|(seat, run, _)| replay(Scope { seat, run }, prefix).unwrap());
    // The operator switches from A to C at the same observation boundary.
    let _ = replay(
        Scope {
            seat: "seat-a",
            run: "run-shared",
        },
        prefix,
    )
    .unwrap();
    let _ = replay(
        Scope {
            seat: "seat-c",
            run: "run-c",
        },
        prefix,
    )
    .unwrap();
    let after = remaining.map(|(seat, run, _)| replay(Scope { seat, run }, prefix).unwrap());
    assert_eq!(before, after);
    // For the entire journey, removing other histories changes no result.
    for (seat, run, _) in CASES {
        let scope = Scope { seat, run };
        let own = events
            .iter()
            .copied()
            .filter(|row| row.scope == scope)
            .collect::<Vec<_>>();
        assert_eq!(replay(scope, &events), replay(scope, &own));
    }
}
