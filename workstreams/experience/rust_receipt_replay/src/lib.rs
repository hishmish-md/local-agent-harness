//! Read-only projection of scoped, synthetic lifecycle observations.
use rust_receipt_parity::{Observation, Receipt, Status};

pub const MAX_RECORD_BYTES: usize = 32_768;
pub const MAX_EVENTS: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scope<'a> {
    pub seat: &'a str,
    pub run: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request<'a> {
    pub id: &'a str,
    pub epoch: Option<u64>,
}

/// Fixed synthetic QA aliases; never render arbitrary input strings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Alpha,
    Bravo,
    Charlie,
    Delta,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind<'a> {
    Started,
    Counts {
        completed: Option<u64>,
        in_flight: Option<u64>,
    },
    Requested(Request<'a>),
    Acknowledged(Request<'a>),
    Completed,
    Lost,
    Reconnected,
    StepObserved(Step),
    CaptureClosed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event<'a> {
    pub sequence: u32,
    pub scope: Scope<'a>,
    pub kind: Kind<'a>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Frame {
    pub sequence: u32,
    pub status: Status,
    pub receipt: Receipt,
    pub subsequent_steps: Option<usize>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Replay {
    pub frames: Vec<Frame>,
    pub steps_after_request: Vec<Step>,
    pub capture_closed: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Refused;

mod wire;
pub use wire::{parse, render};

fn valid_id(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value != "-"
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn valid_scope(scope: Scope<'_>) -> bool {
    valid_id(scope.seat) && valid_id(scope.run)
}

fn valid_event(event: &Event<'_>) -> bool {
    event.sequence != 0
        && valid_scope(event.scope)
        && match event.kind {
            Kind::Requested(request) | Kind::Acknowledged(request) => valid_id(request.id),
            Kind::Counts {
                completed,
                in_flight,
            } => completed.is_some() || in_flight.is_some(),
            _ => true,
        }
}

struct Projection<'a> {
    row: Observation,
    pending: Option<Request<'a>>,
    aliases: Vec<Step>,
    closed: bool,
}

impl<'a> Projection<'a> {
    fn apply(&mut self, kind: Kind<'a>) -> Result<(), Refused> {
        if self.closed {
            return Err(Refused);
        }
        self.row.confirmation = false;
        match kind {
            Kind::Started if self.row.status == Status::Ready => self.row.status = Status::Running,
            _ if self.row.status == Status::Ready => (),
            Kind::StepObserved(step) if self.pending.is_some() => self.aliases.push(step),
            Kind::CaptureClosed => self.closed = true,
            Kind::Lost => {
                self.row.loss = true;
                self.row.activity_unknown = true;
                if !matches!(self.row.status, Status::Confirmed | Status::Completed) {
                    self.row.status = Status::ContactLost;
                }
            }
            _ if self.row.loss
                || matches!(self.row.status, Status::Confirmed | Status::Completed) => {}
            Kind::Counts {
                completed,
                in_flight,
            } => {
                self.row.completed = completed.or(self.row.completed);
                self.row.in_flight = in_flight.or(self.row.in_flight);
            }
            Kind::Requested(request) if self.pending.is_none() => {
                self.pending = Some(request);
                self.row.status = Status::Requested;
                self.row.request_claim = Some(true);
            }
            Kind::Acknowledged(request) if self.pending == Some(request) => {
                self.row.status = Status::Confirmed;
                self.row.confirmation = true;
                self.row.step_outcome_unknown = true;
            }
            Kind::Completed => {
                self.row.status = Status::Completed;
                self.row.completion_claim = Some(true);
            }
            _ => (),
        }
        self.row.unconfirmed = self.pending.is_some() && self.row.status != Status::Confirmed;
        Ok(())
    }
}

/// Replay independent prefixes for the selected identity without sorting the input.
pub fn replay(scope: Scope<'_>, events: &[Event<'_>]) -> Result<Replay, Refused> {
    if !valid_scope(scope)
        || events.len() > MAX_EVENTS
        || !events.iter().all(valid_event)
        || events.windows(2).any(|w| w[0].sequence > w[1].sequence)
        || !events
            .iter()
            .any(|e| e.scope == scope && e.kind == Kind::Started)
    {
        return Err(Refused);
    }
    let mut projection = Projection {
        row: Observation::new(Status::Ready),
        pending: None,
        aliases: Vec::new(),
        closed: false,
    };
    let mut rows = Vec::new();
    let mut frames = Vec::new();
    for group in events.chunk_by(|left, right| left.sequence == right.sequence) {
        let mut scoped = group.iter().filter(|e| e.scope == scope).map(|e| e.kind);
        let Some(first) = scoped.next() else { continue };
        let kind = if let Some(second) = scoped.next() {
            let mut has_loss = false;
            for kind in [first, second].into_iter().chain(scoped) {
                match kind {
                    Kind::Lost => has_loss = true,
                    Kind::Acknowledged(_) => (),
                    _ => return Err(Refused),
                }
            }
            if has_loss {
                Kind::Lost
            } else {
                Kind::Reconnected
            }
        } else {
            first
        };
        projection.apply(kind)?;
        rows.push(projection.row);
        let receipt = rust_receipt_parity::reduce(&rows).map_err(|_| Refused)?;
        let subsequent_steps = (projection.pending.is_some()
            && (projection.closed || !projection.aliases.is_empty()))
        .then_some(projection.aliases.len());
        frames.push(Frame {
            sequence: group[0].sequence,
            status: projection.row.status,
            receipt,
            subsequent_steps,
        });
    }
    Ok(Replay {
        frames,
        steps_after_request: projection.aliases,
        capture_closed: projection.closed,
    })
}
