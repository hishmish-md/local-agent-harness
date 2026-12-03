//! Opt-in local diagnostics: elapsed milliseconds and fixed state codes only.
use std::{fs::OpenOptions, io::Write, sync::OnceLock, time::Instant};

pub fn event(code: &'static str) {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed().as_millis();
    let Some(path) = std::env::var_os("CREW_GEMMA_TRACE") else {
        return;
    };
    if let Ok(mut file) = OpenOptions::new().append(true).create(true).open(path) {
        let _ = file.write_all(format!("{elapsed} {code}\n").as_bytes());
    }
}
