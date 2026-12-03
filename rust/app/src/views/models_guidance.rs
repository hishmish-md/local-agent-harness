//! Readiness state machine, safe offline recovery guidance, and path redaction.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadinessState {
    NotChecked,
    Checking,
    ModelMissing,
    IdentityMismatch,
    BackendUnavailable,
    Unverified,
    CancelledOrFailed,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeOutcome {
    MissingBytes,
    WrongIdentity,
    BackendUnavailable,
    NoNonDispatchProbe,
    Cancelled,
    Failed,
    LocalBackendProbeVerified,
}

#[derive(Debug, Clone)]
pub struct ReadinessTracker {
    pub state: ReadinessState,
    fingerprint: String,
}

impl Default for ReadinessTracker {
    fn default() -> Self {
        Self { state: ReadinessState::NotChecked, fingerprint: String::new() }
    }
}

impl ReadinessTracker {
    pub fn fingerprint(pin: &str, manifest: &str, mode: &str) -> String {
        format!("{mode}|{}|{}", pin.trim(), manifest.trim())
    }

    pub fn begin_check(&mut self, fp: &str) {
        self.fingerprint = fp.to_owned();
        self.state = ReadinessState::Checking;
    }

    pub fn invalidate_if_changed(&mut self, fp: &str) -> bool {
        if self.fingerprint != fp {
            self.fingerprint = fp.to_owned();
            if self.state != ReadinessState::NotChecked {
                self.state = ReadinessState::NotChecked;
                return true;
            }
        }
        false
    }

    pub fn apply_probe(&mut self, fp: &str, mode: &str, policy_ok: bool, outcome: ProbeOutcome) {
        self.fingerprint = fp.to_owned();
        if mode != "offline" {
            self.state = if mode == "live-blocked" {
                ReadinessState::BackendUnavailable
            } else {
                ReadinessState::Unverified
            };
            return;
        }
        if !policy_ok && matches!(outcome, ProbeOutcome::LocalBackendProbeVerified) {
            self.state = ReadinessState::Unverified;
            return;
        }
        self.state = match outcome {
            ProbeOutcome::MissingBytes => ReadinessState::ModelMissing,
            ProbeOutcome::WrongIdentity => ReadinessState::IdentityMismatch,
            ProbeOutcome::BackendUnavailable => ReadinessState::BackendUnavailable,
            ProbeOutcome::NoNonDispatchProbe => ReadinessState::Unverified,
            ProbeOutcome::Cancelled | ProbeOutcome::Failed => ReadinessState::CancelledOrFailed,
            ProbeOutcome::LocalBackendProbeVerified => ReadinessState::Ready,
        };
    }

    pub fn status_label(&self) -> &'static str {
        match self.state {
            ReadinessState::NotChecked => "Readiness: Not checked. Run Check readiness to inspect local files and backend.",
            ReadinessState::Checking => "Readiness: Checking local model bytes and runtime backend.",
            ReadinessState::ModelMissing => "Readiness: Model missing. Pinned local GGUF file was not found.",
            ReadinessState::IdentityMismatch => "Readiness: Identity mismatch. Local file size or SHA-256 does not match the pinned release.",
            ReadinessState::BackendUnavailable => "Readiness: Backend unavailable. Local runtime libraries or adapter could not be verified.",
            ReadinessState::Unverified => "Readiness: Unverified. Local probe did not confirm an offline backend ready for this selection.",
            ReadinessState::CancelledOrFailed => "Readiness: Check cancelled or failed. Prior readiness cleared.",
            ReadinessState::Ready => "Readiness: Ready (local backend probe passed; no validated generation yet).",
        }
    }

    pub fn guidance(&self) -> &'static str {
        match self.state {
            ReadinessState::NotChecked => "Guidance: Select offline mode and activate Check readiness. Policy shape alone does not mark Ready.",
            ReadinessState::Checking => "Guidance: Wait for the local check to finish, or change selection to reset.",
            ReadinessState::ModelMissing => "Guidance: Place the pinned GGUF file in the local model folder beside the app, then re-run Check readiness.",
            ReadinessState::IdentityMismatch => "Guidance: Replace the local GGUF with the exact pinned build matching the expected SHA-256, then re-check.",
            ReadinessState::BackendUnavailable => "Guidance: Ensure the packaged runtime DLLs and adapter are intact beside the app and offline mode is selected.",
            ReadinessState::Unverified => "Guidance: Offline non-dispatch backend probe is unavailable or mode is non-offline; generation remains unverified.",
            ReadinessState::CancelledOrFailed => "Guidance: Re-run Check readiness after local disk activity settles; no network calls are made.",
            ReadinessState::Ready => "Guidance: Local probe succeeded for this selection. Run generation separately to validate output.",
        }
    }

    pub fn summary_text(&self) -> String {
        format!("{}\n{}", self.status_label(), self.guidance())
    }
}

pub fn probe_local_runtime() -> ProbeOutcome {
    if crate::qat::is_cancelled() { return ProbeOutcome::Cancelled; }
    let Ok(exe) = std::env::current_exe() else { return ProbeOutcome::BackendUnavailable; };
    let Some(root) = exe.parent() else { return ProbeOutcome::BackendUnavailable; };
    let path = std::env::var_os("CREW_GGUF_MODEL")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("model").join("gemma-4-E4B-it-qat-UD-Q2_K_XL.gguf"));
    if !crate::qat::local_disk(&path) { return ProbeOutcome::WrongIdentity; }
    let meta = match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return ProbeOutcome::MissingBytes,
        _ => return ProbeOutcome::Failed,
    };
    if meta.len() != 3_219_532_192 { return ProbeOutcome::WrongIdentity; }
    if !root.join("runtime").join("crew_qat_adapter.dll").is_file() {
        return ProbeOutcome::BackendUnavailable;
    }
    // Adapter currently exports only crew_qat_v2 (generation dispatch), not a non-dispatch probe.
    ProbeOutcome::NoNonDispatchProbe
}

pub fn redact_private_details(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains(":\\") || lower.contains("\\\\") || lower.contains("/users/") || lower.contains("file://") {
        return "[redacted local path]".to_owned();
    }
    "[redacted error detail]".to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_failure_states_and_never_ready_without_probe() {
        let mut t = ReadinessTracker::default();
        let fp = ReadinessTracker::fingerprint("abc", "{}", "offline");
        t.apply_probe(&fp, "offline", true, ProbeOutcome::MissingBytes);
        assert_eq!(t.state, ReadinessState::ModelMissing);
        t.apply_probe(&fp, "offline", true, ProbeOutcome::WrongIdentity);
        assert_eq!(t.state, ReadinessState::IdentityMismatch);
        t.apply_probe(&fp, "offline", true, ProbeOutcome::BackendUnavailable);
        assert_eq!(t.state, ReadinessState::BackendUnavailable);
        t.apply_probe(&fp, "offline", true, ProbeOutcome::NoNonDispatchProbe);
        assert_eq!(t.state, ReadinessState::Unverified);
    }

    #[test]
    fn simulated_live_and_invalid_policy_never_mark_ready() {
        let mut t = ReadinessTracker::default();
        let fp = ReadinessTracker::fingerprint("abc", "{}", "simulated");
        t.apply_probe(&fp, "simulated", true, ProbeOutcome::LocalBackendProbeVerified);
        assert_ne!(t.state, ReadinessState::Ready);
        t.apply_probe(&fp, "live-blocked", true, ProbeOutcome::LocalBackendProbeVerified);
        assert_eq!(t.state, ReadinessState::BackendUnavailable);
        t.apply_probe(&fp, "offline", false, ProbeOutcome::LocalBackendProbeVerified);
        assert_eq!(t.state, ReadinessState::Unverified);
    }

    #[test]
    fn ready_clears_on_input_change_or_cancel_and_separates_generation() {
        let mut t = ReadinessTracker::default();
        let fp1 = ReadinessTracker::fingerprint("pin1", "{}", "offline");
        t.apply_probe(&fp1, "offline", true, ProbeOutcome::LocalBackendProbeVerified);
        assert_eq!(t.state, ReadinessState::Ready);
        assert!(t.status_label().contains("no validated generation yet"));
        let fp2 = ReadinessTracker::fingerprint("pin2", "{}", "offline");
        assert!(t.invalidate_if_changed(&fp2));
        assert_eq!(t.state, ReadinessState::NotChecked);
        t.apply_probe(&fp2, "offline", true, ProbeOutcome::LocalBackendProbeVerified);
        t.apply_probe(&fp2, "offline", true, ProbeOutcome::Cancelled);
        assert_eq!(t.state, ReadinessState::CancelledOrFailed);
    }

    #[test]
    fn path_redaction_canary_blocks_private_paths_and_raw_errors() {
        let canary_win = r"C:\Users\alice\secret\model.gguf";
        let canary_unc = r"\\corp-nas\private\model.gguf";
        assert!(!redact_private_details(canary_win).contains("alice"));
        assert!(!redact_private_details(canary_unc).contains("corp-nas"));
        for outcome in [
            ProbeOutcome::MissingBytes,
            ProbeOutcome::WrongIdentity,
            ProbeOutcome::BackendUnavailable,
            ProbeOutcome::NoNonDispatchProbe,
            ProbeOutcome::Cancelled,
            ProbeOutcome::Failed,
            ProbeOutcome::LocalBackendProbeVerified,
        ] {
            let mut t = ReadinessTracker::default();
            t.apply_probe("fp", "offline", true, outcome);
            let text = t.summary_text();
            assert!(!text.contains(r"C:\") && !text.contains("/Users/"));
        }
    }
}
