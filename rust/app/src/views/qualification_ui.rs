//! Stage 5 Qualification, offline rollback state, and Vision-HOLD contract.

use super::observer_consent::redact_private_inputs;

pub const PREDECESSOR_STAGE4_SHA: &str = "4e83d4a8bb5d93f30d98916ca53d308c3dfad694";
pub const EXPECTED_PRODUCT: &str = "crew-native-b23";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseVerdict {
    AcceptedRelease,
    NotAccepted(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualificationEvidence {
    pub product: String,
    pub candidate_sha: String,
    pub expected_sha: String,
    pub signed_approved: bool,
    pub tampered: bool,
    pub observed_cells: Vec<String>,
    pub untested_cells: Vec<String>,
    pub limitations: Vec<String>,
    pub rollback_target: Option<String>,
}

pub fn evaluate_qualification(ev: &QualificationEvidence) -> ReleaseVerdict {
    if ev.product != EXPECTED_PRODUCT {
        return ReleaseVerdict::NotAccepted("wrong_product");
    }
    if ev.tampered {
        return ReleaseVerdict::NotAccepted("tampered_evidence");
    }
    if !ev.signed_approved {
        return ReleaseVerdict::NotAccepted("unsigned_or_unapproved");
    }
    if ev.candidate_sha.trim().is_empty() || ev.candidate_sha != ev.expected_sha {
        return ReleaseVerdict::NotAccepted("stale_candidate_sha");
    }
    if ev.observed_cells.is_empty() || !ev.untested_cells.is_empty() {
        return ReleaseVerdict::NotAccepted("untested_cells_remaining");
    }
    ReleaseVerdict::AcceptedRelease
}

pub fn vision_hold_status(owner_approved: bool) -> (&'static str, bool) {
    if owner_approved {
        ("Owner-approved scope required before enabling", false)
    } else {
        ("HOLD (no capture or capability enabled)", false)
    }
}

pub fn format_operator_summary(ev: &QualificationEvidence, owner_vision_approved: bool) -> String {
    let verdict = match evaluate_qualification(ev) {
        ReleaseVerdict::AcceptedRelease => "ACCEPTED_RELEASE".to_string(),
        ReleaseVerdict::NotAccepted(reason) => format!("NOT_ACCEPTED:{reason}"),
    };
    let (vision_label, vision_enabled) = vision_hold_status(owner_vision_approved);
    let rollback = ev.rollback_target.as_deref().unwrap_or("none_pinned");
    let limits = if ev.limitations.is_empty() {
        "none".to_string()
    } else {
        redact_private_inputs(&ev.limitations.join("; "))
    };
    format!(
        "product={} candidate={} verdict={} observed={} untested={} rollback={} offline_only=true vision={} vision_capture_enabled={} limitations={}",
        redact_private_inputs(&ev.product),
        redact_private_inputs(&ev.candidate_sha),
        verdict,
        ev.observed_cells.len(),
        ev.untested_cells.len(),
        redact_private_inputs(rollback),
        vision_label,
        vision_enabled,
        limits
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_ev() -> QualificationEvidence {
        QualificationEvidence {
            product: EXPECTED_PRODUCT.into(),
            candidate_sha: PREDECESSOR_STAGE4_SHA.into(),
            expected_sha: PREDECESSOR_STAGE4_SHA.into(),
            signed_approved: true,
            tampered: false,
            observed_cells: vec!["compact@144dpi".into(), "normal@144dpi".into()],
            untested_cells: vec![],
            limitations: vec!["offline_operator_flow_only".into()],
            rollback_target: Some("a9cbd6d3d64c3ea2abc701d7623283efad69ac0e".into()),
        }
    }

    #[test]
    fn valid_pinned_evidence_accepts_and_surfaces_offline_summary() {
        let ev = base_ev();
        assert_eq!(evaluate_qualification(&ev), ReleaseVerdict::AcceptedRelease);
        let s = format_operator_summary(&ev, false);
        assert!(s.contains("verdict=ACCEPTED_RELEASE"));
        assert!(s.contains("offline_only=true"));
        assert!(s.contains("vision_capture_enabled=false"));
        assert!(s.contains("HOLD"));
    }

    #[test]
    fn stale_tampered_unsigned_wrong_product_and_untested_never_accept() {
        let mut stale = base_ev();
        stale.candidate_sha = "0000000000000000000000000000000000000000".into();
        assert_eq!(evaluate_qualification(&stale), ReleaseVerdict::NotAccepted("stale_candidate_sha"));

        let mut tamp = base_ev();
        tamp.tampered = true;
        assert_eq!(evaluate_qualification(&tamp), ReleaseVerdict::NotAccepted("tampered_evidence"));

        let mut unsig = base_ev();
        unsig.signed_approved = false;
        assert_eq!(evaluate_qualification(&unsig), ReleaseVerdict::NotAccepted("unsigned_or_unapproved"));

        let mut wrong = base_ev();
        wrong.product = "other-app".into();
        assert_eq!(evaluate_qualification(&wrong), ReleaseVerdict::NotAccepted("wrong_product"));

        let mut untest = base_ev();
        untest.untested_cells = vec!["compact@96dpi".into()];
        assert_eq!(evaluate_qualification(&untest), ReleaseVerdict::NotAccepted("untested_cells_remaining"));
    }

    #[test]
    fn vision_hold_and_path_redaction_enforced() {
        let (label, enabled) = vision_hold_status(false);
        assert!(!enabled && label.contains("HOLD"));
        let mut ev = base_ev();
        ev.limitations = vec!["private C:\\Users\\alice\\secret.txt".into()];
        let s = format_operator_summary(&ev, false);
        assert!(!s.contains("C:\\Users\\alice") && s.contains("[REDACTED]"));
    }
}
