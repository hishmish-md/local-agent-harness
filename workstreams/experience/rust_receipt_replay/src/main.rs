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
    match args.as_slice() {
        [mode, seat, run] if mode == "--demo" => view(
            scope(seat, run)?,
            include_bytes!("../fixtures/four_seat.v1.tsv"),
        ),
        [mode, seat, run] if mode == "--stdin" => {
            view(scope(seat, run)?, &read_bounded(io::stdin().lock())?)
        }
        [mode, path, seat, run] if mode == "--inspect" => {
            let scope = scope(seat, run)?;
            let metadata = std::fs::metadata(path).map_err(|_| Refused)?;
            if !metadata.is_file() || metadata.len() > MAX_RECORD_BYTES as u64 {
                return Err(Refused);
            }
            let file = std::fs::File::open(path).map_err(|_| Refused)?;
            view(scope, &read_bounded(file)?)
        }
        _ => Err(Refused),
    }
}

fn scope<'a>(seat: &'a std::ffi::OsStr, run: &'a std::ffi::OsStr) -> Result<Scope<'a>, Refused> {
    Ok(Scope {
        seat: seat.to_str().ok_or(Refused)?,
        run: run.to_str().ok_or(Refused)?,
    })
}

fn view(scope: Scope<'_>, bytes: &[u8]) -> Result<String, Refused> {
    Ok(render(&replay(scope, &parse(bytes)?)?))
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
