use rust_receipt_parity::{reduce, Observation, Status::*, Stop};

#[test]
fn request_and_stale_ack_keep_stop_unconfirmed() {
    let request = Observation::new(Requested);
    let stale = Observation {
        unconfirmed: true,
        ..request
    };
    let result = reduce(&[Observation::new(Running), request, stale]).unwrap();
    assert_eq!(result.stop, Stop::Unconfirmed);
    assert_eq!(result.in_flight, None);
}

#[test]
fn matching_ack_confirms_stop_and_preserves_unknown_step_outcome() {
    let ack = Observation {
        confirmation: true,
        step_outcome_unknown: true,
        ..Observation::new(Confirmed)
    };
    let result = reduce(&[Observation::new(Requested), ack]).unwrap();
    assert_eq!(result.stop, Stop::Confirmed);
    assert!(result.step_outcome_unknown);
}

#[test]
fn first_ack_and_loss_in_one_observation_do_not_confirm() {
    let combined = Observation {
        confirmation: true,
        loss: true,
        in_flight: Some(0),
        ..Observation::new(Confirmed)
    };
    let result = reduce(&[Observation::new(Requested), combined]).unwrap();
    assert_eq!(result.stop, Stop::Unconfirmed);
    assert!(result.contact_lost && result.activity_unknown);
    assert_eq!(result.in_flight, Some(0));
    assert_eq!(result.completed, None);
}

#[test]
fn earlier_confirmation_survives_separate_loss() {
    let ack = Observation {
        confirmation: true,
        ..Observation::new(Confirmed)
    };
    let later = Observation {
        in_flight: Some(0),
        completed: Some(2),
        ..Observation::new(ContactLost)
    };
    let result = reduce(&[Observation::new(Requested), ack, later]).unwrap();
    assert_eq!(result.stop, Stop::Confirmed);
    assert!(result.contact_lost && result.activity_unknown);
    assert_eq!(result.in_flight, Some(0));
    assert_eq!(result.completed, Some(2));
}

#[test]
fn claims_with_explicit_conflicting_evidence_are_refused() {
    let request = Observation::new(Requested);
    let false_request = Observation {
        request_claim: Some(false),
        ..request
    };
    let false_completion = Observation {
        completion_claim: Some(false),
        ..Observation::new(Completed)
    };
    let stale_as_confirmed = Observation {
        unconfirmed: true,
        ..Observation::new(Confirmed)
    };
    let misplaced_ack = Observation {
        confirmation: true,
        ..request
    };
    let ack = Observation {
        confirmation: true,
        ..Observation::new(Confirmed)
    };
    for steps in [
        vec![false_request],
        vec![false_completion],
        vec![request, stale_as_confirmed],
        vec![request, misplaced_ack],
        vec![request, Observation::new(ContactLost), ack],
        vec![request, ack, request],
    ] {
        assert!(reduce(&steps).is_err(), "{steps:?}");
    }
}

#[test]
fn absent_evidence_does_not_confirm_or_refuse() {
    assert!(reduce(&[]).is_err());
    assert_eq!(
        reduce(&[Observation::new(Completed)]).unwrap().stop,
        Stop::NotRequested
    );
    assert_eq!(
        reduce(&[Observation::new(Confirmed)]).unwrap().stop,
        Stop::Unconfirmed
    );
    let ack = Observation {
        confirmation: true,
        ..Observation::new(Confirmed)
    };
    assert_eq!(
        reduce(&[Observation::new(Running), ack]).unwrap().stop,
        Stop::Unconfirmed
    );
}
