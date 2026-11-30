//! Thin offline QA CLI over the rust_plan_parity library.
//!
//! Accepts `--mode preview-json|preview-text|contract` and reads a single JSON
//! input object `{envelope, consent, current_revision}` from stdin.
//! Emits deterministic LF-only stdout, empty stderr, and exit 0 or 2.

use rust_plan_parity::json::{parse_json, JsonValue};
use rust_plan_parity::json_fmt::to_pretty_json;
use rust_plan_parity::{
    evaluate_controller_input, evaluate_preview_card, refuse_preview_card, reject_controller_input,
    render_preview_text,
};
use std::io::{self, Read as _, Write as _};
use std::process::ExitCode;

#[derive(Clone, Copy)]
enum Mode {
    PreviewJson,
    PreviewText,
    Contract,
}

fn parse_mode(args: &[String]) -> Option<Mode> {
    if args.len() != 3 || args[1] != "--mode" {
        return None;
    }
    match args[2].as_str() {
        "preview-json" => Some(Mode::PreviewJson),
        "preview-text" => Some(Mode::PreviewText),
        "contract" => Some(Mode::Contract),
        _ => None,
    }
}

fn write_stdout_lf(text: &str) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}

fn emit_error(mode: Mode, reason: &str) -> ExitCode {
    match mode {
        Mode::PreviewJson => {
            let (doc, _) = refuse_preview_card(reason, None);
            write_stdout_lf(&to_pretty_json(&doc));
        }
        Mode::PreviewText => {
            let (doc, _) = refuse_preview_card(reason, None);
            write_stdout_lf(&render_preview_text(&doc));
        }
        Mode::Contract => {
            let (doc, _) = reject_controller_input(reason, None);
            write_stdout_lf(&to_pretty_json(&doc));
        }
    }
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let Some(mode) = parse_mode(&args) else {
        return emit_error(Mode::Contract, "invalid_argument");
    };
    let mut raw = String::new();
    if io::stdin().read_to_string(&mut raw).is_err() {
        return emit_error(mode, "invalid_envelope");
    }
    let Ok(root) = parse_json(&raw) else {
        return emit_error(mode, "invalid_envelope");
    };
    let Some(_) = root.as_object() else {
        return emit_error(mode, "invalid_envelope");
    };
    let env_val = root.get("envelope").unwrap_or(&JsonValue::Null);
    let con_val = root.get("consent").unwrap_or(&JsonValue::Null);
    let rev_val = root.get("current_revision").unwrap_or(&JsonValue::Null);

    let code = match mode {
        Mode::PreviewJson => {
            let (doc, c) = evaluate_preview_card(env_val, con_val, rev_val);
            write_stdout_lf(&to_pretty_json(&doc));
            c
        }
        Mode::PreviewText => {
            let (doc, c) = evaluate_preview_card(env_val, con_val, rev_val);
            write_stdout_lf(&render_preview_text(&doc));
            c
        }
        Mode::Contract => {
            let (doc, c) = evaluate_controller_input(env_val, con_val, rev_val);
            write_stdout_lf(&to_pretty_json(&doc));
            c
        }
    };
    ExitCode::from(if code == 0 { 0 } else { 2 })
}
