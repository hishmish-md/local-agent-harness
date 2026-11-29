//! Offline synthetic Stop-receipt reducer (not a runtime controller).

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Ready,
    Running,
    Requested,
    Confirmed,
    Completed,
    ContactLost,
}

/// A single evidence snapshot. Counts are last-reported, not live activity.
#[derive(Clone, Copy, Debug)]
pub struct Observation {
    pub status: Status,
    pub request_claim: Option<bool>,
    pub completion_claim: Option<bool>,
    pub confirmation: bool,
    pub unconfirmed: bool,
    pub loss: bool,
    pub activity_unknown: bool,
    pub step_outcome_unknown: bool,
    pub in_flight: Option<u64>,
    pub completed: Option<u64>,
}

impl Observation {
    pub const fn new(status: Status) -> Self {
        Self {
            status,
            request_claim: None,
            completion_claim: None,
            confirmation: false,
            unconfirmed: false,
            loss: false,
            activity_unknown: false,
            step_outcome_unknown: false,
            in_flight: None,
            completed: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stop {
    NotRequested,
    Unconfirmed,
    Confirmed,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Receipt {
    pub stop: Stop,
    pub contact_lost: bool,
    pub activity_unknown: bool,
    pub step_outcome_unknown: bool,
    pub in_flight: Option<u64>,
    pub completed: Option<u64>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Refused;

/// Reduce ordered snapshots without inferring the order of facts in one snapshot.
pub fn reduce(rows: &[Observation]) -> Result<Receipt, Refused> {
    let last = rows.last().ok_or(Refused)?;
    let mut previous = None;
    let mut stop = Stop::NotRequested;
    let mut lost = false;
    let mut step_outcome_unknown = false;

    for row in rows {
        let loss_observed = row.loss || row.status == Status::ContactLost;
        if (row.status == Status::Requested && row.request_claim == Some(false))
            || (row.status == Status::Completed && row.completion_claim == Some(false))
            || (row.confirmation && row.status != Status::Confirmed)
            || (row.unconfirmed && (row.status == Status::Confirmed || stop == Stop::Confirmed))
            || (stop == Stop::Confirmed
                && !matches!(row.status, Status::Confirmed | Status::ContactLost))
        {
            return Err(Refused);
        }

        if stop == Stop::NotRequested
            && (matches!(row.status, Status::Requested | Status::Confirmed) || row.unconfirmed)
        {
            stop = Stop::Unconfirmed;
        }
        if row.confirmation && stop != Stop::Confirmed {
            if lost {
                return Err(Refused);
            }
            if previous == Some(Status::Requested) && !loss_observed {
                stop = Stop::Confirmed;
            }
        }
        lost |= loss_observed;
        step_outcome_unknown |= row.step_outcome_unknown;
        previous = Some(row.status);
    }

    Ok(Receipt {
        stop,
        contact_lost: lost,
        activity_unknown: lost || last.activity_unknown,
        step_outcome_unknown,
        in_flight: last.in_flight,
        completed: last.completed,
    })
}
