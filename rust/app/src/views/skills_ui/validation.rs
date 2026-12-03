use crate::views::data::{
    validate_declarative_skill, SkillRecord, SkillValidation, ALLOWED_SKILL_ACTIONS,
};
use crate::views::state::SkillCreatorForm;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Editable text-field control IDs in `skill_creator.rs` that must trigger live revalidation.
pub const EDITABLE_FIELD_IDS: [usize; 10] = [551, 553, 555, 557, 559, 561, 563, 565, 567, 571];

pub fn is_editable_field_id(id: usize) -> bool {
    EDITABLE_FIELD_IDS.contains(&id)
}

/// Content-sensitive fingerprint of a `SkillCreatorForm` (distinguishes same-size edits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DraftFingerprint(u64);

impl DraftFingerprint {
    pub fn from_form(f: &SkillCreatorForm) -> Self {
        let mut h = DefaultHasher::new();
        f.name.hash(&mut h);
        f.version.hash(&mut h);
        f.scope.hash(&mut h);
        f.purpose.hash(&mut h);
        f.parameters.hash(&mut h);
        f.preconditions.hash(&mut h);
        f.target_role.hash(&mut h);
        f.target_name.hash(&mut h);
        f.bounded_wait_ms.hash(&mut h);
        f.action_index.hash(&mut h);
        f.verification.hash(&mut h);
        f.require_confirmation.hash(&mut h);
        f.exclude_passwords.hash(&mut h);
        Self(h.finish())
    }
}

#[derive(Clone, Debug)]
pub struct ValidationSnapshot {
    pub fingerprint: DraftFingerprint,
    pub revision: u64,
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub normalized: SkillRecord,
    pub display_text: String,
}

/// Tracks the latest validated draft snapshot so same-size invalid edits never show stale success.
#[derive(Default, Debug)]
pub struct DraftValidationSession {
    revision: u64,
    last: Option<ValidationSnapshot>,
}

impl DraftValidationSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn evaluate(
        &mut self,
        form: &SkillCreatorForm,
        extra: Option<&str>,
    ) -> &ValidationSnapshot {
        self.revision = self.revision.saturating_add(1);
        let fp = DraftFingerprint::from_form(form);
        let res = validate_form_canonical(form);
        let display_text = format_validation_display(
            res.valid,
            &res.errors,
            &res.warnings,
            &res.normalized,
            extra,
        );
        self.last = Some(ValidationSnapshot {
            fingerprint: fp,
            revision: self.revision,
            valid: res.valid,
            errors: res.errors,
            warnings: res.warnings,
            normalized: res.normalized,
            display_text,
        });
        self.last.as_ref().expect("snapshot just inserted")
    }

    pub fn last(&self) -> Option<&ValidationSnapshot> {
        self.last.as_ref()
    }

    pub fn is_current_for(&self, form: &SkillCreatorForm) -> bool {
        self.last
            .as_ref()
            .is_some_and(|s| s.fingerprint == DraftFingerprint::from_form(form))
    }
}

pub fn parse_list_canonical(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    if trimmed.starts_with('[') {
        if let Ok(serde_json::Value::Array(items)) =
            serde_json::from_str::<serde_json::Value>(trimmed)
        {
            return items
                .into_iter()
                .filter_map(|item| match item {
                    serde_json::Value::Null => None,
                    serde_json::Value::String(s) => {
                        let t = s.trim().to_string();
                        (!t.is_empty()).then_some(t)
                    }
                    other => {
                        let t = other.to_string().trim().to_string();
                        (!t.is_empty()).then_some(t)
                    }
                })
                .collect();
        }
    }
    trimmed
        .split([',', '\n'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn parse_wait_ms_strict(raw: &str) -> Result<i64, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    match trimmed.parse::<f64>() {
        Ok(v) if v.is_finite() => {
            let rounded = v.round();
            if rounded < (i64::MIN as f64) {
                Ok(i64::MIN)
            } else if rounded > (i64::MAX as f64) {
                Ok(i64::MAX)
            } else {
                Ok(rounded as i64)
            }
        }
        _ => Err("boundedWaitMs must be a finite number between 100 and 30000.".into()),
    }
}

pub fn form_to_record_canonical(f: &SkillCreatorForm) -> SkillRecord {
    let wait = parse_wait_ms_strict(&f.bounded_wait_ms).unwrap_or(3000);
    let action = ALLOWED_SKILL_ACTIONS
        .get(f.action_index)
        .copied()
        .unwrap_or("");
    SkillRecord {
        id: "draft-skill".into(),
        name: f.name.clone(),
        version: f.version.clone(),
        scope: f.scope.clone(),
        status: "local_draft".into(),
        purpose: f.purpose.clone(),
        parameters: parse_list_canonical(&f.parameters),
        preconditions: parse_list_canonical(&f.preconditions),
        target_role: f.target_role.clone(),
        target_name: f.target_name.clone(),
        bounded_wait_ms: wait,
        action: action.into(),
        verification: f.verification.clone(),
        require_confirmation: f.require_confirmation,
        exclude_passwords: f.exclude_passwords,
    }
}

pub fn validate_form_canonical(f: &SkillCreatorForm) -> SkillValidation {
    let mut res = validate_declarative_skill(&form_to_record_canonical(f));
    if let Err(msg) = parse_wait_ms_strict(&f.bounded_wait_ms) {
        res.errors.push(msg);
        res.valid = false;
    }
    res
}

pub fn format_validation_display(
    valid: bool,
    errors: &[String],
    warnings: &[String],
    record: &SkillRecord,
    extra: Option<&str>,
) -> String {
    let mut lines = Vec::new();
    lines.push(if valid {
        "Status: VALID declarative skill".into()
    } else {
        "Status: VALIDATION FAILED".into()
    });
    for e in errors {
        lines.push(format!("Error: {}", e));
    }
    for w in warnings {
        lines.push(format!("Warning: {}", w));
    }
    if let Some(msg) = extra {
        lines.push(msg.into());
    }
    let json_text = serde_json::to_string_pretty(&record.to_json_value()).unwrap_or_default();
    lines.push(format!("\nNormalized JSON:\n{}", json_text));
    lines.join("\n")
}
