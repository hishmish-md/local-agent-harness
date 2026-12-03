//! Receipt import, projection, wording, and run-contract invariants for `pw_receipt`.
//!
//! This crate is `std`-only and models:
//! 1. Untrusted controller receipt JSON import & wording projection (`parse_and_project_receipt`,
//!    `project_receipt`), matching `apps/crew_workspace/workspace.js`.
//! 2. Deterministic run-session state & contract projection (`RunSession`, `RunStatus`),
//!    matching `apps/crew_workspace/model.js` and `tests/receipt_contract/cases.json`.
//!
//! Core invariants enforced:
//! - `stop_requested` vs `stop_confirmed` are strictly distinct.
//! - `completed: Option<u64>` (`None` = not reported) is NEVER inferred from stop confirmation
//!   or from `in_flight` counts.
//! - `current_in_flight: Option<u64>` (`None` = unknown) is preserved as `None` when contact
//!   is lost or current activity is unknown.
//! - Multi-frame `observations` must pair `preloss_ack` -> `stop_requested` and
//!   `fresh_ack` -> `stop_confirmed` in order; stale/preloss acks cannot confirm a stop.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

/// Maximum accepted receipt payload size in bytes (matches `workspace.js` 32 KiB limit).
pub const MAX_RECEIPT_BYTES: usize = 32_768;

/// Status of an imported controller receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptStatus {
    Blocked,
    Dispatched,
    StopRequested,
    StopConfirmed,
}

impl ReceiptStatus {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "blocked" => Some(Self::Blocked),
            "dispatched" => Some(Self::Dispatched),
            "stop_requested" => Some(Self::StopRequested),
            "stop_confirmed" => Some(Self::StopConfirmed),
            _ => None,
        }
    }
}

/// Contact state reported in a controller receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contact {
    Connected,
    Lost,
}

impl Contact {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "connected" => Some(Self::Connected),
            "lost" => Some(Self::Lost),
            _ => None,
        }
    }
}

/// Event kind in a multi-frame receipt observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservationEvent {
    PrelossAck,
    FreshAck,
}

impl ObservationEvent {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "preloss_ack" => Some(Self::PrelossAck),
            "fresh_ack" => Some(Self::FreshAck),
            _ => None,
        }
    }
}

/// A single observation frame in a multi-frame controller receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    pub event: ObservationEvent,
    pub status: ReceiptStatus,
    pub dispatches: Vec<String>,
    pub current_in_flight: Option<u64>,
    pub completed: Option<u64>,
}

/// Contact and in-flight telemetry attached to a receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactTelemetry {
    pub contact: Contact,
    pub last_reported_in_flight: Option<u64>,
    pub current_in_flight: Option<u64>,
}

/// Structured representation of a controller receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub simulated: bool,
    pub status: ReceiptStatus,
    pub initial_queued: u64,
    pub dispatches: Vec<String>,
    pub completed: Option<u64>,
    pub code: Option<String>,
    pub telemetry: Option<ContactTelemetry>,
    pub observations: Option<Vec<Observation>>,
}

/// Validated, projected receipt with canonical user-facing wording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptProjection {
    pub status: ReceiptStatus,
    pub contact: Option<Contact>,
    pub dispatches: Vec<String>,
    pub current_in_flight: Option<u64>,
    pub last_reported_in_flight: Option<u64>,
    pub completed: Option<u64>,
    pub summary: String,
}

/// Errors produced when parsing, validating, or projecting a receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiptError {
    PayloadTooLarge,
    MalformedJson(String),
    NotSimulated,
    InventedCompletion,
    UnexpectedCurrentInFlight,
    InvalidFieldSet(String),
    InvalidFieldType(&'static str),
    InvalidVariant(String),
    StaleAckFalseConfirmation,
    InvalidObservations(String),
}

impl fmt::Display for ReceiptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PayloadTooLarge => write!(f, "receipt payload exceeds {MAX_RECEIPT_BYTES} bytes"),
            Self::MalformedJson(msg) => write!(f, "malformed JSON: {msg}"),
            Self::NotSimulated => write!(f, "receipt must have simulated == true"),
            Self::InventedCompletion => {
                write!(f, "completed must be null (completion is not reported)")
            }
            Self::UnexpectedCurrentInFlight => {
                write!(f, "current_in_flight must be null when activity is unknown")
            }
            Self::InvalidFieldSet(msg) => write!(f, "invalid field set: {msg}"),
            Self::InvalidFieldType(field) => write!(f, "invalid type for field '{field}'"),
            Self::InvalidVariant(msg) => write!(f, "invalid receipt variant: {msg}"),
            Self::StaleAckFalseConfirmation => {
                write!(f, "stale/preloss ack cannot claim stop_confirmed")
            }
            Self::InvalidObservations(msg) => write!(f, "invalid observations: {msg}"),
        }
    }
}

impl std::error::Error for ReceiptError {}

fn is_first_only(dispatches: &[String]) -> bool {
    dispatches.len() == 1 && dispatches[0] == "first"
}

fn is_first_and_second(dispatches: &[String]) -> bool {
    dispatches.len() == 2 && dispatches[0] == "first" && dispatches[1] == "second"
}

fn stop_phrase(status: ReceiptStatus) -> Result<&'static str, ReceiptError> {
    match status {
        ReceiptStatus::StopRequested => Ok("Stop requested; not confirmed."),
        ReceiptStatus::StopConfirmed => Ok("Stop confirmed."),
        _ => Err(ReceiptError::InvalidVariant(
            "expected stop_requested or stop_confirmed".into(),
        )),
    }
}

/// Validates and projects a structured [`Receipt`] into a [`ReceiptProjection`].
pub fn project_receipt(receipt: &Receipt) -> Result<ReceiptProjection, ReceiptError> {
    if !receipt.simulated {
        return Err(ReceiptError::NotSimulated);
    }
    if receipt.completed.is_some() {
        return Err(ReceiptError::InventedCompletion);
    }

    // Variant 1: Blocked (base + code, no telemetry, no observations)
    if let Some(code) = &receipt.code {
        if receipt.telemetry.is_some() || receipt.observations.is_some() {
            return Err(ReceiptError::InvalidFieldSet(
                "blocked receipt cannot include telemetry or observations".into(),
            ));
        }
        let _ = code;
        if receipt.status == ReceiptStatus::Blocked
            && receipt.initial_queued == 0
            && receipt.dispatches.is_empty()
        {
            return Ok(ReceiptProjection {
                status: ReceiptStatus::Blocked,
                contact: None,
                dispatches: Vec::new(),
                current_in_flight: None,
                last_reported_in_flight: None,
                completed: None,
                summary: "Nothing was queued or dispatched.".to_string(),
            });
        }
        return Err(ReceiptError::InvalidVariant(
            "blocked receipt requires status=blocked, initial_queued=0, dispatches=[]".into(),
        ));
    }

    // Variant 2 & 3: Base-only receipts (no telemetry, no observations)
    if receipt.telemetry.is_none() {
        if receipt.observations.is_some() {
            return Err(ReceiptError::InvalidFieldSet(
                "observations require contact telemetry".into(),
            ));
        }
        if receipt.initial_queued != 2 {
            return Err(ReceiptError::InvalidVariant(
                "base receipt requires initial_queued=2".into(),
            ));
        }
        if receipt.status == ReceiptStatus::Dispatched && is_first_and_second(&receipt.dispatches) {
            return Ok(ReceiptProjection {
                status: ReceiptStatus::Dispatched,
                contact: None,
                dispatches: receipt.dispatches.clone(),
                current_in_flight: None,
                last_reported_in_flight: None,
                completed: None,
                summary: "First and second steps were dispatched in order. Completion not reported."
                    .to_string(),
            });
        }
        if is_first_only(&receipt.dispatches)
            && matches!(
                receipt.status,
                ReceiptStatus::StopRequested | ReceiptStatus::StopConfirmed
            )
        {
            let stop = stop_phrase(receipt.status)?;
            return Ok(ReceiptProjection {
                status: receipt.status,
                contact: None,
                dispatches: receipt.dispatches.clone(),
                current_in_flight: None,
                last_reported_in_flight: None,
                completed: None,
                summary: format!(
                    "{stop} Only the first step was dispatched. Completion not reported."
                ),
            });
        }
        return Err(ReceiptError::InvalidVariant(
            "invalid base receipt status or dispatches".into(),
        ));
    }

    // Variants 4, 5, 6: Telemetry present
    let telemetry = receipt.telemetry.as_ref().unwrap();
    if receipt.initial_queued != 2 || !is_first_only(&receipt.dispatches) {
        return Err(ReceiptError::InvalidVariant(
            "telemetry receipt requires initial_queued=2 and dispatches=[\"first\"]".into(),
        ));
    }
    if telemetry.current_in_flight.is_some() {
        return Err(ReceiptError::UnexpectedCurrentInFlight);
    }

    // Variant 4: Contact lost (no observations)
    if receipt.observations.is_none() && telemetry.contact == Contact::Lost {
        if receipt.status != ReceiptStatus::StopRequested {
            return Err(ReceiptError::InvalidVariant(
                "contact lost receipt requires status=stop_requested".into(),
            ));
        }
        let tail = match telemetry.last_reported_in_flight {
            None => "No in-flight count reported.".to_string(),
            Some(n) => format!("Last reported in flight: {n}."),
        };
        return Ok(ReceiptProjection {
            status: ReceiptStatus::StopRequested,
            contact: Some(Contact::Lost),
            dispatches: receipt.dispatches.clone(),
            current_in_flight: None,
            last_reported_in_flight: telemetry.last_reported_in_flight,
            completed: None,
            summary: format!(
                "Contact lost. Stop requested; not confirmed. Only the first step was dispatched. Current activity unknown. Completion not reported. {tail}"
            ),
        });
    }

    // Variant 5: Contact restored without observations
    if receipt.observations.is_none() && telemetry.contact == Contact::Connected {
        if telemetry.last_reported_in_flight != Some(1) {
            return Err(ReceiptError::InvalidVariant(
                "contact restored receipt requires last_reported_in_flight=1".into(),
            ));
        }
        if !matches!(
            receipt.status,
            ReceiptStatus::StopRequested | ReceiptStatus::StopConfirmed
        ) {
            return Err(ReceiptError::InvalidVariant(
                "contact restored receipt requires stop_requested or stop_confirmed".into(),
            ));
        }
        let stop = stop_phrase(receipt.status)?;
        return Ok(ReceiptProjection {
            status: receipt.status,
            contact: Some(Contact::Connected),
            dispatches: receipt.dispatches.clone(),
            current_in_flight: None,
            last_reported_in_flight: Some(1),
            completed: None,
            summary: format!(
                "Contact restored. {stop} Only the first step was dispatched. Current activity unknown. Completion not reported. Last reported in flight: 1."
            ),
        });
    }

    // Variant 6: Connected with 2-frame observations
    let observations = receipt
        .observations
        .as_ref()
        .ok_or_else(|| ReceiptError::InvalidVariant("unhandled telemetry state".into()))?;

    if telemetry.contact != Contact::Connected
        || receipt.status != ReceiptStatus::StopConfirmed
        || telemetry.last_reported_in_flight != Some(1)
    {
        return Err(ReceiptError::InvalidObservations(
            "observations require contact=connected, status=stop_confirmed, last_reported_in_flight=1"
                .into(),
        ));
    }

    if observations.len() != 2 {
        return Err(ReceiptError::InvalidObservations(
            "observations must contain exactly 2 frames".into(),
        ));
    }

    let expected = [
        (ObservationEvent::PrelossAck, ReceiptStatus::StopRequested),
        (ObservationEvent::FreshAck, ReceiptStatus::StopConfirmed),
    ];

    for (frame, (exp_event, exp_status)) in observations.iter().zip(expected.iter()) {
        if frame.completed.is_some() {
            return Err(ReceiptError::InventedCompletion);
        }
        if frame.current_in_flight.is_some() {
            return Err(ReceiptError::UnexpectedCurrentInFlight);
        }
        if !is_first_only(&frame.dispatches) {
            return Err(ReceiptError::InvalidObservations(
                "observation dispatches must be [\"first\"]".into(),
            ));
        }
        if frame.event == ObservationEvent::PrelossAck
            && frame.status == ReceiptStatus::StopConfirmed
        {
            return Err(ReceiptError::StaleAckFalseConfirmation);
        }
        if frame.event != *exp_event || frame.status != *exp_status {
            return Err(ReceiptError::InvalidObservations(
                "observations must be [preloss_ack->stop_requested, fresh_ack->stop_confirmed]"
                    .into(),
            ));
        }
    }

    Ok(ReceiptProjection {
        status: ReceiptStatus::StopConfirmed,
        contact: Some(Contact::Connected),
        dispatches: receipt.dispatches.clone(),
        current_in_flight: None,
        last_reported_in_flight: Some(1),
        completed: None,
        summary: [
            "1. Stop requested; not confirmed. Only the first step was dispatched. Current activity unknown. Completion not reported.",
            "2. Stop confirmed. Only the first step was dispatched. Current activity unknown. Completion not reported.",
        ]
        .join("\n"),
    })
}

/// Parses an untrusted JSON receipt string and projects it, enforcing strict schema and invariants.
pub fn parse_and_project_receipt(input: &str) -> Result<ReceiptProjection, ReceiptError> {
    if input.len() > MAX_RECEIPT_BYTES {
        return Err(ReceiptError::PayloadTooLarge);
    }
    let value = JsonParser::new(input).parse_root()?;
    let receipt = decode_receipt(&value)?;
    project_receipt(&receipt)
}

// ============================================================================
// Strict, std-only JSON parser & decoder for untrusted receipt payloads
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
enum JsonValue {
    Null,
    Bool(bool),
    Uint(u64),
    InvalidNumber,
    Str(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r') {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let b = self.bytes.get(self.pos).copied()?;
        self.pos += 1;
        Some(b)
    }

    fn parse_root(&mut self) -> Result<JsonValue, ReceiptError> {
        self.skip_ws();
        let val = self.parse_value()?;
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return Err(ReceiptError::MalformedJson("trailing characters".into()));
        }
        Ok(val)
    }

    fn parse_value(&mut self) -> Result<JsonValue, ReceiptError> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonValue::Str),
            Some(b't') => self.expect_literal(b"true", JsonValue::Bool(true)),
            Some(b'f') => self.expect_literal(b"false", JsonValue::Bool(false)),
            Some(b'n') => self.expect_literal(b"null", JsonValue::Null),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            Some(c) => Err(ReceiptError::MalformedJson(format!(
                "unexpected byte '{}'",
                c as char
            ))),
            None => Err(ReceiptError::MalformedJson("unexpected end of input".into())),
        }
    }

    fn expect_literal(&mut self, lit: &[u8], out: JsonValue) -> Result<JsonValue, ReceiptError> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(out)
        } else {
            Err(ReceiptError::MalformedJson("invalid literal".into()))
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, ReceiptError> {
        let start = self.pos;
        let mut is_valid_uint = true;
        if self.peek() == Some(b'-') {
            is_valid_uint = false;
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(ReceiptError::MalformedJson("invalid negative number".into()));
            }
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(ReceiptError::MalformedJson("leading zero in number".into()));
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(ReceiptError::MalformedJson("invalid number".into())),
        }
        if self.peek() == Some(b'.') {
            is_valid_uint = false;
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(ReceiptError::MalformedJson("invalid fraction".into()));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_valid_uint = false;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(ReceiptError::MalformedJson("invalid exponent".into()));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if !is_valid_uint {
            return Ok(JsonValue::InvalidNumber);
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| ReceiptError::MalformedJson("invalid utf-8 in number".into()))?;
        Ok(match s.parse::<u64>() {
            Ok(n) => JsonValue::Uint(n),
            Err(_) => JsonValue::InvalidNumber,
        })
    }

    fn parse_string(&mut self) -> Result<String, ReceiptError> {
        if self.next() != Some(b'"') {
            return Err(ReceiptError::MalformedJson("expected '\"'".into()));
        }
        let mut out = String::new();
        while let Some(b) = self.next() {
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self
                        .next()
                        .ok_or_else(|| ReceiptError::MalformedJson("unterminated escape".into()))?;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let cp = self.parse_hex4()?;
                            let ch = char::from_u32(cp).ok_or_else(|| {
                                ReceiptError::MalformedJson("invalid unicode scalar".into())
                            })?;
                            out.push(ch);
                        }
                        _ => return Err(ReceiptError::MalformedJson("invalid escape".into())),
                    }
                }
                0..=0x1F => {
                    return Err(ReceiptError::MalformedJson(
                        "unescaped control character".into(),
                    ))
                }
                _ if b < 0x80 => out.push(b as char),
                _ => {
                    // Decode UTF-8 multi-byte sequence from slice
                    let start = self.pos - 1;
                    let width = if b & 0xE0 == 0xC0 {
                        2
                    } else if b & 0xF0 == 0xE0 {
                        3
                    } else if b & 0xF8 == 0xF0 {
                        4
                    } else {
                        return Err(ReceiptError::MalformedJson("invalid utf-8".into()));
                    };
                    let end = start + width;
                    if end > self.bytes.len() {
                        return Err(ReceiptError::MalformedJson("truncated utf-8".into()));
                    }
                    let s = std::str::from_utf8(&self.bytes[start..end])
                        .map_err(|_| ReceiptError::MalformedJson("invalid utf-8".into()))?;
                    out.push_str(s);
                    self.pos = end;
                }
            }
        }
        Err(ReceiptError::MalformedJson("unterminated string".into()))
    }

    fn parse_hex4(&mut self) -> Result<u32, ReceiptError> {
        let mut val = 0u32;
        for _ in 0..4 {
            let b = self
                .next()
                .ok_or_else(|| ReceiptError::MalformedJson("truncated \\u escape".into()))?;
            let digit = match b {
                b'0'..=b'9' => (b - b'0') as u32,
                b'a'..=b'f' => (b - b'a' + 10) as u32,
                b'A'..=b'F' => (b - b'A' + 10) as u32,
                _ => return Err(ReceiptError::MalformedJson("invalid hex digit".into())),
            };
            val = (val << 4) | digit;
        }
        Ok(val)
    }

    fn parse_array(&mut self) -> Result<JsonValue, ReceiptError> {
        self.next(); // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.next();
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.next() {
                Some(b',') => continue,
                Some(b']') => return Ok(JsonValue::Array(items)),
                _ => return Err(ReceiptError::MalformedJson("expected ',' or ']'".into())),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, ReceiptError> {
        self.next(); // '{'
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.next();
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.next() != Some(b':') {
                return Err(ReceiptError::MalformedJson("expected ':'".into()));
            }
            let val = self.parse_value()?;
            if map.insert(key, val).is_some() {
                return Err(ReceiptError::MalformedJson("duplicate object key".into()));
            }
            self.skip_ws();
            match self.next() {
                Some(b',') => continue,
                Some(b'}') => return Ok(JsonValue::Object(map)),
                _ => return Err(ReceiptError::MalformedJson("expected ',' or '}'".into())),
            }
        }
    }
}

fn has_exact_keys(obj: &BTreeMap<String, JsonValue>, expected: &[&str]) -> bool {
    obj.len() == expected.len() && expected.iter().all(|k| obj.contains_key(*k))
}

fn get_str<'a>(
    obj: &'a BTreeMap<String, JsonValue>,
    key: &'static str,
) -> Result<&'a str, ReceiptError> {
    match obj.get(key) {
        Some(JsonValue::Str(s)) => Ok(s.as_str()),
        _ => Err(ReceiptError::InvalidFieldType(key)),
    }
}

fn get_bool(obj: &BTreeMap<String, JsonValue>, key: &'static str) -> Result<bool, ReceiptError> {
    match obj.get(key) {
        Some(JsonValue::Bool(b)) => Ok(*b),
        _ => Err(ReceiptError::InvalidFieldType(key)),
    }
}

fn get_u64(obj: &BTreeMap<String, JsonValue>, key: &'static str) -> Result<u64, ReceiptError> {
    match obj.get(key) {
        Some(JsonValue::Uint(n)) => Ok(*n),
        _ => Err(ReceiptError::InvalidFieldType(key)),
    }
}

fn get_opt_u64(
    obj: &BTreeMap<String, JsonValue>,
    key: &'static str,
) -> Result<Option<u64>, ReceiptError> {
    match obj.get(key) {
        Some(JsonValue::Null) => Ok(None),
        Some(JsonValue::Uint(n)) => Ok(Some(*n)),
        _ => Err(ReceiptError::InvalidFieldType(key)),
    }
}

fn get_str_array(
    obj: &BTreeMap<String, JsonValue>,
    key: &'static str,
) -> Result<Vec<String>, ReceiptError> {
    match obj.get(key) {
        Some(JsonValue::Array(arr)) => arr
            .iter()
            .map(|v| match v {
                JsonValue::Str(s) => Ok(s.clone()),
                _ => Err(ReceiptError::InvalidFieldType(key)),
            })
            .collect(),
        _ => Err(ReceiptError::InvalidFieldType(key)),
    }
}

fn decode_observation(val: &JsonValue) -> Result<Observation, ReceiptError> {
    let obj = match val {
        JsonValue::Object(m) => m,
        _ => return Err(ReceiptError::InvalidObservations("frame must be an object".into())),
    };
    const FRAME_KEYS: &[&str] = &[
        "event",
        "status",
        "dispatches",
        "current_in_flight",
        "completed",
    ];
    if !has_exact_keys(obj, FRAME_KEYS) {
        return Err(ReceiptError::InvalidFieldSet(
            "observation frame has missing or extra keys".into(),
        ));
    }
    let event_s = get_str(obj, "event")?;
    let event = ObservationEvent::from_str(event_s)
        .ok_or_else(|| ReceiptError::InvalidObservations(format!("unknown event '{event_s}'")))?;
    let status_s = get_str(obj, "status")?;
    let status = ReceiptStatus::from_str(status_s)
        .ok_or_else(|| ReceiptError::InvalidObservations(format!("unknown status '{status_s}'")))?;
    let dispatches = get_str_array(obj, "dispatches")?;
    let current_in_flight = get_opt_u64(obj, "current_in_flight")?;
    let completed = get_opt_u64(obj, "completed")?;
    Ok(Observation {
        event,
        status,
        dispatches,
        current_in_flight,
        completed,
    })
}

fn decode_receipt(val: &JsonValue) -> Result<Receipt, ReceiptError> {
    let obj = match val {
        JsonValue::Object(m) => m,
        _ => return Err(ReceiptError::MalformedJson("root must be a JSON object".into())),
    };

    const BASE: &[&str] = &[
        "simulated",
        "status",
        "initial_queued",
        "dispatches",
        "completed",
    ];
    const BLOCKED: &[&str] = &[
        "simulated",
        "status",
        "initial_queued",
        "dispatches",
        "completed",
        "code",
    ];
    const OBSERVED: &[&str] = &[
        "simulated",
        "status",
        "initial_queued",
        "dispatches",
        "completed",
        "contact",
        "last_reported_in_flight",
        "current_in_flight",
    ];
    const OBSERVED_MULTI: &[&str] = &[
        "simulated",
        "status",
        "initial_queued",
        "dispatches",
        "completed",
        "contact",
        "last_reported_in_flight",
        "current_in_flight",
        "observations",
    ];

    let has_base = has_exact_keys(obj, BASE);
    let has_blocked = has_exact_keys(obj, BLOCKED);
    let has_observed = has_exact_keys(obj, OBSERVED);
    let has_multi = has_exact_keys(obj, OBSERVED_MULTI);

    if !(has_base || has_blocked || has_observed || has_multi) {
        return Err(ReceiptError::InvalidFieldSet(
            "missing required keys or unexpected extra keys".into(),
        ));
    }

    let simulated = get_bool(obj, "simulated")?;
    let status_s = get_str(obj, "status")?;
    let status = ReceiptStatus::from_str(status_s)
        .ok_or_else(|| ReceiptError::InvalidVariant(format!("unknown status '{status_s}'")))?;
    let initial_queued = get_u64(obj, "initial_queued")?;
    let dispatches = get_str_array(obj, "dispatches")?;
    let completed = get_opt_u64(obj, "completed")?;

    let code = if has_blocked {
        Some(get_str(obj, "code")?.to_string())
    } else {
        None
    };

    let telemetry = if has_observed || has_multi {
        let contact_s = get_str(obj, "contact")?;
        let contact = Contact::from_str(contact_s).ok_or_else(|| {
            ReceiptError::InvalidVariant(format!("unknown contact '{contact_s}'"))
        })?;
        let last_reported_in_flight = get_opt_u64(obj, "last_reported_in_flight")?;
        let current_in_flight = get_opt_u64(obj, "current_in_flight")?;
        Some(ContactTelemetry {
            contact,
            last_reported_in_flight,
            current_in_flight,
        })
    } else {
        None
    };

    let observations = if has_multi {
        match obj.get("observations") {
            Some(JsonValue::Array(arr)) => {
                let mut frames = Vec::with_capacity(arr.len());
                for item in arr {
                    frames.push(decode_observation(item)?);
                }
                Some(frames)
            }
            _ => return Err(ReceiptError::InvalidFieldType("observations")),
        }
    } else {
        None
    };

    Ok(Receipt {
        simulated,
        status,
        initial_queued,
        dispatches,
        completed,
        code,
        telemetry,
        observations,
    })
}

// ============================================================================
// Deterministic RunSession model (matches model.js & receipt_contract/cases.json)
// ============================================================================

/// Contract-level status of a simulated run session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    Ready,
    Running,
    HaltRequested,
    HaltConfirmed,
    ContactLost,
    Completed,
}

/// Projection of a [`RunSession`] matching `tests/receipt_contract/cases.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunProjection {
    pub status: RunStatus,
    pub completed: Option<u64>,
    pub in_flight: Option<u64>,
}

/// Deterministic run state machine mirroring `CrewModel` in `apps/crew_workspace/model.js`.
#[derive(Debug, Clone)]
pub struct RunSession {
    status: RunStatus,
    id: Option<String>,
    seen_ids: HashSet<String>,
    done_count: u64,
    pending_request: Option<String>,
    last_reported_completed: Option<u64>,
    last_reported_in_flight: Option<u64>,
}

impl Default for RunSession {
    fn default() -> Self {
        Self::new()
    }
}

impl RunSession {
    /// Creates a fresh idle/ready session.
    pub fn new() -> Self {
        Self {
            status: RunStatus::Ready,
            id: None,
            seen_ids: HashSet::new(),
            done_count: 0,
            pending_request: None,
            last_reported_completed: None,
            last_reported_in_flight: None,
        }
    }

    /// Starts a run if `id` is non-empty, not previously used on this session, and state allows.
    pub fn start(&mut self, id: &str) -> bool {
        if id.is_empty()
            || !matches!(
                self.status,
                RunStatus::Ready | RunStatus::Completed | RunStatus::HaltConfirmed
            )
            || self.seen_ids.contains(id)
        {
            return false;
        }
        self.seen_ids.insert(id.to_string());
        self.status = RunStatus::Running;
        self.id = Some(id.to_string());
        self.done_count = 0;
        self.pending_request = None;
        self.last_reported_completed = None;
        self.last_reported_in_flight = None;
        true
    }

    /// Explicitly reports a completed count (does not affect `in_flight`).
    pub fn report_completed(&mut self, id: &str, count: u64) -> bool {
        if self.id.as_deref() != Some(id)
            || !matches!(self.status, RunStatus::Running | RunStatus::HaltRequested)
        {
            return false;
        }
        self.last_reported_completed = Some(count);
        true
    }

    /// Explicitly reports an in-flight count (does not affect `completed`).
    pub fn report_in_flight(&mut self, id: &str, count: u64) -> bool {
        if self.id.as_deref() != Some(id)
            || !matches!(self.status, RunStatus::Running | RunStatus::HaltRequested)
        {
            return false;
        }
        self.last_reported_in_flight = Some(count);
        true
    }

    /// Advances one step; completes the run on step 4.
    pub fn step(&mut self, id: &str) -> bool {
        if self.id.as_deref() != Some(id) || self.status != RunStatus::Running {
            return false;
        }
        self.done_count += 1;
        self.last_reported_completed = Some(self.done_count);
        if self.done_count == 4 {
            self.status = RunStatus::Completed;
        }
        true
    }

    /// Requests a stop while running; returns the request token if accepted.
    pub fn stop(&mut self) -> Option<String> {
        if self.status != RunStatus::Running {
            return None;
        }
        let id = self.id.as_ref()?;
        let req = format!("stop-{id}");
        self.status = RunStatus::HaltRequested;
        self.pending_request = Some(req.clone());
        Some(req)
    }

    /// Confirms a stop ONLY when in `HaltRequested` and both `id` and `request` match.
    /// Never invents or modifies `completed`.
    pub fn ack(&mut self, id: &str, request: &str) -> bool {
        if self.status != RunStatus::HaltRequested
            || self.id.as_deref() != Some(id)
            || self.pending_request.as_deref() != Some(request)
        {
            return false;
        }
        self.status = RunStatus::HaltConfirmed;
        true
    }

    /// Marks contact lost when running or halt-requested. Preserves `None` counts as unknown.
    pub fn contact_lost(&mut self, id: &str) -> bool {
        if self.id.as_deref() != Some(id)
            || !matches!(self.status, RunStatus::Running | RunStatus::HaltRequested)
        {
            return false;
        }
        self.status = RunStatus::ContactLost;
        true
    }

    /// Returns the current contract projection.
    pub fn projection(&self) -> RunProjection {
        RunProjection {
            status: self.status,
            completed: self.last_reported_completed,
            in_flight: self.last_reported_in_flight,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- Normal receipt import & wording tests ----

    #[test]
    fn blocked_receipt_projects_correctly() {
        let json = r#"{
            "simulated": true,
            "status": "blocked",
            "initial_queued": 0,
            "dispatches": [],
            "completed": null,
            "code": "empty_queue"
        }"#;
        let proj = parse_and_project_receipt(json).expect("valid blocked receipt");
        assert_eq!(proj.status, ReceiptStatus::Blocked);
        assert_eq!(proj.completed, None);
        assert_eq!(proj.current_in_flight, None);
        assert_eq!(proj.summary, "Nothing was queued or dispatched.");
    }

    #[test]
    fn dispatched_receipt_projects_order_and_unreported_completion() {
        let json = r#"{
            "simulated": true,
            "status": "dispatched",
            "initial_queued": 2,
            "dispatches": ["first", "second"],
            "completed": null
        }"#;
        let proj = parse_and_project_receipt(json).expect("valid dispatched receipt");
        assert_eq!(proj.status, ReceiptStatus::Dispatched);
        assert_eq!(proj.dispatches, vec!["first", "second"]);
        assert_eq!(proj.completed, None);
        assert_eq!(
            proj.summary,
            "First and second steps were dispatched in order. Completion not reported."
        );
    }

    #[test]
    fn base_stop_requested_vs_stop_confirmed_wording() {
        let req_json = r#"{
            "simulated": true,
            "status": "stop_requested",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null
        }"#;
        let conf_json = r#"{
            "simulated": true,
            "status": "stop_confirmed",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null
        }"#;

        let req = parse_and_project_receipt(req_json).unwrap();
        assert_eq!(req.status, ReceiptStatus::StopRequested);
        assert_eq!(req.completed, None);
        assert_eq!(
            req.summary,
            "Stop requested; not confirmed. Only the first step was dispatched. Completion not reported."
        );

        let conf = parse_and_project_receipt(conf_json).unwrap();
        assert_eq!(conf.status, ReceiptStatus::StopConfirmed);
        assert_eq!(conf.completed, None);
        assert_eq!(
            conf.summary,
            "Stop confirmed. Only the first step was dispatched. Completion not reported."
        );
    }

    #[test]
    fn contact_lost_preserves_unknown_in_flight_and_unreported_count() {
        let json_none = r#"{
            "simulated": true,
            "status": "stop_requested",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "lost",
            "last_reported_in_flight": null,
            "current_in_flight": null
        }"#;
        let p1 = parse_and_project_receipt(json_none).unwrap();
        assert_eq!(p1.contact, Some(Contact::Lost));
        assert_eq!(p1.current_in_flight, None);
        assert_eq!(p1.last_reported_in_flight, None);
        assert_eq!(p1.completed, None);
        assert_eq!(
            p1.summary,
            "Contact lost. Stop requested; not confirmed. Only the first step was dispatched. Current activity unknown. Completion not reported. No in-flight count reported."
        );

        let json_some = r#"{
            "simulated": true,
            "status": "stop_requested",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "lost",
            "last_reported_in_flight": 1,
            "current_in_flight": null
        }"#;
        let p2 = parse_and_project_receipt(json_some).unwrap();
        assert_eq!(p2.current_in_flight, None);
        assert_eq!(p2.last_reported_in_flight, Some(1));
        assert_eq!(
            p2.summary,
            "Contact lost. Stop requested; not confirmed. Only the first step was dispatched. Current activity unknown. Completion not reported. Last reported in flight: 1."
        );
    }

    #[test]
    fn contact_restored_single_frame_requested_and_confirmed() {
        let json = r#"{
            "simulated": true,
            "status": "stop_confirmed",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "connected",
            "last_reported_in_flight": 1,
            "current_in_flight": null
        }"#;
        let proj = parse_and_project_receipt(json).unwrap();
        assert_eq!(proj.status, ReceiptStatus::StopConfirmed);
        assert_eq!(proj.contact, Some(Contact::Connected));
        assert_eq!(proj.current_in_flight, None);
        assert_eq!(proj.completed, None);
        assert_eq!(
            proj.summary,
            "Contact restored. Stop confirmed. Only the first step was dispatched. Current activity unknown. Completion not reported. Last reported in flight: 1."
        );
    }

    #[test]
    fn multi_frame_observations_preloss_then_fresh_ack() {
        let json = r#"{
            "simulated": true,
            "status": "stop_confirmed",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "connected",
            "last_reported_in_flight": 1,
            "current_in_flight": null,
            "observations": [
                {
                    "event": "preloss_ack",
                    "status": "stop_requested",
                    "dispatches": ["first"],
                    "current_in_flight": null,
                    "completed": null
                },
                {
                    "event": "fresh_ack",
                    "status": "stop_confirmed",
                    "dispatches": ["first"],
                    "current_in_flight": null,
                    "completed": null
                }
            ]
        }"#;
        let proj = parse_and_project_receipt(json).unwrap();
        assert_eq!(proj.status, ReceiptStatus::StopConfirmed);
        assert_eq!(proj.completed, None);
        assert_eq!(proj.current_in_flight, None);
        assert_eq!(
            proj.summary,
            "1. Stop requested; not confirmed. Only the first step was dispatched. Current activity unknown. Completion not reported.\n2. Stop confirmed. Only the first step was dispatched. Current activity unknown. Completion not reported."
        );
    }

    // ---- Counterexamples: rejecting invalid / deceptive receipts ----

    #[test]
    fn counterexample_rejects_invented_completion_top_level_and_in_observation() {
        let top_level = r#"{
            "simulated": true,
            "status": "stop_confirmed",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": 1
        }"#;
        assert_eq!(
            parse_and_project_receipt(top_level),
            Err(ReceiptError::InventedCompletion)
        );

        let in_frame = r#"{
            "simulated": true,
            "status": "stop_confirmed",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "connected",
            "last_reported_in_flight": 1,
            "current_in_flight": null,
            "observations": [
                {
                    "event": "preloss_ack",
                    "status": "stop_requested",
                    "dispatches": ["first"],
                    "current_in_flight": null,
                    "completed": 0
                },
                {
                    "event": "fresh_ack",
                    "status": "stop_confirmed",
                    "dispatches": ["first"],
                    "current_in_flight": null,
                    "completed": null
                }
            ]
        }"#;
        assert_eq!(
            parse_and_project_receipt(in_frame),
            Err(ReceiptError::InventedCompletion)
        );
    }

    #[test]
    fn counterexample_rejects_stale_preloss_ack_false_confirmation() {
        let json = r#"{
            "simulated": true,
            "status": "stop_confirmed",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "connected",
            "last_reported_in_flight": 1,
            "current_in_flight": null,
            "observations": [
                {
                    "event": "preloss_ack",
                    "status": "stop_confirmed",
                    "dispatches": ["first"],
                    "current_in_flight": null,
                    "completed": null
                },
                {
                    "event": "fresh_ack",
                    "status": "stop_confirmed",
                    "dispatches": ["first"],
                    "current_in_flight": null,
                    "completed": null
                }
            ]
        }"#;
        assert_eq!(
            parse_and_project_receipt(json),
            Err(ReceiptError::StaleAckFalseConfirmation)
        );
    }

    #[test]
    fn counterexample_rejects_contact_lost_claiming_stop_confirmed() {
        let json = r#"{
            "simulated": true,
            "status": "stop_confirmed",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "lost",
            "last_reported_in_flight": 1,
            "current_in_flight": null
        }"#;
        assert!(matches!(
            parse_and_project_receipt(json),
            Err(ReceiptError::InvalidVariant(_))
        ));
    }

    #[test]
    fn counterexample_rejects_non_null_current_in_flight() {
        let json = r#"{
            "simulated": true,
            "status": "stop_requested",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "lost",
            "last_reported_in_flight": 1,
            "current_in_flight": 1
        }"#;
        assert_eq!(
            parse_and_project_receipt(json),
            Err(ReceiptError::UnexpectedCurrentInFlight)
        );
    }

    #[test]
    fn counterexample_rejects_malformed_missing_extra_and_negative_fields() {
        // Missing required field (`completed`)
        let missing = r#"{
            "simulated": true,
            "status": "dispatched",
            "initial_queued": 2,
            "dispatches": ["first", "second"]
        }"#;
        assert!(matches!(
            parse_and_project_receipt(missing),
            Err(ReceiptError::InvalidFieldSet(_))
        ));

        // Extra unexpected field
        let extra = r#"{
            "simulated": true,
            "status": "dispatched",
            "initial_queued": 2,
            "dispatches": ["first", "second"],
            "completed": null,
            "extra": 42
        }"#;
        assert!(matches!(
            parse_and_project_receipt(extra),
            Err(ReceiptError::InvalidFieldSet(_))
        ));

        // Negative integer in last_reported_in_flight
        let negative = r#"{
            "simulated": true,
            "status": "stop_requested",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "lost",
            "last_reported_in_flight": -1,
            "current_in_flight": null
        }"#;
        assert_eq!(
            parse_and_project_receipt(negative),
            Err(ReceiptError::InvalidFieldType("last_reported_in_flight"))
        );

        // Not simulated
        let non_sim = r#"{
            "simulated": false,
            "status": "dispatched",
            "initial_queued": 2,
            "dispatches": ["first", "second"],
            "completed": null
        }"#;
        assert_eq!(
            parse_and_project_receipt(non_sim),
            Err(ReceiptError::NotSimulated)
        );

        // Malformed JSON / trailing garbage
        assert!(matches!(
            parse_and_project_receipt("{bad json"),
            Err(ReceiptError::MalformedJson(_))
        ));
        assert!(matches!(
            parse_and_project_receipt(r#"{"simulated":true} trailing"#),
            Err(ReceiptError::MalformedJson(_))
        ));
    }

    // ---- RunSession contract cases (tests/receipt_contract/cases.json) ----

    #[test]
    fn contract_cases_from_spec() {
        // 1. "no run"
        let s = RunSession::new();
        assert_eq!(
            s.projection(),
            RunProjection {
                status: RunStatus::Ready,
                completed: None,
                in_flight: None,
            }
        );

        // 2. "loss before report"
        let mut s = RunSession::new();
        assert!(s.start("1"));
        let req = s.stop().unwrap();
        assert!(s.contact_lost("1"));
        assert!(!s.ack("1", &req)); // ack after loss must not confirm
        assert_eq!(
            s.projection(),
            RunProjection {
                status: RunStatus::ContactLost,
                completed: None,
                in_flight: None,
            }
        );

        // 3. "zero completed is not a flight report"
        let mut s = RunSession::new();
        assert!(s.start("1"));
        assert!(s.report_completed("1", 0));
        assert!(s.contact_lost("1"));
        assert_eq!(
            s.projection(),
            RunProjection {
                status: RunStatus::ContactLost,
                completed: Some(0),
                in_flight: None,
            }
        );

        // 4. "zero in flight is not a completion report"
        let mut s = RunSession::new();
        assert!(s.start("1"));
        assert!(s.report_in_flight("1", 0));
        let _req = s.stop().unwrap();
        assert!(!s.ack("1", "wrong-request"));
        assert_eq!(
            s.projection(),
            RunProjection {
                status: RunStatus::HaltRequested,
                completed: None,
                in_flight: Some(0),
            }
        );

        // 5. "unequal counts survive confirmed stop"
        let mut s = RunSession::new();
        assert!(s.start("1"));
        assert!(s.step("1"));
        assert!(s.report_in_flight("1", 2));
        let req = s.stop().unwrap();
        assert!(s.ack("1", &req));
        assert!(!s.contact_lost("1")); // loss after confirmed stop does not overwrite status
        assert_eq!(
            s.projection(),
            RunProjection {
                status: RunStatus::HaltConfirmed,
                completed: Some(1),
                in_flight: Some(2),
            }
        );

        // 6. "no ack before request"
        let mut s = RunSession::new();
        assert!(s.start("1"));
        assert!(!s.ack("1", "stop-1"));
        assert_eq!(
            s.projection(),
            RunProjection {
                status: RunStatus::Running,
                completed: None,
                in_flight: None,
            }
        );

        // 7. "ordinary completion"
        let mut s = RunSession::new();
        assert!(s.start("1"));
        for _ in 0..4 {
            assert!(s.step("1"));
        }
        assert_eq!(
            s.projection(),
            RunProjection {
                status: RunStatus::Completed,
                completed: Some(4),
                in_flight: None,
            }
        );

        // Run ID recycling is rejected on the same session
        assert!(!s.start("1"));
        assert!(s.start("2"));
    }
}
