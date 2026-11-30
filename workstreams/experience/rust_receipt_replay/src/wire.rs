use crate::{
    valid_event, Event, Kind, Refused, Replay, Request, Scope, Step, MAX_EVENTS, MAX_RECORD_BYTES,
};
use rust_receipt_parity::{Status, Stop};
use std::fmt::Write;
use std::str::FromStr;

fn number<T: FromStr>(text: &str) -> Option<T> {
    if !text.bytes().all(|byte| byte.is_ascii_digit()) || (text.len() > 1 && text.starts_with('0'))
    {
        return None;
    }
    text.parse().ok()
}

fn optional(text: &str) -> Option<Option<u64>> {
    if text == "-" {
        Some(None)
    } else {
        number(text).map(Some)
    }
}

fn line(text: &str) -> Option<Event<'_>> {
    let mut fields = text.split('\t');
    let sequence = number(fields.next()?)?;
    let scope = Scope {
        seat: fields.next()?,
        run: fields.next()?,
    };
    let kind = match fields.next()? {
        "run_started" => Kind::Started,
        "halt_requested" => Kind::Requested(Request {
            id: fields.next()?,
            epoch: optional(fields.next()?)?,
        }),
        "halt_acknowledged" => Kind::Acknowledged(Request {
            id: fields.next()?,
            epoch: optional(fields.next()?)?,
        }),
        "step_count_reported" => Kind::Counts {
            in_flight: optional(fields.next()?)?,
            completed: optional(fields.next()?)?,
        },
        "run_completed" => Kind::Completed,
        "contact_lost" => Kind::Lost,
        "reconnected" => Kind::Reconnected,
        "simulated_step_observed" => Kind::StepObserved(match fields.next()? {
            "alpha" => Step::Alpha,
            "bravo" => Step::Bravo,
            "charlie" => Step::Charlie,
            "delta" => Step::Delta,
            _ => return None,
        }),
        "simulated_capture_closed" => Kind::CaptureClosed,
        _ => return None,
    };
    let event = Event {
        sequence,
        scope,
        kind,
    };
    (fields.next().is_none() && valid_event(&event)).then_some(event)
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Event<'_>>, Refused> {
    // Require the final delimiter so a truncated final row is not treated as complete.
    if bytes.len() > MAX_RECORD_BYTES || !bytes.ends_with(b"\n") {
        return Err(Refused);
    }
    let mut lines = std::str::from_utf8(bytes).map_err(|_| Refused)?.lines();
    if lines.next() != Some("receipt-replay.v1")
        || lines.next_back() != Some("end.receipt-replay.v1")
    {
        return Err(Refused);
    }
    let mut events = Vec::new();
    for text in lines {
        if events.len() == MAX_EVENTS {
            return Err(Refused);
        }
        events.push(line(text).ok_or(Refused)?);
    }
    if events.is_empty() {
        Err(Refused)
    } else {
        Ok(events)
    }
}

fn value<T: ToString>(n: Option<T>) -> String {
    n.map_or_else(|| "-".into(), |n| n.to_string())
}

fn status(s: Status) -> (&'static str, &'static str) {
    match s {
        Status::Ready => ("ready", "Ready"),
        Status::Running => ("running", "Running"),
        Status::Requested => ("halt_requested", "Stop requested"),
        Status::Confirmed => ("halt_confirmed", "Stop acknowledged"),
        Status::Completed => ("completed", "Run completed"),
        Status::ContactLost => ("contact_lost", "Contact lost"),
    }
}

/// A read-only QA view, not a persisted shipping receipt.
pub fn render(replay: &Replay) -> String {
    let mut text = String::from("receipt-view.v1\n");
    for frame in &replay.frames {
        let receipt = &frame.receipt;
        let stop = match receipt.stop {
            Stop::NotRequested => "not_requested",
            Stop::Unconfirmed => "unconfirmed",
            Stop::Confirmed => "confirmed",
        };
        let _ = writeln!(
            text,
            "frame\t{}\t{}\t{stop}\t{}\t{}\t{}\t{}\t{}\t{}",
            frame.sequence,
            status(frame.status).0,
            receipt.contact_lost,
            receipt.activity_unknown,
            receipt.step_outcome_unknown,
            value(receipt.completed),
            value(receipt.in_flight),
            value(frame.subsequent_steps)
        );
    }
    let _ = writeln!(
        text,
        "capture\t{}",
        if replay.capture_closed {
            "closed"
        } else {
            "open"
        }
    );
    text.push_str("steps");
    for step in &replay.steps_after_request {
        text.push_str(match step {
            Step::Alpha => "\talpha",
            Step::Bravo => "\tbravo",
            Step::Charlie => "\tcharlie",
            Step::Delta => "\tdelta",
        });
    }
    text.push('\n');
    if let Some(frame) = replay.frames.last() {
        if frame.status != Status::ContactLost {
            let _ = writeln!(text, "label\t{}", status(frame.status).1);
        }
        if frame.receipt.contact_lost {
            text.push_str("label\tContact lost. Current activity is unknown.\n");
        }
        if frame.receipt.stop == Stop::Unconfirmed {
            text.push_str("label\tStop not confirmed.\n");
        }
        if frame.receipt.step_outcome_unknown {
            text.push_str("label\tOutcome of any already-started step is unknown.\n");
        }
        let _ = writeln!(
            text,
            "label\t{}",
            frame.receipt.completed.map_or_else(
                || "No completed-step count reported.".into(),
                |n| format!("Last reported completed steps: {n}")
            )
        );
        let _ = writeln!(
            text,
            "label\t{}",
            frame.receipt.in_flight.map_or_else(
                || "No in-flight count reported.".into(),
                |n| format!("Last reported in flight: {n}")
            )
        );
        let label = match (frame.subsequent_steps, replay.capture_closed) {
            (Some(0), true) => "No later simulated step in this closed capture.".into(),
            (Some(n), _) => format!("Later simulated steps observed: {n}"),
            _ => "Later simulated steps not established.".into(),
        };
        let _ = writeln!(text, "label\t{label}");
    }
    text
}
