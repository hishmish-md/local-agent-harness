//! Owns renderer intent validation and the in-memory fixture flow.
use crate::{flow::Flow, qat};
use pw_lifecycle::native_stop::{AckOutcome, StopAck, StopRequestToken};
use serde_json::{json, Value};

const MAX_ACTION_BYTES: usize = 1024;

enum Action<'a> {
    Generate,
    Approve { generation: usize, digest: &'a str },
    Stop,
    Advance,
}

fn parse_action<'a>(body: &str, value: &'a Value) -> Option<Action<'a>> {
    let fields = value.as_object()?;
    // After JSON parsing, each unquoted ':' is an object member separator. These
    // messages are flat. Counting separators in the original input detects keys
    // collapsed by the parser, including escaped aliases of a key.
    let mut quoted = false;
    let mut escaped = false;
    let mut separators = 0;
    for byte in body.bytes() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b':' if !quoted => separators += 1,
            _ => {}
        }
    }
    if separators != fields.len() {
        return None;
    }
    match (fields.get("action")?.as_str()?, fields.len()) {
        ("generate", 1) => Some(Action::Generate),
        ("approve", 3) => Some(Action::Approve {
            generation: usize::try_from(fields.get("generation")?.as_u64()?).ok()?,
            digest: fields.get("digest")?.as_str()?,
        }),
        ("stop", 1) => Some(Action::Stop),
        ("advance", 1) => Some(Action::Advance),
        _ => None,
    }
}

/// The window owner keeps one instance for the process-wide QAT worker slot.
#[derive(Default)]
pub struct Backend {
    flow: Flow,
    generation: usize,
    cancelling: bool,
    generation_failed: bool,
    closed: bool,
    last_receipt: Option<Value>,
}

impl Backend {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the generation to hand to the worker only when Generate is accepted.
    pub fn on_action(&mut self, body: &str) -> Option<usize> {
        if body.len() > MAX_ACTION_BYTES {
            return None;
        }
        let value = serde_json::from_str(body).ok()?;
        match parse_action(body, &value)? {
            Action::Generate if self.can_generate() => {
                let generation = self.generation.checked_add(1)?;
                if self.flow.begin(generation) {
                    self.generation = generation;
                    self.generation_failed = false;
                    qat::reset_cancel();
                    return Some(generation);
                }
            }
            Action::Approve { generation, digest } if !self.closed => {
                if let Some(binding) = self.flow.preview_binding() {
                    if binding.generation == generation && binding.digest == digest {
                        let binding = binding.clone();
                        if !self.flow.approve(&binding) {
                            self.closed = true;
                        }
                    }
                }
            }
            Action::Stop if self.can_stop() => match self.flow {
                Flow::Generating(_) => {
                    // Keep the worker slot until it reports back. A new Generate must
                    // not reset the process-wide QAT cancellation flag under it.
                    self.cancelling = true;
                    qat::cancel();
                }
                Flow::Preview(_) => {
                    self.flow.discard_preview();
                }
                Flow::Started { .. } => {
                    self.closed = true;
                    self.last_receipt = self.flow.stop();
                }
                _ => {}
            },
            Action::Advance if self.can_advance() => {
                self.closed = true;
                if self.flow.dispatch_next().as_deref() == Some("second") {
                    self.last_receipt = self.flow.take_dispatched_receipt();
                }
            }
            _ => {}
        }
        None
    }

    /// Called by the owner when the worker has exited, including after cancellation.
    pub fn on_result(&mut self, generation: usize, result: Result<String, &str>) {
        if !matches!(self.flow, Flow::Generating(active) if active == generation) {
            return;
        }
        let cancelled = std::mem::take(&mut self.cancelling);
        // Only Flow's exact fixture digest is accepted; no worker text becomes UI state.
        let digest = if cancelled {
            ""
        } else {
            result.as_deref().unwrap_or("")
        };
        self.generation_failed = !self.flow.finish(generation, digest) && !cancelled;
    }

    pub fn view(&self) -> Value {
        let status = if self.closed {
            match self.last_receipt.as_ref() {
                Some(receipt) if receipt["status"] == "stop_requested" => "stop_requested",
                Some(receipt) if receipt["status"] == "stop_confirmed" => "stop_confirmed",
                Some(receipt) if receipt["status"] == "dispatched" => "dispatched",
                _ => "flow_refused",
            }
        } else {
            match &self.flow {
                Flow::Idle if self.generation_failed => "generation_failed",
                Flow::Idle => "idle",
                Flow::Generating(_) if self.cancelling => "cancelling",
                Flow::Generating(_) => "generating",
                Flow::Preview(_) => "preview",
                Flow::Started { .. } => "started",
                Flow::Dispatched => "dispatched",
            }
        };
        let mut view = json!({
            "status": status,
            "canGenerate": self.can_generate(),
            "canApprove": !self.closed && self.flow.preview_binding().is_some(),
            "canStop": self.can_stop(),
            "canAdvance": self.can_advance(),
        });
        if let Some(binding) = self.flow.preview_binding().filter(|_| !self.closed) {
            view["preview"] = json!({"generation": binding.generation, "digest": binding.digest});
        }
        if let Some(receipt) = &self.last_receipt {
            view["lastReceipt"] = receipt.clone();
        }
        view
    }

    pub(crate) fn fixture_stop_token(&self) -> Option<StopRequestToken> {
        self.flow.request_token()
    }

    /// Not a renderer action: only the simulation driver can report a fixture ACK.
    pub(crate) fn confirm_fixture_stop(&mut self, ack: &StopAck) -> bool {
        if let Some(AckOutcome::Confirmed(snapshot)) = self.flow.acknowledge(ack) {
            self.last_receipt = crate::flow::base_receipt(&snapshot);
            self.last_receipt.is_some()
        } else {
            false
        }
    }

    fn can_generate(&self) -> bool {
        !self.closed && matches!(self.flow, Flow::Idle) && self.generation < usize::MAX
    }

    fn can_stop(&self) -> bool {
        !self.closed
            && !self.cancelling
            && matches!(
                self.flow,
                Flow::Generating(_) | Flow::Preview(_) | Flow::Started { .. }
            )
    }

    fn can_advance(&self) -> bool {
        !self.closed && matches!(self.flow, Flow::Started { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::DIGEST;

    const GENERATE: &str = r#"{"action":"generate"}"#;
    const STOP: &str = r#"{"action":"stop"}"#;
    const ADVANCE: &str = r#"{"action":"advance"}"#;

    fn approve(generation: usize, digest: &str) -> String {
        json!({"action":"approve","generation":generation,"digest":digest}).to_string()
    }

    fn request_preview(backend: &mut Backend) -> usize {
        let generation = backend.on_action(GENERATE).unwrap();
        backend.on_result(generation, Ok(DIGEST.into()));
        assert_eq!(
            backend.view()["preview"],
            json!({"generation":generation,"digest":DIGEST})
        );
        generation
    }

    #[test]
    fn refuses_malformed_oversize_and_authority_injection_without_mutating() {
        let mut backend = Backend::new();
        let initial = backend.view();
        let oversized = format!("{GENERATE}{}", " ".repeat(MAX_ACTION_BYTES));
        for body in [
            "[]",
            "{",
            r#"{"action":"generate"}{}"#,
            r#"{"action":"generate", "action":"generate"}"#,
            r#"{"action":"generate", "\u0061ction":"generate"}"#,
            r#"{"action":"generate", "target":"fixture:button"}"#,
            r#"{"action":"advance", "consent":true}"#,
            r#"{"action":"stop", "receipt":{}}"#,
            &oversized,
        ] {
            assert_eq!(backend.on_action(body), None, "{body}");
            assert_eq!(backend.view(), initial, "{body}");
        }
        let generation = request_preview(&mut backend);
        let preview = backend.view();
        let digest = json!(DIGEST);
        for body in [
            format!(
                r#"{{"action":"approve","generation":{generation},"digest":{digest},"mode":"pending"}}"#
            ),
            format!(
                r#"{{"action":"approve","generation":0,"generation":{generation},"digest":{digest}}}"#
            ),
            format!(r#"{{"action":"approve","generation":"{generation}","digest":{digest}}}"#),
            format!(r#"{{"action":"approve","generation":{generation}.0,"digest":{digest}}}"#),
            format!(r#"{{"action":"approve","generation":-1,"digest":{digest}}}"#),
            format!(r#"{{"action":"approve","generation":{generation}}}"#),
            approve(generation, "wrong"),
            approve(generation + 1, DIGEST),
            ADVANCE.to_owned(),
        ] {
            assert_eq!(backend.on_action(&body), None, "{body}");
            assert_eq!(backend.view(), preview, "{body}");
        }
    }

    #[test]
    fn stop_waits_for_matching_worker_and_rejects_stale_results_and_approvals() {
        let mut backend = Backend::new();
        let first = backend.on_action(GENERATE).unwrap();
        assert_eq!(backend.on_action(STOP), None);
        let cancelling = backend.view();
        assert_eq!(cancelling["status"], "cancelling");
        assert_eq!(cancelling["canGenerate"], false);
        assert_eq!(backend.on_action(GENERATE), None);
        backend.on_result(first + 1, Ok(DIGEST.into()));
        assert_eq!(backend.view(), cancelling);
        backend.on_result(first, Ok(DIGEST.into()));
        assert_eq!(backend.view()["status"], "idle");
        assert!(backend.view().get("preview").is_none());
        let second = backend.on_action(GENERATE).unwrap();
        assert!(second > first);
        backend.on_result(first, Ok(DIGEST.into()));
        assert_eq!(backend.view()["status"], "generating");
        backend.on_result(second, Ok(DIGEST.into()));
        backend.on_action(&approve(first, DIGEST));
        assert_eq!(backend.view()["status"], "preview");
        backend.on_action(STOP);
        assert_eq!(backend.view()["status"], "idle");
        backend.on_action(&approve(second, DIGEST));
        backend.on_result(second, Ok(DIGEST.into()));
        assert_eq!(backend.view()["status"], "idle");
    }

    #[test]
    fn failed_result_does_not_expose_text_or_grant_approval() {
        let mut backend = Backend::new();
        for result in [Err("private details"), Ok("not the fixture digest".into())] {
            let generation = backend.on_action(GENERATE).unwrap();
            backend.on_result(generation, result);
            assert_eq!(
                backend.view(),
                json!({
                    "status":"generation_failed", "canGenerate":true, "canApprove":false,
                    "canStop":false, "canAdvance":false,
                })
            );
        }
    }

    #[test]
    fn only_exact_internal_fixture_ack_confirms_stop_without_dispatch() {
        let mut backend = Backend::new();
        let generation = request_preview(&mut backend);
        backend.on_action(&approve(generation, DIGEST));
        backend.on_action(STOP);
        let token = backend.fixture_stop_token().unwrap();
        let pending = backend.view();
        backend.on_action(r#"{"action":"ack"}"#);
        assert!(!backend.confirm_fixture_stop(
            &pw_lifecycle::native_stop::StopAck::new(
                token.run_id.clone(),
                "wrong-request",
                token.contact_epoch.clone(),
            )
            .unwrap()
        ));
        assert_eq!(backend.view(), pending);
        let ack = pw_lifecycle::native_stop::StopAck::new(
            token.run_id,
            token.request_id,
            token.contact_epoch,
        )
        .unwrap();
        assert!(backend.confirm_fixture_stop(&ack));
        assert!(!backend.confirm_fixture_stop(&ack));
        backend.on_action(ADVANCE);
        assert_eq!(backend.view()["lastReceipt"]["status"], "stop_confirmed");
        assert_eq!(
            backend.view()["lastReceipt"]["dispatches"],
            json!(["first"])
        );
        assert!(backend.view()["lastReceipt"]["completed"].is_null());
    }

    #[test]
    fn approve_only_starts_and_stop_prevents_second_dispatch() {
        for stop in [true, false] {
            let mut backend = Backend::new();
            let generation = request_preview(&mut backend);
            backend.on_action(&approve(generation, DIGEST));
            let started = backend.view();
            assert_eq!(started["status"], "started");
            assert_eq!(started["canAdvance"], true);
            assert_eq!(started["canStop"], true);
            assert!(started.get("lastReceipt").is_none());
            backend.on_action(&approve(generation, DIGEST));
            assert_eq!(backend.view(), started);
            backend.on_action(if stop { STOP } else { ADVANCE });
            let terminal = backend.view();
            let status = if stop { "stop_requested" } else { "dispatched" };
            assert_eq!(terminal["status"], status);
            assert_eq!(terminal["lastReceipt"]["status"], status);
            assert_eq!(
                terminal["lastReceipt"]["dispatches"],
                if stop {
                    json!(["first"])
                } else {
                    json!(["first", "second"])
                }
            );
            assert!(terminal["lastReceipt"]["completed"].is_null());
            for flag in ["canGenerate", "canApprove", "canStop", "canAdvance"] {
                assert_eq!(terminal[flag], false);
            }
            for replay in [ADVANCE, STOP, GENERATE, &approve(generation, DIGEST)] {
                assert_eq!(backend.on_action(replay), None);
                assert_eq!(backend.view(), terminal);
            }
        }
    }
}
