use rust_receipt_parity::{Status, Stop};
use rust_receipt_replay::{replay, Event, Kind::*, Request, Scope, Step};

const A: Scope<'static> = Scope {
    seat: "a",
    run: "r",
};
const B: Scope<'static> = Scope {
    seat: "b",
    run: "r",
};
const OTHER_RUN: Scope<'static> = Scope {
    seat: "a",
    run: "other",
};
const REQUEST: Request<'static> = Request {
    id: "stop",
    epoch: Some(1),
};

fn e(
    sequence: u32,
    scope: Scope<'static>,
    kind: rust_receipt_replay::Kind<'static>,
) -> Event<'static> {
    Event {
        sequence,
        scope,
        kind,
    }
}

#[test]
fn interleaving_never_changes_a_selected_history() {
    let own = [
        e(1, A, Started),
        e(3, A, Requested(REQUEST)),
        e(6, A, Acknowledged(REQUEST)),
    ];
    let mixed = [
        own[0],
        e(2, B, Started),
        own[1],
        e(4, B, Acknowledged(REQUEST)),
        e(5, OTHER_RUN, Lost),
        own[2],
    ];
    assert_eq!(replay(A, &own), replay(A, &mixed));
    let frames = replay(A, &mixed).unwrap().frames;
    assert_eq!(
        frames.iter().map(|x| x.receipt.stop).collect::<Vec<_>>(),
        [Stop::NotRequested, Stop::Unconfirmed, Stop::Confirmed]
    );
    assert!(!frames.last().unwrap().receipt.contact_lost);
}

#[test]
fn reordered_stale_wrong_epoch_and_duplicate_acks() {
    let sequence = [
        e(1, A, Started),
        e(2, A, Acknowledged(REQUEST)),
        e(3, A, Requested(REQUEST)),
        e(
            4,
            A,
            Acknowledged(Request {
                id: "old",
                ..REQUEST
            }),
        ),
        e(
            5,
            A,
            Acknowledged(Request {
                epoch: Some(2),
                ..REQUEST
            }),
        ),
        e(
            6,
            A,
            Acknowledged(Request {
                epoch: None,
                ..REQUEST
            }),
        ),
        e(7, A, Acknowledged(REQUEST)),
        e(8, A, Acknowledged(REQUEST)),
    ];
    let actual = replay(A, &sequence).unwrap();
    assert_eq!(
        actual
            .frames
            .iter()
            .map(|x| x.receipt.stop)
            .collect::<Vec<_>>(),
        [
            Stop::NotRequested,
            Stop::NotRequested,
            Stop::Unconfirmed,
            Stop::Unconfirmed,
            Stop::Unconfirmed,
            Stop::Unconfirmed,
            Stop::Confirmed,
            Stop::Confirmed
        ]
    );
    let wrong_order = [sequence[1], sequence[0]];
    assert!(replay(A, &wrong_order).is_err());
}

#[test]
fn first_ack_with_loss_is_unconfirmed_in_either_input_order() {
    let a = e(3, A, Acknowledged(REQUEST));
    let b = e(3, A, Lost);
    for (a, b) in [(a, b), (b, a)] {
        let sequence = [
            e(1, A, Started),
            e(2, A, Requested(REQUEST)),
            a,
            b,
            e(4, A, Reconnected),
            e(5, A, Acknowledged(REQUEST)),
            e(6, A, Started),
        ];
        let actual = replay(A, &sequence).unwrap();
        for frame in &actual.frames[2..] {
            assert_eq!(frame.status, Status::ContactLost);
            assert_eq!(frame.receipt.stop, Stop::Unconfirmed);
            assert!(frame.receipt.activity_unknown);
        }
    }
}

#[test]
fn earlier_ack_survives_loss_and_does_not_complete_work() {
    let seq = [
        e(1, A, Started),
        e(2, A, Requested(REQUEST)),
        e(3, A, Acknowledged(REQUEST)),
        e(4, A, Lost),
        e(5, A, Completed),
    ];
    let actual = replay(A, &seq).unwrap();
    let last = actual.frames.last().unwrap();
    assert_eq!(last.status, Status::Confirmed);
    assert_eq!(last.receipt.stop, Stop::Confirmed);
    assert!(last.receipt.contact_lost && last.receipt.step_outcome_unknown);
    assert_eq!(last.receipt.completed, None);
}

#[test]
fn counts_are_independent_and_normal_completion_is_explicit() {
    let seq = [
        e(1, A, Started),
        e(
            2,
            A,
            Counts {
                completed: Some(0),
                in_flight: None,
            },
        ),
        e(
            3,
            A,
            Counts {
                completed: None,
                in_flight: Some(2),
            },
        ),
        e(4, A, Completed),
        e(5, A, Lost),
    ];
    let actual = replay(A, &seq).unwrap();
    assert_eq!(actual.frames[1].receipt.in_flight, None);
    let last = actual.frames.last().unwrap();
    assert_eq!(last.receipt.completed, Some(0));
    assert_eq!(last.receipt.in_flight, Some(2));
    assert_eq!(last.status, Status::Completed);
    assert_eq!(last.receipt.stop, Stop::NotRequested);
}

#[test]
fn absence_or_an_explicitly_closed_capture_have_distinct_step_evidence() {
    let seq = [
        e(1, A, Started),
        e(2, A, StepObserved(Step::Charlie)),
        e(3, A, Requested(REQUEST)),
        e(4, A, CaptureClosed),
    ];
    let unsealed = replay(A, &seq[..3]).unwrap();
    assert_eq!(unsealed.frames[2].subsequent_steps, None);
    let sealed = replay(A, &seq).unwrap();
    assert_eq!(sealed.frames[3].subsequent_steps, Some(0));
    assert!(sealed.steps_after_request.is_empty() && sealed.capture_closed);
    let observed = replay(A, &[seq[0], seq[2], e(5, A, StepObserved(Step::Alpha))]).unwrap();
    assert_eq!(observed.frames[2].subsequent_steps, Some(1));
    assert_eq!(observed.steps_after_request, [Step::Alpha]);
}

#[test]
fn missing_identity_and_unsupported_ties_do_not_manufacture_evidence() {
    let invalid = [
        e(1, A, Started),
        e(2, A, Requested(Request { id: "", ..REQUEST })),
    ];
    let tied = [
        e(1, A, Started),
        e(2, A, Requested(REQUEST)),
        e(2, A, Acknowledged(REQUEST)),
    ];
    assert!(replay(A, &invalid).is_err());
    assert!(replay(A, &tied).is_err());
    assert!(replay(B, &[e(1, A, Started)]).is_err());
}
