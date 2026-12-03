//! Deterministic, std-only declarative skills registry, validation, filtering,
//! and bounded enable/disable model matching the `crew_workspace` workbench
//! skills fixture semantics.

use std::collections::BTreeMap;
use std::fmt;

/// Minimum allowed bounded wait duration in milliseconds.
pub const MIN_BOUNDED_WAIT_MS: u32 = 100;
/// Maximum allowed bounded wait duration in milliseconds.
pub const MAX_BOUNDED_WAIT_MS: u32 = 30_000;
/// Default bounded wait duration in milliseconds.
pub const DEFAULT_BOUNDED_WAIT_MS: u32 = 3_000;

/// Maximum length for a skill identifier.
pub const MAX_ID_LEN: usize = 64;
/// Maximum length for a skill name.
pub const MAX_NAME_LEN: usize = 96;
/// Maximum length for a semantic version string.
pub const MAX_VERSION_LEN: usize = 32;
/// Maximum length for a skill scope identifier.
pub const MAX_SCOPE_LEN: usize = 64;
/// Maximum length for purpose or verification descriptions.
pub const MAX_TEXT_LEN: usize = 512;
/// Maximum length for target role or target name.
pub const MAX_TARGET_LEN: usize = 128;
/// Maximum number of items in `parameters` or `preconditions`.
pub const MAX_LIST_ITEMS: usize = 16;
/// Maximum length of a single parameter or precondition item.
pub const MAX_LIST_ITEM_LEN: usize = 128;
/// Default upper bound on simultaneously enabled skills in a registry.
pub const DEFAULT_MAX_ENABLED_SKILLS: usize = 16;

/// Allowlisted declarative skill scopes matching the offline workbench fixtures.
pub const ALLOWED_SKILL_SCOPES: &[&str] = &[
    "local-browser-fixture",
    "workspace",
    "local-app-fixture",
];

/// Forbidden script, shell, or network markers (matched case-insensitively).
pub const FORBIDDEN_SKILL_MARKERS: &[&str] = &[
    "<script",
    "javascript:",
    "eval(",
    "powershell",
    "cmd.exe",
    "bash ",
    "http://",
    "https://",
    "fetch(",
];

/// Allowlisted declarative UI actions from `workbench_data.js`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SkillAction {
    FocusField,
    FillText,
    SelectOption,
    ClickTarget,
    WaitReady,
    ReadBack,
}

impl SkillAction {
    /// Returns the canonical snake_case wire name used in the workbench fixture.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FocusField => "focus_field",
            Self::FillText => "fill_text",
            Self::SelectOption => "select_option",
            Self::ClickTarget => "click_target",
            Self::WaitReady => "wait_ready",
            Self::ReadBack => "read_back",
        }
    }

    /// Parses an allowlisted declarative action string.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "focus_field" => Some(Self::FocusField),
            "fill_text" => Some(Self::FillText),
            "select_option" => Some(Self::SelectOption),
            "click_target" => Some(Self::ClickTarget),
            "wait_ready" => Some(Self::WaitReady),
            "read_back" => Some(Self::ReadBack),
            _ => None,
        }
    }
}

impl fmt::Display for SkillAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Lifecycle status of a skill in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillStatus {
    /// Read-only built-in sample fixture (`demo_sample`).
    DemoSample,
    /// Unapproved local draft (`local_draft`).
    LocalDraft,
}

impl SkillStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DemoSample => "demo_sample",
            Self::LocalDraft => "local_draft",
        }
    }
}

/// Offline and read-only capability flags for a declarative skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillCapabilities {
    /// Whether the skill is strictly read-only / non-destructive fixture metadata.
    pub read_only: bool,
    /// Must remain `true`; live network access is forbidden.
    pub offline_only: bool,
    /// Recommended `true` for consequential actions; `false` emits a warning.
    pub require_confirmation: bool,
    /// Must remain `true`; password/secret fields are excluded.
    pub exclude_passwords: bool,
    /// Must remain `false`; network calls are forbidden.
    pub allow_network: bool,
    /// Must remain `false`; shell execution is forbidden.
    pub allow_shell: bool,
    /// Must remain `false`; host OS actions are forbidden.
    pub allow_host_actions: bool,
}

impl Default for SkillCapabilities {
    fn default() -> Self {
        Self {
            read_only: true,
            offline_only: true,
            require_confirmation: true,
            exclude_passwords: true,
            allow_network: false,
            allow_shell: false,
            allow_host_actions: false,
        }
    }
}

/// Input specification for validating and registering a declarative skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillSpec {
    pub id: String,
    pub name: String,
    pub version: String,
    pub scope: String,
    pub status: SkillStatus,
    pub purpose: String,
    pub parameters: Vec<String>,
    pub preconditions: Vec<String>,
    pub target_role: String,
    pub target_name: String,
    pub bounded_wait_ms: u32,
    pub action: String,
    pub verification: String,
    pub capabilities: SkillCapabilities,
}

/// A validated, normalized skill entry stored in the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub scope: String,
    pub status: SkillStatus,
    pub purpose: String,
    pub parameters: Vec<String>,
    pub preconditions: Vec<String>,
    pub target_role: String,
    pub target_name: String,
    pub bounded_wait_ms: u32,
    pub action: SkillAction,
    pub verification: String,
    pub capabilities: SkillCapabilities,
    pub enabled: bool,
}

/// Validation outcome matching the workbench dry-run validator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub normalized: Option<SkillEntry>,
}

/// Filter criteria for querying registered skills.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillFilter {
    /// Case-insensitive substring query matched across name, scope, purpose, action, and target_name.
    pub query: Option<String>,
    pub scope: Option<String>,
    pub status: Option<SkillStatus>,
    pub action: Option<SkillAction>,
    pub enabled: Option<bool>,
    pub read_only: Option<bool>,
}

/// Errors returned by `SkillRegistry` operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    DuplicateId(String),
    UnknownSkill(String),
    ValidationFailed(Vec<String>),
    EnabledLimitReached { max: usize },
    ReadOnlySample(String),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateId(id) => write!(f, "duplicate skill id: {id}"),
            Self::UnknownSkill(id) => write!(f, "unknown skill id: {id}"),
            Self::ValidationFailed(errs) => write!(f, "skill validation failed: {}", errs.join("; ")),
            Self::EnabledLimitReached { max } => {
                write!(f, "cannot enable skill: bounded limit of {max} enabled skills reached")
            }
            Self::ReadOnlySample(id) => write!(f, "cannot remove read-only demo sample skill: {id}"),
        }
    }
}

impl std::error::Error for RegistryError {}

/// Clamps a wait duration into the allowed `100..=30_000` ms range.
pub fn clamp_wait_ms(raw_ms: u32) -> u32 {
    raw_ms.clamp(MIN_BOUNDED_WAIT_MS, MAX_BOUNDED_WAIT_MS)
}

fn is_valid_skill_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn check_text_field(
    label: &str,
    value: &str,
    required: bool,
    max_len: usize,
    errors: &mut Vec<String>,
) -> String {
    let trimmed = value.trim();
    if required && trimmed.is_empty() {
        errors.push(format!("{label} is required."));
    } else if trimmed.len() > max_len {
        errors.push(format!(
            "{label} exceeds maximum length of {max_len} bytes (got {}).",
            trimmed.len()
        ));
    }
    trimmed.to_string()
}

fn check_list_field(
    label: &str,
    items: &[String],
    errors: &mut Vec<String>,
) -> Vec<String> {
    if items.len() > MAX_LIST_ITEMS {
        errors.push(format!(
            "{label} exceeds maximum item count of {MAX_LIST_ITEMS} (got {}).",
            items.len()
        ));
    }
    let mut out = Vec::with_capacity(items.len().min(MAX_LIST_ITEMS));
    for item in items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            errors.push(format!("{label} contains an empty item."));
            continue;
        }
        if trimmed.len() > MAX_LIST_ITEM_LEN {
            errors.push(format!(
                "{label} item exceeds maximum length of {MAX_LIST_ITEM_LEN} bytes."
            ));
            continue;
        }
        out.push(trimmed.to_string());
    }
    out
}

fn check_forbidden_markers(spec: &SkillSpec, errors: &mut Vec<String>) {
    let mut haystacks = Vec::with_capacity(9 + spec.parameters.len() + spec.preconditions.len());
    haystacks.push(spec.id.as_str());
    haystacks.push(spec.name.as_str());
    haystacks.push(spec.version.as_str());
    haystacks.push(spec.scope.as_str());
    haystacks.push(spec.purpose.as_str());
    haystacks.push(spec.target_role.as_str());
    haystacks.push(spec.target_name.as_str());
    haystacks.push(spec.action.as_str());
    haystacks.push(spec.verification.as_str());
    for p in &spec.parameters {
        haystacks.push(p.as_str());
    }
    for c in &spec.preconditions {
        haystacks.push(c.as_str());
    }

    let combined_lower = haystacks.join("\n").to_ascii_lowercase();
    for marker in FORBIDDEN_SKILL_MARKERS {
        if combined_lower.contains(marker) {
            errors.push(format!(
                "Executable script, shell, or network marker \"{marker}\" is forbidden in declarative skills."
            ));
        }
    }
}

/// Validates a declarative skill specification against strict offline, allowlist,
/// and bounded-field rules.
pub fn validate_declarative_skill(spec: &SkillSpec) -> ValidationReport {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    let id = spec.id.trim().to_string();
    if id.is_empty() {
        errors.push("Skill id is required.".to_string());
    } else if id.len() > MAX_ID_LEN {
        errors.push(format!(
            "Skill id exceeds maximum length of {MAX_ID_LEN} bytes (got {}).",
            id.len()
        ));
    } else if !is_valid_skill_id(&id) {
        errors.push(
            "Skill id must contain only ASCII alphanumeric characters, '-' or '_'.".to_string(),
        );
    }

    let name = check_text_field("Skill name", &spec.name, true, MAX_NAME_LEN, &mut errors);
    let version = check_text_field("Skill version", &spec.version, true, MAX_VERSION_LEN, &mut errors);
    let scope = check_text_field("Skill scope", &spec.scope, true, MAX_SCOPE_LEN, &mut errors);
    if !scope.is_empty() && !ALLOWED_SKILL_SCOPES.contains(&scope.as_str()) {
        errors.push(format!(
            "Skill scope \"{scope}\" is not in the allowlisted set: {}.",
            ALLOWED_SKILL_SCOPES.join(", ")
        ));
    }

    let purpose = check_text_field("Skill purpose", &spec.purpose, false, MAX_TEXT_LEN, &mut errors);
    let target_role = check_text_field("targetRole", &spec.target_role, true, MAX_TARGET_LEN, &mut errors);
    let target_name = check_text_field("targetName", &spec.target_name, true, MAX_TARGET_LEN, &mut errors);
    let verification = check_text_field("Verification", &spec.verification, true, MAX_TEXT_LEN, &mut errors);

    let parameters = check_list_field("parameters", &spec.parameters, &mut errors);
    let preconditions = check_list_field("preconditions", &spec.preconditions, &mut errors);

    let parsed_action = SkillAction::parse(&spec.action);
    if parsed_action.is_none() {
        let shown = if spec.action.trim().is_empty() {
            "(empty)"
        } else {
            spec.action.trim()
        };
        errors.push(format!(
            "Action \"{shown}\" is not in the allowlisted declarative set: focus_field, fill_text, select_option, click_target, wait_ready, read_back."
        ));
    }

    if !spec.capabilities.offline_only {
        errors.push("offline_only must be true; online skills are forbidden.".to_string());
    }
    if !spec.capabilities.exclude_passwords {
        errors.push("excludePasswords must be true; password fields cannot be recorded or replayed.".to_string());
    }
    if spec.capabilities.allow_network {
        errors.push("allow_network capability flag is forbidden.".to_string());
    }
    if spec.capabilities.allow_shell {
        errors.push("allow_shell capability flag is forbidden.".to_string());
    }
    if spec.capabilities.allow_host_actions {
        errors.push("allow_host_actions capability flag is forbidden.".to_string());
    }
    if !spec.capabilities.require_confirmation {
        warnings.push(
            "requireConfirmation is recommended to stay true for consequential actions.".to_string(),
        );
    }

    let clamped_wait = clamp_wait_ms(spec.bounded_wait_ms);
    if spec.bounded_wait_ms < MIN_BOUNDED_WAIT_MS || spec.bounded_wait_ms > MAX_BOUNDED_WAIT_MS {
        errors.push(format!(
            "boundedWaitMs ({}) must be within {MIN_BOUNDED_WAIT_MS}..={MAX_BOUNDED_WAIT_MS} ms (clamped to {clamped_wait}).",
            spec.bounded_wait_ms
        ));
    }

    check_forbidden_markers(spec, &mut errors);

    let normalized = if errors.is_empty() {
        parsed_action.map(|action| SkillEntry {
            id,
            name,
            version,
            scope,
            status: spec.status,
            purpose,
            parameters,
            preconditions,
            target_role,
            target_name,
            bounded_wait_ms: clamped_wait,
            action,
            verification,
            capabilities: spec.capabilities,
            enabled: false,
        })
    } else {
        None
    };

    ValidationReport {
        valid: errors.is_empty(),
        errors,
        warnings,
        normalized,
    }
}

/// Returns the 3 deterministic read-only sample skills from `workbench_data.js`.
pub fn sample_skills() -> Vec<SkillSpec> {
    vec![
        SkillSpec {
            id: "skill-sample-invoice-ref".to_string(),
            name: "Fill Approved Reference Field".to_string(),
            version: "1.0.0".to_string(),
            scope: "local-browser-fixture".to_string(),
            status: SkillStatus::DemoSample,
            purpose: "Declaratively enter a synthetic reference code into the approved target input without touching sibling controls.".to_string(),
            parameters: vec!["reference_code".to_string()],
            preconditions: vec![
                "Explicit session consent granted".to_string(),
                "Local fixture page loaded".to_string(),
                "Approved target count == 1".to_string(),
            ],
            target_role: "textbox".to_string(),
            target_name: "Approved Reference Input".to_string(),
            bounded_wait_ms: 3000,
            action: "fill_text".to_string(),
            verification: "Read back Approved Reference Input value equals reference_code and sibling control remains unchanged.".to_string(),
            capabilities: SkillCapabilities::default(),
        },
        SkillSpec {
            id: "skill-sample-status-select".to_string(),
            name: "Select Offline Review Status".to_string(),
            version: "1.0.0".to_string(),
            scope: "local-browser-fixture".to_string(),
            status: SkillStatus::DemoSample,
            purpose: "Choose a review status option in an isolated local form and confirm selection via accessibility read-back.".to_string(),
            parameters: vec!["status_option".to_string()],
            preconditions: vec![
                "Explicit session consent granted".to_string(),
                "Status combobox visible and enabled".to_string(),
            ],
            target_role: "combobox".to_string(),
            target_name: "Review Status".to_string(),
            bounded_wait_ms: 2500,
            action: "select_option".to_string(),
            verification: "Read back Review Status selected value matches status_option.".to_string(),
            capabilities: SkillCapabilities::default(),
        },
        SkillSpec {
            id: "skill-sample-submit-confirm".to_string(),
            name: "Confirm & Submit Local Draft".to_string(),
            version: "1.0.0".to_string(),
            scope: "local-browser-fixture".to_string(),
            status: SkillStatus::DemoSample,
            purpose: "Wait for draft readiness, request explicit user confirmation, and trigger the local submit button.".to_string(),
            parameters: vec![],
            preconditions: vec![
                "All required fields verified".to_string(),
                "Explicit user confirmation obtained".to_string(),
            ],
            target_role: "button".to_string(),
            target_name: "Submit Local Draft".to_string(),
            bounded_wait_ms: 5000,
            action: "click_target".to_string(),
            verification: "Read back confirmation banner text indicating local draft saved.".to_string(),
            capabilities: SkillCapabilities::default(),
        },
    ]
}

/// Deterministic, order-preserving skill catalog with validation and bounded
/// enable/disable state.
#[derive(Debug, Clone)]
pub struct SkillRegistry {
    entries: Vec<SkillEntry>,
    index_by_id: BTreeMap<String, usize>,
    max_enabled: usize,
}

impl Default for SkillRegistry {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_ENABLED_SKILLS)
    }
}

impl SkillRegistry {
    /// Creates an empty registry with the given upper bound on enabled skills.
    pub fn new(max_enabled: usize) -> Self {
        Self {
            entries: Vec::new(),
            index_by_id: BTreeMap::new(),
            max_enabled,
        }
    }

    /// Creates a registry pre-populated with the 3 workbench sample skills.
    pub fn with_samples() -> Result<Self, RegistryError> {
        let mut registry = Self::default();
        for spec in sample_skills() {
            registry.register(spec)?;
        }
        Ok(registry)
    }

    /// Returns the total number of registered skills.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the registry has no skills.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the maximum number of simultaneously enabled skills.
    pub fn max_enabled(&self) -> usize {
        self.max_enabled
    }

    /// Returns the current number of enabled skills.
    pub fn enabled_count(&self) -> usize {
        self.entries.iter().filter(|e| e.enabled).count()
    }

    /// Validates and registers a new skill, rejecting duplicates and invalid specs.
    pub fn register(&mut self, spec: SkillSpec) -> Result<&SkillEntry, RegistryError> {
        let report = validate_declarative_skill(&spec);
        let entry = match report.normalized {
            Some(entry) if report.valid => entry,
            _ => return Err(RegistryError::ValidationFailed(report.errors)),
        };

        if self.index_by_id.contains_key(&entry.id) {
            return Err(RegistryError::DuplicateId(entry.id));
        }

        let idx = self.entries.len();
        let id = entry.id.clone();
        self.entries.push(entry);
        self.index_by_id.insert(id, idx);
        Ok(&self.entries[idx])
    }

    /// Looks up a registered skill by exact ID.
    pub fn get(&self, id: &str) -> Option<&SkillEntry> {
        self.index_by_id.get(id).map(|&idx| &self.entries[idx])
    }

    /// Returns all registered skills in deterministic insertion order.
    pub fn list(&self) -> &[SkillEntry] {
        &self.entries
    }

    /// Filters registered skills deterministically using `SkillFilter`.
    pub fn filter(&self, filter: &SkillFilter) -> Vec<&SkillEntry> {
        let query_lower = filter
            .query
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(str::to_ascii_lowercase);

        self.entries
            .iter()
            .filter(|entry| {
                if let Some(ref scope) = filter.scope {
                    if &entry.scope != scope {
                        return false;
                    }
                }
                if let Some(status) = filter.status {
                    if entry.status != status {
                        return false;
                    }
                }
                if let Some(action) = filter.action {
                    if entry.action != action {
                        return false;
                    }
                }
                if let Some(enabled) = filter.enabled {
                    if entry.enabled != enabled {
                        return false;
                    }
                }
                if let Some(read_only) = filter.read_only {
                    if entry.capabilities.read_only != read_only {
                        return false;
                    }
                }
                if let Some(ref q) = query_lower {
                    let hay = format!(
                        "{} {} {} {} {}",
                        entry.name,
                        entry.scope,
                        entry.purpose,
                        entry.action.as_str(),
                        entry.target_name
                    )
                    .to_ascii_lowercase();
                    if !hay.contains(q.as_str()) {
                        return false;
                    }
                }
                true
            })
            .collect()
    }

    /// Enables a registered skill, enforcing `max_enabled`.
    pub fn enable(&mut self, id: &str) -> Result<bool, RegistryError> {
        let idx = *self
            .index_by_id
            .get(id)
            .ok_or_else(|| RegistryError::UnknownSkill(id.to_string()))?;

        if !self.entries[idx].enabled {
            if self.enabled_count() >= self.max_enabled {
                return Err(RegistryError::EnabledLimitReached {
                    max: self.max_enabled,
                });
            }
            self.entries[idx].enabled = true;
        }
        Ok(true)
    }

    /// Disables a registered skill.
    pub fn disable(&mut self, id: &str) -> Result<bool, RegistryError> {
        let idx = *self
            .index_by_id
            .get(id)
            .ok_or_else(|| RegistryError::UnknownSkill(id.to_string()))?;
        self.entries[idx].enabled = false;
        Ok(false)
    }

    /// Toggles a registered skill's enabled state, returning the new state.
    pub fn toggle(&mut self, id: &str) -> Result<bool, RegistryError> {
        let idx = *self
            .index_by_id
            .get(id)
            .ok_or_else(|| RegistryError::UnknownSkill(id.to_string()))?;

        if self.entries[idx].enabled {
            self.entries[idx].enabled = false;
            Ok(false)
        } else {
            if self.enabled_count() >= self.max_enabled {
                return Err(RegistryError::EnabledLimitReached {
                    max: self.max_enabled,
                });
            }
            self.entries[idx].enabled = true;
            Ok(true)
        }
    }

    /// Removes a `LocalDraft` skill; rejects removing read-only `DemoSample` skills.
    pub fn remove_draft(&mut self, id: &str) -> Result<SkillEntry, RegistryError> {
        let idx = *self
            .index_by_id
            .get(id)
            .ok_or_else(|| RegistryError::UnknownSkill(id.to_string()))?;

        if self.entries[idx].status == SkillStatus::DemoSample {
            return Err(RegistryError::ReadOnlySample(id.to_string()));
        }

        let removed = self.entries.remove(idx);
        self.index_by_id.clear();
        for (new_idx, entry) in self.entries.iter().enumerate() {
            self.index_by_id.insert(entry.id.clone(), new_idx);
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_draft(id: &str) -> SkillSpec {
        SkillSpec {
            id: id.to_string(),
            name: "Local Draft Focus".to_string(),
            version: "0.1.0".to_string(),
            scope: "workspace".to_string(),
            status: SkillStatus::LocalDraft,
            purpose: "Focuses a local workspace input field.".to_string(),
            parameters: vec!["field_label".to_string()],
            preconditions: vec!["Workspace view active".to_string()],
            target_role: "textbox".to_string(),
            target_name: "Filter Input".to_string(),
            bounded_wait_ms: 500,
            action: "focus_field".to_string(),
            verification: "Read back active element matches Filter Input.".to_string(),
            capabilities: SkillCapabilities::default(),
        }
    }

    #[test]
    fn sample_registry_loads_three_deterministic_samples() {
        let reg = SkillRegistry::with_samples().expect("sample skills should register");
        assert_eq!(reg.len(), 3);
        assert_eq!(reg.enabled_count(), 0);

        let ids: Vec<&str> = reg.list().iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "skill-sample-invoice-ref",
                "skill-sample-status-select",
                "skill-sample-submit-confirm",
            ]
        );
        assert_eq!(
            reg.get("skill-sample-invoice-ref").unwrap().action,
            SkillAction::FillText
        );
    }

    #[test]
    fn filter_matches_query_scope_action_and_enabled_state() {
        let mut reg = SkillRegistry::with_samples().unwrap();
        reg.register(valid_draft("draft-focus-1")).unwrap();
        reg.enable("skill-sample-status-select").unwrap();

        let q_res = reg.filter(&SkillFilter {
            query: Some("COMBOBOX".to_string()),
            ..Default::default()
        });
        assert!(q_res.is_empty(), "target_role is not in query haystack");

        let q_status = reg.filter(&SkillFilter {
            query: Some("  review status ".to_string()),
            ..Default::default()
        });
        assert_eq!(q_status.len(), 1);
        assert_eq!(q_status[0].id, "skill-sample-status-select");

        let by_scope = reg.filter(&SkillFilter {
            scope: Some("workspace".to_string()),
            ..Default::default()
        });
        assert_eq!(by_scope.len(), 1);
        assert_eq!(by_scope[0].id, "draft-focus-1");

        let by_enabled = reg.filter(&SkillFilter {
            enabled: Some(true),
            ..Default::default()
        });
        assert_eq!(by_enabled.len(), 1);
        assert_eq!(by_enabled[0].id, "skill-sample-status-select");
    }

    #[test]
    fn bounded_enable_disable_toggle_and_draft_removal() {
        let mut reg = SkillRegistry::new(2);
        reg.register(valid_draft("draft-1")).unwrap();
        reg.register(valid_draft("draft-2")).unwrap();
        reg.register(valid_draft("draft-3")).unwrap();

        assert_eq!(reg.toggle("draft-1").unwrap(), true);
        assert_eq!(reg.enable("draft-2").unwrap(), true);
        assert_eq!(reg.enabled_count(), 2);

        // Counterexample: enabling beyond max_enabled fails.
        assert_eq!(
            reg.enable("draft-3"),
            Err(RegistryError::EnabledLimitReached { max: 2 })
        );
        assert_eq!(
            reg.toggle("draft-3"),
            Err(RegistryError::EnabledLimitReached { max: 2 })
        );

        assert_eq!(reg.toggle("draft-1").unwrap(), false);
        assert_eq!(reg.enable("draft-3").unwrap(), true);
        assert_eq!(reg.disable("draft-2").unwrap(), false);
        assert_eq!(reg.enabled_count(), 1);

        let removed = reg.remove_draft("draft-2").unwrap();
        assert_eq!(removed.id, "draft-2");
        assert!(reg.get("draft-2").is_none());
        assert_eq!(reg.len(), 2);
    }

    #[test]
    fn duplicate_skill_id_is_rejected() {
        let mut reg = SkillRegistry::with_samples().unwrap();
        let dup = valid_draft("skill-sample-invoice-ref");
        assert_eq!(
            reg.register(dup),
            Err(RegistryError::DuplicateId(
                "skill-sample-invoice-ref".to_string()
            ))
        );
    }

    #[test]
    fn unknown_skill_toggle_enable_disable_and_remove_fail() {
        let mut reg = SkillRegistry::with_samples().unwrap();
        assert_eq!(
            reg.toggle("non-existent"),
            Err(RegistryError::UnknownSkill("non-existent".to_string()))
        );
        assert_eq!(
            reg.enable("non-existent"),
            Err(RegistryError::UnknownSkill("non-existent".to_string()))
        );
        assert_eq!(
            reg.disable("non-existent"),
            Err(RegistryError::UnknownSkill("non-existent".to_string()))
        );
        assert_eq!(
            reg.remove_draft("non-existent"),
            Err(RegistryError::UnknownSkill("non-existent".to_string()))
        );
    }

    #[test]
    fn read_only_demo_sample_cannot_be_removed() {
        let mut reg = SkillRegistry::with_samples().unwrap();
        assert_eq!(
            reg.remove_draft("skill-sample-invoice-ref"),
            Err(RegistryError::ReadOnlySample(
                "skill-sample-invoice-ref".to_string()
            ))
        );
    }

    #[test]
    fn forbidden_capability_flags_are_rejected() {
        let mut reg = SkillRegistry::default();

        let mut net_spec = valid_draft("bad-net");
        net_spec.capabilities.allow_network = true;
        assert!(matches!(
            reg.register(net_spec),
            Err(RegistryError::ValidationFailed(_))
        ));

        let mut shell_spec = valid_draft("bad-shell");
        shell_spec.capabilities.allow_shell = true;
        assert!(matches!(
            reg.register(shell_spec),
            Err(RegistryError::ValidationFailed(_))
        ));

        let mut host_spec = valid_draft("bad-host");
        host_spec.capabilities.allow_host_actions = true;
        assert!(matches!(
            reg.register(host_spec),
            Err(RegistryError::ValidationFailed(_))
        ));

        let mut online_spec = valid_draft("bad-online");
        online_spec.capabilities.offline_only = false;
        assert!(matches!(
            reg.register(online_spec),
            Err(RegistryError::ValidationFailed(_))
        ));

        let mut pw_spec = valid_draft("bad-pw");
        pw_spec.capabilities.exclude_passwords = false;
        assert!(matches!(
            reg.register(pw_spec),
            Err(RegistryError::ValidationFailed(_))
        ));
    }

    #[test]
    fn require_confirmation_false_produces_warning_but_stays_valid() {
        let mut spec = valid_draft("warn-confirm");
        spec.capabilities.require_confirmation = false;
        let report = validate_declarative_skill(&spec);
        assert!(report.valid);
        assert_eq!(report.warnings.len(), 1);
    }

    #[test]
    fn forbidden_markers_and_unlisted_action_or_scope_are_rejected() {
        let mut script_spec = valid_draft("bad-script");
        script_spec.purpose = "Run <SCRIPT>alert(1)</script>".to_string();
        assert!(!validate_declarative_skill(&script_spec).valid);

        let mut url_spec = valid_draft("bad-url");
        url_spec.verification = "Check HTTPS://example.com".to_string();
        assert!(!validate_declarative_skill(&url_spec).valid);

        let mut ps_spec = valid_draft("bad-ps");
        ps_spec.preconditions.push("Invoke PowerShell".to_string());
        assert!(!validate_declarative_skill(&ps_spec).valid);

        let mut bad_action = valid_draft("bad-action");
        bad_action.action = "run_shell".to_string();
        assert!(!validate_declarative_skill(&bad_action).valid);

        let mut bad_scope = valid_draft("bad-scope");
        bad_scope.scope = "global-os".to_string();
        assert!(!validate_declarative_skill(&bad_scope).valid);
    }

    #[test]
    fn empty_and_oversized_fields_and_out_of_bounds_wait_are_rejected() {
        let mut empty_id = valid_draft("");
        empty_id.id = "   ".to_string();
        assert!(!validate_declarative_skill(&empty_id).valid);

        let mut bad_id_chars = valid_draft("bad id/path");
        bad_id_chars.id = "bad id/path".to_string();
        assert!(!validate_declarative_skill(&bad_id_chars).valid);

        let mut empty_name = valid_draft("empty-name");
        empty_name.name = "  ".to_string();
        assert!(!validate_declarative_skill(&empty_name).valid);

        let mut oversized_name = valid_draft("big-name");
        oversized_name.name = "a".repeat(MAX_NAME_LEN + 1);
        assert!(!validate_declarative_skill(&oversized_name).valid);

        let mut oversized_id = valid_draft("big-id");
        oversized_id.id = "x".repeat(MAX_ID_LEN + 1);
        assert!(!validate_declarative_skill(&oversized_id).valid);

        let mut too_many_params = valid_draft("many-params");
        too_many_params.parameters = (0..=MAX_LIST_ITEMS).map(|i| format!("p{i}")).collect();
        assert!(!validate_declarative_skill(&too_many_params).valid);

        let mut wait_low = valid_draft("wait-low");
        wait_low.bounded_wait_ms = 99;
        assert!(!validate_declarative_skill(&wait_low).valid);

        let mut wait_high = valid_draft("wait-high");
        wait_high.bounded_wait_ms = 30_001;
        assert!(!validate_declarative_skill(&wait_high).valid);
    }
}
