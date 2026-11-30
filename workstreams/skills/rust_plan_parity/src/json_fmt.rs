//! Deterministic JSON serialization matching Python json.dumps (sort_keys=False).

use crate::json::JsonValue;
use std::fmt::Write as _;

fn write_escaped_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str(r#"\""#),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str(r"\b"),
            '\u{000c}' => out.push_str(r"\f"),
            '\n' => out.push_str(r"\n"),
            '\r' => out.push_str(r"\r"),
            '\t' => out.push_str(r"\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_compact(out: &mut String, val: &JsonValue) {
    match val {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Int(n) => {
            let _ = write!(out, "{n}");
        }
        JsonValue::Float(f) => {
            let _ = write!(out, "{f}");
        }
        JsonValue::Str(s) => write_escaped_str(out, s),
        JsonValue::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_compact(out, item);
            }
            out.push(']');
        }
        JsonValue::Object(entries) => {
            out.push('{');
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_escaped_str(out, k);
                out.push(':');
                write_compact(out, v);
            }
            out.push('}');
        }
    }
}

fn write_pretty(out: &mut String, val: &JsonValue, indent: usize) {
    match val {
        JsonValue::Array(items) if !items.is_empty() => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                for _ in 0..(indent + 2) {
                    out.push(' ');
                }
                write_pretty(out, item, indent + 2);
            }
            out.push('\n');
            for _ in 0..indent {
                out.push(' ');
            }
            out.push(']');
        }
        JsonValue::Object(entries) if !entries.is_empty() => {
            out.push_str("{\n");
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                for _ in 0..(indent + 2) {
                    out.push(' ');
                }
                write_escaped_str(out, k);
                out.push_str(": ");
                write_pretty(out, v, indent + 2);
            }
            out.push('\n');
            for _ in 0..indent {
                out.push(' ');
            }
            out.push('}');
        }
        _ => write_compact(out, val),
    }
}

/// Serialize `val` as compact JSON (`separators=(",", ":")`, preserved key order).
pub fn to_compact_json(val: &JsonValue) -> String {
    let mut out = String::new();
    write_compact(&mut out, val);
    out
}

/// Serialize `val` as 2-space indented JSON (`indent=2`, preserved key order, LF endings).
pub fn to_pretty_json(val: &JsonValue) -> String {
    let mut out = String::new();
    write_pretty(&mut out, val, 0);
    out
}
