use rust_receipt_parity::{reduce, Observation, Receipt, Status, Stop};
use std::io::{self, Read};
use std::process::ExitCode;

// Private parity transport: status flags in_flight completed. '-' means absent.
fn parse(line: &str) -> Option<Observation> {
    let mut fields = line.split_ascii_whitespace();
    let status = match fields.next()? {
        "ready" => Status::Ready,
        "running" => Status::Running,
        "halt_requested" => Status::Requested,
        "halt_confirmed" => Status::Confirmed,
        "completed" => Status::Completed,
        "contact_lost" => Status::ContactLost,
        _ => return None,
    };
    let mut row = Observation::new(status);
    let flags = fields.next()?;
    if flags != "-" {
        let mut seen = 0u8;
        for flag in flags.bytes() {
            let bit = match flag {
                b'A' => {
                    row.confirmation = true;
                    1
                }
                b'U' => {
                    row.unconfirmed = true;
                    2
                }
                b'L' => {
                    row.loss = true;
                    4
                }
                b'C' => {
                    row.activity_unknown = true;
                    8
                }
                b'S' => {
                    row.step_outcome_unknown = true;
                    16
                }
                _ => return None,
            };
            if seen & bit != 0 {
                return None;
            }
            seen |= bit;
        }
    }
    for count in [&mut row.in_flight, &mut row.completed] {
        let text = fields.next()?;
        if text != "-" {
            if !text.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            *count = Some(text.parse().ok()?);
        }
    }
    fields.next().is_none().then_some(row)
}

fn read_receipt() -> Option<Receipt> {
    const LIMIT: u64 = 4096;
    let mut input = String::new();
    if io::stdin()
        .lock()
        .take(LIMIT + 1)
        .read_to_string(&mut input)
        .ok()? as u64
        > LIMIT
    {
        return None;
    }
    let rows = input.lines().map(parse).collect::<Option<Vec<_>>>()?;
    reduce(&rows).ok()
}

fn main() -> ExitCode {
    let Some(receipt) = read_receipt() else {
        println!("Tester receipt unavailable.");
        return ExitCode::from(2);
    };
    println!("Simulated receipt (no live execution).");
    if receipt.contact_lost {
        println!("Contact lost. Current activity is unknown.");
    } else if receipt.activity_unknown {
        println!("Current activity is unknown.");
    }
    match receipt.stop {
        Stop::NotRequested => (),
        Stop::Unconfirmed => println!("Stop not confirmed."),
        Stop::Confirmed => println!("Stop confirmed."),
    }
    if receipt.step_outcome_unknown {
        println!("The outcome of the step that already started is unknown.");
    }
    match receipt.in_flight {
        Some(n) => println!("Last reported: {n} in flight"),
        None => println!("No in-flight count reported."),
    }
    match receipt.completed {
        Some(n) => println!("Last reported completed steps: {n}"),
        None => println!("No completed-step count reported."),
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn transport_distinguishes_missing_from_zero() {
        let row = parse("contact_lost LC 0 -").unwrap();
        assert_eq!(row.in_flight, Some(0));
        assert_eq!(row.completed, None);
        assert!(row.loss && row.activity_unknown);
    }

    #[test]
    fn transport_refuses_malformed_evidence() {
        for line in [
            "invented_status - - -",
            "running AA - -",
            "running X - -",
            "running - -1 -",
            "running - +0 -",
            "running - 18446744073709551616 -",
            "running - - - extra",
        ] {
            assert!(parse(line).is_none(), "{line}");
        }
    }
}
