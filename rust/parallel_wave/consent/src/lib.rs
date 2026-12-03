//! Pure-std consent validation, pending-selection state machine, and SHA-256 plan binding.
//!
//! Mirrors the offline synthetic contracts in:
//! - `workstreams/integration/validator.py`
//! - `workstreams/integration/fixture_plan_binding.py`

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// Ordered synthetic fixture steps matching `synthetic_queue_demo.FIXTURE_STEPS`.
pub const FIXTURE_STEPS: &[(&str, &str, &str)] = &[
    ("first", "select", "fixture:button"),
    ("second", "select", "fixture:button"),
];

/// Supported synthetic queue modes matching `synthetic_queue_demo.QUEUE_MODES`.
pub const QUEUE_MODES: &[&str] = &[
    "continue",
    "pending",
    "stale",
    "confirmed",
    "loss-unreported",
    "loss-zero",
    "loss-one",
    "reconnect",
    "reconnect-wrong-run",
    "reconnect-wrong-request",
    "reconnect-preloss-ack",
    "reconnect-confirmed",
    "reconnect-sequence",
];

/// One ordered synthetic step in a plan preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub label: &'static str,
    pub action: &'static str,
    pub target: &'static str,
}

/// Bound plan preview matching `fixture_plan_binding.preview(mode)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanPreview {
    pub schema_version: u32,
    pub simulation_only: bool,
    pub mode: String,
    pub steps: Vec<Step>,
    pub preview_sha256: String,
}

/// Error returned when a fixture mode or suggestion is invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanBindingError {
    UnknownFixtureMode,
}

impl fmt::Display for PlanBindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFixtureMode => f.write_str("unknown fixture mode"),
        }
    }
}

impl std::error::Error for PlanBindingError {}

/// Compute the FIPS 180-4 SHA-256 digest of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            let j = i * 4;
            w[i] = u32::from_be_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Compute lowercase hexadecimal SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256(data);
    let mut s = String::with_capacity(64);
    for byte in digest {
        s.push(HEX[(byte >> 4) as usize] as char);
        s.push(HEX[(byte & 0x0f) as usize] as char);
    }
    s
}

fn push_json_escaped(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Serialize a plan in canonical JSON matching Python's
/// `json.dumps(plan, sort_keys=True, separators=(',', ':'))`.
fn canonical_plan_json(mode: &str, steps: &[Step]) -> String {
    // Top-level keys sorted lexicographically:
    // "mode", "schema_version", "simulation_only", "steps"
    // Step keys sorted lexicographically:
    // "action", "label", "target"
    let mut out = String::with_capacity(256);
    out.push_str("{\"mode\":");
    push_json_escaped(&mut out, mode);
    out.push_str(",\"schema_version\":1,\"simulation_only\":true,\"steps\":[");
    for (idx, step) in steps.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"action\":");
        push_json_escaped(&mut out, step.action);
        out.push_str(",\"label\":");
        push_json_escaped(&mut out, step.label);
        out.push_str(",\"target\":");
        push_json_escaped(&mut out, step.target);
        out.push('}');
    }
    out.push_str("]}");
    out
}

/// Build the bound preview for `mode` and compute its canonical `preview_sha256`.
pub fn preview(mode: &str) -> Result<PlanPreview, PlanBindingError> {
    if !QUEUE_MODES.contains(&mode) {
        return Err(PlanBindingError::UnknownFixtureMode);
    }
    let steps: Vec<Step> = FIXTURE_STEPS
        .iter()
        .map(|&(label, action, target)| Step {
            label,
            action,
            target,
        })
        .collect();
    let payload = canonical_plan_json(mode, &steps);
    let preview_sha256 = sha256_hex(payload.as_bytes());
    Ok(PlanPreview {
        schema_version: 1,
        simulation_only: true,
        mode: mode.to_string(),
        steps,
        preview_sha256,
    })
}

/// Return `true` only when `consent` is granted, `mode` is known, and `digest`
/// matches `preview(mode)?.preview_sha256`.
pub fn permits(mode: &str, digest: &str, consent: bool) -> bool {
    if !consent {
        return false;
    }
    match preview(mode) {
        Ok(plan) => plan.preview_sha256 == digest,
        Err(_) => false,
    }
}

/// Offline decision returned by [`validate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Stop,
    Deny,
    Clarify,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Stop => "stop",
            Self::Deny => "deny",
            Self::Clarify => "clarify",
        }
    }
}

impl fmt::Display for Decision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Offline selection decision matching `validator.validate`.
pub fn validate(action: &str, candidates: &[&str], consent: bool) -> Decision {
    if !consent {
        return Decision::Stop;
    }
    if action != "select" {
        return Decision::Deny;
    }
    if candidates.len() != 1 {
        return Decision::Clarify;
    }
    if candidates[0] != "fixture:button" {
        return Decision::Deny;
    }
    Decision::Allow
}

/// State of a [`PendingSelection`] state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionState {
    Waiting,
    Dispatched,
    Cancelled,
    Stop,
    Deny,
    Clarify,
}

impl SelectionState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Dispatched => "dispatched",
            Self::Cancelled => "cancelled",
            Self::Stop => "stop",
            Self::Deny => "deny",
            Self::Clarify => "clarify",
        }
    }

    fn from_non_allow_decision(decision: Decision) -> Self {
        match decision {
            Decision::Stop => Self::Stop,
            Decision::Deny => Self::Deny,
            Decision::Clarify => Self::Clarify,
            Decision::Allow => Self::Waiting,
        }
    }
}

impl fmt::Display for SelectionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

type ClockFn = Rc<RefCell<dyn FnMut() -> u64>>;
type ConsentFn = Rc<RefCell<dyn FnMut() -> bool>>;

struct PendingSelectionInner {
    clock: ClockFn,
    consent: ConsentFn,
    start: u64,
    deadline: u64,
    state: SelectionState,
    events: Vec<(&'static str, &'static str)>,
}

/// Single-threaded fixture simulator matching `validator.PendingSelection`.
///
/// Cloning produces another handle to the same underlying state machine so a
/// synchronous `consent` callback can call [`PendingSelection::cancel`] without
/// causing a `RefCell` borrow conflict.
#[derive(Clone)]
pub struct PendingSelection {
    inner: Rc<RefCell<PendingSelectionInner>>,
}

impl PendingSelection {
    /// Construct a new `PendingSelection`, evaluating `validate` immediately
    /// with the initial `consent()` result.
    pub fn new(
        action: &str,
        candidates: &[&str],
        mut consent: impl FnMut() -> bool + 'static,
        mut clock: impl FnMut() -> u64 + 'static,
        wait: u64,
    ) -> Self {
        let start = clock();
        let deadline = start.saturating_add(wait);
        let initial_consent = consent();
        let decision = validate(action, candidates, initial_consent);
        let state = if decision == Decision::Allow {
            SelectionState::Waiting
        } else {
            SelectionState::from_non_allow_decision(decision)
        };

        Self {
            inner: Rc::new(RefCell::new(PendingSelectionInner {
                clock: Rc::new(RefCell::new(clock)),
                consent: Rc::new(RefCell::new(consent)),
                start,
                deadline,
                state,
                events: Vec::new(),
            })),
        }
    }

    /// Return the current state.
    pub fn state(&self) -> SelectionState {
        self.inner.borrow().state
    }

    /// Return the dispatched events recorded so far.
    pub fn events(&self) -> Vec<(&'static str, &'static str)> {
        self.inner.borrow().events.clone()
    }

    /// Update the wait deadline relative to `start` if still `Waiting`.
    pub fn edit_wait(&self, ticks: u64) {
        let mut inner = self.inner.borrow_mut();
        if inner.state == SelectionState::Waiting {
            inner.deadline = inner.start.saturating_add(ticks);
        }
    }

    /// Cancel the selection if still `Waiting`.
    pub fn cancel(&self) {
        let mut inner = self.inner.borrow_mut();
        if inner.state == SelectionState::Waiting {
            inner.state = SelectionState::Cancelled;
        }
    }

    /// Advance/check the state machine against the clock and consent callback.
    ///
    /// If the consent callback synchronously calls [`Self::cancel`], its
    /// terminal `Cancelled` state is preserved and never overwritten.
    pub fn poll(&self) -> SelectionState {
        let (clock_fn, consent_fn, deadline) = {
            let inner = self.inner.borrow();
            if inner.state != SelectionState::Waiting {
                return inner.state;
            }
            (
                Rc::clone(&inner.clock),
                Rc::clone(&inner.consent),
                inner.deadline,
            )
        };

        let now = (clock_fn.borrow_mut())();
        if now < deadline {
            return self.inner.borrow().state;
        }

        // Invoke consent without holding `self.inner` borrowed so a callback
        // can cancel synchronously.
        let consent_ok = (consent_fn.borrow_mut())();

        let mut inner = self.inner.borrow_mut();
        if inner.state != SelectionState::Waiting {
            return inner.state;
        }
        if !consent_ok {
            inner.state = SelectionState::Stop;
            return inner.state;
        }
        inner.events.push(("select", "fixture:button"));
        inner.state = SelectionState::Dispatched;
        inner.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn sha256_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn preview_continue_matches_python_canonical_json_and_digest() {
        let plan = preview("continue").expect("continue mode must succeed");
        assert_eq!(plan.schema_version, 1);
        assert!(plan.simulation_only);
        assert_eq!(plan.mode, "continue");
        assert_eq!(
            plan.steps,
            vec![
                Step {
                    label: "first",
                    action: "select",
                    target: "fixture:button",
                },
                Step {
                    label: "second",
                    action: "select",
                    target: "fixture:button",
                },
            ]
        );
        assert_eq!(
            plan.preview_sha256,
            "c7ed5010deeb97a1573c44f409e8302d3c508927cce91c0d1ae76510c4c62561"
        );
    }

    #[test]
    fn preview_accepts_all_queue_modes_and_rejects_unknown() {
        for &mode in QUEUE_MODES {
            let plan = preview(mode).expect("known queue mode must succeed");
            assert_eq!(plan.mode, mode);
            assert_eq!(plan.preview_sha256.len(), 64);
            assert!(permits(mode, &plan.preview_sha256, true));
        }
        assert_eq!(
            preview("nonexistent-mode"),
            Err(PlanBindingError::UnknownFixtureMode)
        );
    }

    #[test]
    fn permits_counterexamples_reject_unbound_or_mismatched_approvals() {
        let continue_digest = preview("continue").unwrap().preview_sha256;

        // Valid bound approval succeeds.
        assert!(permits("continue", &continue_digest, true));

        // Counterexample 1: boolean consent alone without digest.
        assert!(!permits("continue", "", true));

        // Counterexample 2: wrong digest (all zeros).
        assert!(!permits("continue", &"0".repeat(64), true));

        // Counterexample 3: wrong mode (continue digest used for confirmed).
        assert!(!permits("confirmed", &continue_digest, true));

        // Counterexample 4: unknown mode.
        assert!(!permits("unknown-mode", &continue_digest, true));

        // Counterexample 5: consent false even with valid mode and digest.
        assert!(!permits("continue", &continue_digest, false));
    }

    #[test]
    fn validate_matches_python_contract_and_counterexamples() {
        assert_eq!(
            validate("select", &["fixture:button"], true),
            Decision::Allow
        );
        // Consent false always stops before checking action/candidates.
        assert_eq!(
            validate("select", &["fixture:button"], false),
            Decision::Stop
        );
        assert_eq!(validate("other", &[], false), Decision::Stop);
        // Non-select action is denied.
        assert_eq!(
            validate("click", &["fixture:button"], true),
            Decision::Deny
        );
        // 0 or >1 candidates triggers clarify.
        assert_eq!(validate("select", &[], true), Decision::Clarify);
        assert_eq!(
            validate("select", &["fixture:button", "fixture:other"], true),
            Decision::Clarify
        );
        // Single non-matching candidate is denied.
        assert_eq!(
            validate("select", &["fixture:other"], true),
            Decision::Deny
        );
    }

    #[test]
    fn pending_selection_dispatches_after_deadline() {
        let now = Rc::new(Cell::new(10u64));
        let now_clock = Rc::clone(&now);
        let sel = PendingSelection::new(
            "select",
            &["fixture:button"],
            || true,
            move || now_clock.get(),
            5,
        );
        assert_eq!(sel.state(), SelectionState::Waiting);
        assert_eq!(sel.poll(), SelectionState::Waiting);
        assert!(sel.events().is_empty());

        now.set(14);
        assert_eq!(sel.poll(), SelectionState::Waiting);

        now.set(15);
        assert_eq!(sel.poll(), SelectionState::Dispatched);
        assert_eq!(sel.events(), vec![("select", "fixture:button")]);
    }

    #[test]
    fn pending_selection_initial_non_allow_and_cancel_and_edit_wait() {
        let sel_stop = PendingSelection::new("select", &["fixture:button"], || false, || 0, 0);
        assert_eq!(sel_stop.state(), SelectionState::Stop);

        let sel_clarify = PendingSelection::new(
            "select",
            &["fixture:button", "fixture:second"],
            || true,
            || 0,
            0,
        );
        assert_eq!(sel_clarify.state(), SelectionState::Clarify);

        let now = Rc::new(Cell::new(0u64));
        let now_clock = Rc::clone(&now);
        let sel = PendingSelection::new(
            "select",
            &["fixture:button"],
            || true,
            move || now_clock.get(),
            5,
        );
        sel.edit_wait(10);
        now.set(5);
        assert_eq!(sel.poll(), SelectionState::Waiting);
        sel.cancel();
        assert_eq!(sel.state(), SelectionState::Cancelled);
        now.set(10);
        assert_eq!(sel.poll(), SelectionState::Cancelled);
        assert!(sel.events().is_empty());
    }

    #[test]
    fn pending_selection_consent_revoked_at_deadline_stops() {
        let now = Rc::new(Cell::new(0u64));
        let now_clock = Rc::clone(&now);
        let consent_flag = Rc::new(Cell::new(true));
        let consent_cb = Rc::clone(&consent_flag);

        let sel = PendingSelection::new(
            "select",
            &["fixture:button"],
            move || consent_cb.get(),
            move || now_clock.get(),
            3,
        );
        assert_eq!(sel.state(), SelectionState::Waiting);

        consent_flag.set(false);
        now.set(3);
        assert_eq!(sel.poll(), SelectionState::Stop);
        assert!(sel.events().is_empty());
    }

    #[test]
    fn pending_selection_synchronous_cancel_during_consent_race() {
        let now = Rc::new(Cell::new(0u64));
        let now_clock = Rc::clone(&now);
        let calls = Rc::new(Cell::new(0u32));
        let calls_cb = Rc::clone(&calls);

        // Use a slot so the consent callback can cancel the PendingSelection on the
        // second invocation (during poll()).
        let handle_slot: Rc<RefCell<Option<PendingSelection>>> = Rc::new(RefCell::new(None));
        let slot_cb = Rc::clone(&handle_slot);

        let sel = PendingSelection::new(
            "select",
            &["fixture:button"],
            move || {
                let n = calls_cb.get() + 1;
                calls_cb.set(n);
                if n == 2 {
                    if let Some(ref s) = *slot_cb.borrow() {
                        s.cancel();
                    }
                }
                true
            },
            move || now_clock.get(),
            2,
        );
        *handle_slot.borrow_mut() = Some(sel.clone());
        assert_eq!(sel.state(), SelectionState::Waiting);

        now.set(2);
        // Even though consent() returned true, it cancelled synchronously before
        // returning, so poll() must preserve Cancelled and emit no events.
        assert_eq!(sel.poll(), SelectionState::Cancelled);
        assert_eq!(sel.state(), SelectionState::Cancelled);
        assert!(sel.events().is_empty());
    }
}
