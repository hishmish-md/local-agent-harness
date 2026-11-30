use rust_receipt_replay::{parse, render, replay, Refused, Scope, MAX_RECORD_BYTES};
use std::env;
use std::io::{self, Read, Write};
use std::process::ExitCode;

fn read_bounded(reader: impl Read) -> Result<Vec<u8>, Refused> {
    let mut bytes = Vec::new();
    reader
        .take((MAX_RECORD_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| Refused)?;
    if bytes.len() > MAX_RECORD_BYTES {
        Err(Refused)
    } else {
        Ok(bytes)
    }
}

fn inspect() -> Result<String, Refused> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let [mode, seat, run] = args.as_slice() else {
        return Err(Refused);
    };
    if mode != "--stdin" {
        return Err(Refused);
    }
    let scope = Scope {
        seat: seat.to_str().ok_or(Refused)?,
        run: run.to_str().ok_or(Refused)?,
    };
    let bytes = read_bounded(io::stdin().lock())?;
    let events = parse(&bytes)?;
    Ok(render(&replay(scope, &events)?))
}

fn main() -> ExitCode {
    let (out, code) = match inspect() {
        Ok(text) => (text, ExitCode::SUCCESS),
        Err(_) => (
            String::from("Receipt replay unavailable.\n"),
            ExitCode::from(2),
        ),
    };
    if io::stdout().lock().write_all(out.as_bytes()).is_err() {
        return ExitCode::from(2);
    }
    code
}
