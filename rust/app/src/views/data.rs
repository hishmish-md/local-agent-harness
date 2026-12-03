use serde_json::{json, Value};

pub const DEFAULT_DISPLAY_NAME: &str = "hish";

pub struct AgentDef {
    pub id: &'static str,
    pub name: &'static str,
    pub role: &'static str,
    pub summary: &'static str,
    pub starters: [&'static str; 3],
}

pub const AGENTS: [AgentDef; 4] = [
    AgentDef {
        id: "coder",
        name: "Coder",
        role: "Workspace & Fixture Builder",
        summary: "Inspects stale fixtures, drafts cleanup summaries, and walks through local CLI checks.",
        starters: [
            "Show offline model manifest policy check commands",
            "Explain why live Gemma E2B inference is currently blocked",
            "Review stale workspace fixtures in offline demo mode",
        ],
    },
    AgentDef {
        id: "chief",
        name: "Chief",
        role: "Gate & Readiness Coordinator",
        summary: "Tracks the six release gates, first-run readiness posture, and stop/consent invariants.",
        starters: [
            "Summarize current status of project team release gates",
            "Check first-run readiness fixture and consent rules",
            "Show portable tester staging and diagnostics commands",
        ],
    },
    AgentDef {
        id: "researcher",
        name: "Researcher",
        role: "Scenario & Isolation Analyst",
        summary: "Compares browser-fixture scenarios, evidence origins, and offline isolation boundaries.",
        starters: [
            "List the 16 browser-fixture scenarios and fault checks",
            "Compare normal demo vs browser-fixture isolation modes",
            "Inspect remaining unbuilt isolation and guest gaps",
        ],
    },
    AgentDef {
        id: "auditor",
        name: "Auditor",
        role: "Policy & Skill Verifier",
        summary: "Validates declarative skill drafts, password exclusions, and fail-closed startup pins.",
        starters: [
            "Validate a declarative skill draft against safety rules",
            "Test a release manifest SHA-256 pin policy offline",
            "Review evidence-check and release-gate blockers",
        ],
    },
];

pub const READINESS_BANNER: &str =
    "OFFLINE DEMO \u{2014} INERT FIXTURES ONLY (NOT A WORKING PRODUCTION RUNTIME)";

pub struct ReadinessItem {
    pub key: &'static str,
    pub title: &'static str,
    pub state_code: &'static str,
    pub fixed_text: &'static str,
    pub status_tag: &'static str,
    pub tester_note: &'static str,
}

pub const READINESS_ITEMS: [ReadinessItem; 4] = [
    ReadinessItem {
        key: "simulator",
        title: "Simulator",
        state_code: "simulator_available",
        fixed_text: "Simulator available (offline inert fixture)",
        status_tag: "AVAILABLE (DEMO)",
        tester_note: "You can safely explore this offline first-run screen using static inert fixture data.",
    },
    ReadinessItem {
        key: "local_inference",
        title: "Real local inference",
        state_code: "real_local_inference_not_verified",
        fixed_text: "Real local inference not verified",
        status_tag: "NOT VERIFIED",
        tester_note: "No local model runtime or release model pin has been verified or loaded in this preview.",
    },
    ReadinessItem {
        key: "consent",
        title: "Consent",
        state_code: "consent_required",
        fixed_text: "Consent required (not granted)",
        status_tag: "REQUIRED",
        tester_note: "Explicit user consent is required before any run can begin; nothing is granted automatically.",
    },
    ReadinessItem {
        key: "stop_availability",
        title: "Stop availability",
        state_code: "stop_availability_unknown_until_run",
        fixed_text: "Stop availability unknown until a run exists",
        status_tag: "UNKNOWN",
        tester_note: "Stop and cancel availability cannot be observed until an actual run exists.",
    },
];

pub fn readiness_fixture_meta_json() -> String {
    serde_json::to_string_pretty(&json!({
        "ticketId": "PREVIEW-FIRST-RUN",
        "fixtureId": "inert-first-run-v1",
        "label": "Offline First-Run Inert Fixture",
        "offline": true,
        "demoOnly": true,
        "productionRuntimeReady": false,
        "consentGranted": false,
        "dispatchAllowed": false
    }))
    .unwrap_or_default()
}

pub struct MilestoneGate {
    pub order: u8,
    pub id: &'static str,
    pub name: &'static str,
    pub owner: &'static str,
    pub status: &'static str,
    pub notes: &'static str,
}

pub const MILESTONE_GATES: [MilestoneGate; 6] = [
    MilestoneGate {
        order: 1,
        id: "kickoff",
        name: "Kickoff",
        owner: "project team",
        status: "partial",
        notes: "Planning baseline, schemas, and synthetic fixtures exist; hardware inventory and owner latency/consent signoff remain open.",
    },
    MilestoneGate {
        order: 2,
        id: "feasibility",
        name: "Feasibility",
        owner: "isolation + inference",
        status: "in_progress",
        notes: "Browser fixture adapter and manifest startup check exist in Python; embedded Gemma E2B CPU inference and disconnected OS guest are not yet joined.",
    },
    MilestoneGate {
        order: 3,
        id: "vertical_slice",
        name: "Vertical slice",
        owner: "project team",
        status: "in_progress",
        notes: "Preview harness, stop/consent gates, and 21 offline scenarios run via CLI; end-to-end OS pipe broker, native desktop fixture, and live model loop are not wired.",
    },
    MilestoneGate {
        order: 4,
        id: "feature_complete",
        name: "Feature complete",
        owner: "experience + skills",
        status: "not_started",
        notes: "Role-separated settings, admin observer, skill recorder/replay engine, dry-run executor, and optional redacted vision remain unbuilt.",
    },
    MilestoneGate {
        order: 5,
        id: "offline_candidate",
        name: "Offline candidate",
        owner: "qualification team",
        status: "not_started",
        notes: "Tester staging/bundle scripts exist, but weight pinning, guest image digest pinning, SBOM, signing, and clean-machine upgrade/uninstall are not complete.",
    },
    MilestoneGate {
        order: 6,
        id: "release_decision",
        name: "Release decision",
        owner: "independent reviewer + owner",
        status: "not_started",
        notes: "Blocked until all acceptance gates have attached evidence and an independent reviewer + owner sign off.",
    },
];

pub struct CapabilityItem {
    pub id: &'static str,
    pub title: &'static str,
    pub group: &'static str,
    pub repo_path: &'static str,
    pub status: &'static str,
    pub status_label: &'static str,
    pub summary: &'static str,
    pub commands: &'static [&'static str],
    pub view_target: Option<usize>,
}

pub const CAPABILITY_INVENTORY: [CapabilityItem; 16] = [
    CapabilityItem {
        id: "crew_workspace",
        title: "Crew Workspace UI",
        group: "Experience",
        repo_path: "apps/crew_workspace",
        status: "demo",
        status_label: "Offline Demo UI",
        summary: "Static workbench with strict offline boundaries, simulated agent runs, and offline policy/skill inspectors.",
        commands: &["Open apps/crew_workspace/index.html locally"],
        view_target: Some(1),
    },
    CapabilityItem {
        id: "employee_preview",
        title: "Employee Preview & Scenario Runner",
        group: "Experience",
        repo_path: "apps/employee_preview",
        status: "cli",
        status_label: "Python CLI / Tkinter",
        summary: "Offline Tkinter preview and headless scenario runner covering 5 normal-mode and 16 browser-fixture scenarios.",
        commands: &[
            "python -B -m apps.employee_preview --demo",
            "python -B -m apps.employee_preview --scenario all --json",
        ],
        view_target: Some(6),
    },
    CapabilityItem {
        id: "preview_readiness",
        title: "First-Run Readiness Screen",
        group: "Experience",
        repo_path: "apps/preview_readiness",
        status: "cli",
        status_label: "Python CLI / Inert Fixture",
        summary: "Read-only first-launch readiness screen backed by inert-first-run-v1 fixture; never grants consent or loads weights.",
        commands: &[
            "python -B -m apps.preview_readiness --demo",
            "python -B -m apps.preview_readiness --demo --json",
        ],
        view_target: Some(2),
    },
    CapabilityItem {
        id: "employee_preview_bundle",
        title: "Employee Preview Bundle Builder",
        group: "Qualification",
        repo_path: "tools/employee_preview_bundle",
        status: "cli",
        status_label: "Python CLI Tool",
        summary: "Packages offline employee preview assets into a reproducible local tester bundle.",
        commands: &["python -B -m tools.employee_preview_bundle --help"],
        view_target: Some(7),
    },
    CapabilityItem {
        id: "employee_preview_bundle_verify",
        title: "Preview Bundle Verifier",
        group: "Qualification",
        repo_path: "tools/employee_preview_bundle/verify",
        status: "cli",
        status_label: "Python CLI Tool",
        summary: "Verifies offline preview bundle integrity and expected manifest structure.",
        commands: &["python -B -m tools.employee_preview_bundle.verify --help"],
        view_target: Some(7),
    },
    CapabilityItem {
        id: "preview_tester_launch",
        title: "Preview Tester Launcher",
        group: "Qualification",
        repo_path: "tools/preview_tester_launch",
        status: "cli",
        status_label: "Python CLI Tool",
        summary: "Launches packaged offline preview builds for tester evaluation.",
        commands: &["python -B -m tools.preview_tester_launch --help"],
        view_target: Some(7),
    },
    CapabilityItem {
        id: "portable_tester_stage",
        title: "Portable Tester Staging",
        group: "Qualification",
        repo_path: "tools/portable_tester_stage",
        status: "cli",
        status_label: "Python CLI Tool",
        summary: "Stages portable offline tester directories for disconnected reference machines.",
        commands: &["python -B -m tools.portable_tester_stage --help"],
        view_target: Some(7),
    },
    CapabilityItem {
        id: "portable_tester_diagnostics",
        title: "Portable Tester Diagnostics",
        group: "Qualification",
        repo_path: "tools/portable_tester_diagnostics",
        status: "cli",
        status_label: "Python CLI Tool",
        summary: "Collects sanitized local environment diagnostics without network access or secret leakage.",
        commands: &["python -B -m tools.portable_tester_diagnostics --help"],
        view_target: Some(7),
    },
    CapabilityItem {
        id: "model_startup_check",
        title: "Model Manifest Startup Check",
        group: "Inference",
        repo_path: "workstreams/inference/model_startup_check.py",
        status: "connected",
        status_label: "Implemented (Fail-Closed CLI)",
        summary: "Verifies release-pinned manifest SHA-256 and local model digest offline; DEFAULT_RELEASE_CONFIG.manifest_sha256 is None so Start stays blocked.",
        commands: &["python -B -m workstreams.inference.model_startup_check --help"],
        view_target: Some(5),
    },
    CapabilityItem {
        id: "workstream_integration",
        title: "Workstream Integration Harness",
        group: "Integration",
        repo_path: "workstreams/integration",
        status: "in_progress",
        status_label: "Partial (in progress)",
        summary: "Cross-workstream contracts and integration wiring; full end-to-end chat-to-broker loop is not yet connected.",
        commands: &[],
        view_target: Some(8),
    },
    CapabilityItem {
        id: "browser_fixture_adapter",
        title: "Browser Fixture Adapter",
        group: "Isolation",
        repo_path: "workstreams/isolation/browser_fixture_adapter",
        status: "cli",
        status_label: "Python CLI / Fixture Bridge",
        summary: "Isolated local browser fixture bridge with single-target scoping, read-back verification, and fault-injection scenarios.",
        commands: &["python -B -m apps.employee_preview --browser-fixture --scenario all --json"],
        view_target: Some(6),
    },
    CapabilityItem {
        id: "embedded_gemma_runtime",
        title: "Embedded Gemma E2B Inference Runtime",
        group: "Inference",
        repo_path: "workstreams/inference",
        status: "unavailable",
        status_label: "Unbuilt (in progress)",
        summary: "Embedded CPU inference library reading pinned Gemma E2B weights from disk is not yet integrated; no live LLM generation exists.",
        commands: &[],
        view_target: Some(5),
    },
    CapabilityItem {
        id: "disposable_os_guest",
        title: "Disposable OS Guest & Native App Fixtures",
        group: "Isolation",
        repo_path: "workstreams/isolation",
        status: "in_progress",
        status_label: "Stubbed (in progress)",
        summary: "Headless disconnected guest VM/container and native desktop app fixtures are not yet provisioned for host-isolated execution.",
        commands: &[],
        view_target: Some(6),
    },
    CapabilityItem {
        id: "skills_recorder_replay",
        title: "Skill Recorder & Replay Engine",
        group: "Skills",
        repo_path: "workstreams/skills",
        status: "unavailable",
        status_label: "Unbuilt (in progress)",
        summary: "Consented event recorder, pause/stop controls, dry-run executor, and versioned skill replay engine are not yet built.",
        commands: &[],
        view_target: Some(3),
    },
    CapabilityItem {
        id: "pipe_broker_observer",
        title: "OS Pipe Policy Broker & Admin Observer",
        group: "Experience",
        repo_path: "workstreams/experience",
        status: "unavailable",
        status_label: "Unbuilt (in progress)",
        summary: "Access-controlled OS pipe policy broker, role-separated admin settings, and opt-in view-only observer are not yet built.",
        commands: &[],
        view_target: Some(8),
    },
    CapabilityItem {
        id: "qualification_distribution",
        title: "Signed Distribution, SBOM & Rollback",
        group: "Qualification",
        repo_path: "workstreams/qualification",
        status: "in_progress",
        status_label: "Partial (in progress)",
        summary: "SBOM generation, cryptographic bundle signing, license inventory, and clean-machine upgrade/rollback remain in progress.",
        commands: &[],
        view_target: Some(7),
    },
];

pub struct ScenarioDef {
    pub suite: &'static str,
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub note: &'static str,
}

pub const NORMAL_SCENARIOS: [ScenarioDef; 5] = [
    ScenarioDef {
        suite: "Normal Demo",
        id: "normal-mode-blocked",
        title: "Normal mode blocked on unpinned config",
        category: "Startup Gate",
        note: "Verifies DEFAULT_RELEASE_CONFIG keeps Play blocked with 0 queued steps even after consent.",
    },
    ScenarioDef {
        suite: "Normal Demo",
        id: "normal-completion",
        title: "Normal demo completion",
        category: "Lifecycle",
        note: "Verifies synthetic demo run progresses through all steps to completion.",
    },
    ScenarioDef {
        suite: "Normal Demo",
        id: "revoke-during-wait",
        title: "Consent revoked during wait",
        category: "Consent",
        note: "Verifies revoking consent mid-wait halts queued steps without further dispatch.",
    },
    ScenarioDef {
        suite: "Normal Demo",
        id: "withheld-stop-ack",
        title: "Withheld stop acknowledgment",
        category: "Stop Control",
        note: "Verifies UI stays in pending stop-requested state until halt is acknowledged.",
    },
    ScenarioDef {
        suite: "Normal Demo",
        id: "window-close-cancels",
        title: "Window close cancels active run",
        category: "Stop Control",
        note: "Verifies closing the preview window cancels pending work cleanly.",
    },
];

pub const BROWSER_SCENARIOS: [ScenarioDef; 16] = [
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-missing-backend",
        title: "Missing browser backend",
        category: "Fail-Closed",
        note: "Fails closed when no Playwright or local browser executable is available.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-consent-denied",
        title: "Consent denied",
        category: "Consent",
        note: "Blocks dispatch when explicit session consent is not granted.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-stop-before-dispatch",
        title: "Stop before dispatch",
        category: "Stop Control",
        note: "Cancels cleanly before any browser write is dispatched.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-stop-after-dispatch",
        title: "Stop after dispatch",
        category: "Stop Control",
        note: "Records stop request after dispatch without claiming unverified rollback.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-pause-stop-before-dispatch",
        title: "Pause then stop before dispatch",
        category: "Stop Control",
        note: "Pauses prior to dispatch and honors subsequent stop request.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-pause-revoke-before-dispatch",
        title: "Pause then revoke consent before dispatch",
        category: "Consent",
        note: "Revoking consent while paused prevents any target write.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-dispatch-then-stop",
        title: "Dispatch then immediate stop",
        category: "Stop Control",
        note: "Exercises concurrent stop signal while fill action is in flight.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-verified-flow",
        title: "Verified browser fixture flow",
        category: "Happy Path",
        note: "Loads local fixture, fills approved target only, reads back target and sibling unchanged.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-window-close",
        title: "Window close during browser session",
        category: "Lifecycle",
        note: "Closes session and cleans up resources when window closes.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-live-probe",
        title: "Live browser prerequisite probe",
        category: "Diagnostics",
        note: "Probes local browser availability without falling back to fake sessions.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-disconnect-before-dispatch",
        title: "Disconnect before dispatch",
        category: "Fault Injection",
        note: "Handles browser disconnect before target count/dispatch cleanly.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-write-sent-result-unknown",
        title: "Write sent, read-back unknown",
        category: "Fault Injection",
        note: "Reports unknown outcome when disconnect occurs between write and read-back.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-dispatch-unconfirmed",
        title: "Dispatch unconfirmed",
        category: "Fault Injection",
        note: "Surfaces unconfirmed dispatch error instead of assuming write succeeded.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-readback-ok-cleanup-failed",
        title: "Read-back OK, cleanup failed",
        category: "Fault Injection",
        note: "Flags failed session teardown even when target read-back succeeded.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-worker-vanishes-after-claim",
        title: "Worker vanishes after claim",
        category: "Fault Injection",
        note: "Handles worker loss after run claim without hanging or faking completion.",
    },
    ScenarioDef {
        suite: "Browser Fixture",
        id: "browser-success-code-missing-readback",
        title: "Success code with missing read-back",
        category: "Fault Injection",
        note: "Rejects unverified success when read-back evidence is absent.",
    },
];

pub struct GapDef {
    pub id: &'static str,
    pub title: &'static str,
    pub status: &'static str,
    pub detail: &'static str,
}

pub const REMAINING_GAPS: [GapDef; 5] = [
    GapDef {
        id: "gap-gemma-runtime",
        title: "Embedded Gemma E2B CPU inference runtime",
        status: "in_progress",
        detail: "No embedded inference library or pinned Gemma E2B weights are wired yet; DEFAULT_RELEASE_CONFIG.manifest_sha256 remains None.",
    },
    GapDef {
        id: "gap-os-guest",
        title: "Disposable disconnected OS guest & native app fixtures",
        status: "in_progress",
        detail: "Headless guest VM/container isolation and native desktop app fixtures are not yet provisioned.",
    },
    GapDef {
        id: "gap-pipe-broker",
        title: "Access-controlled OS pipe policy broker & admin observer",
        status: "in_progress",
        detail: "OS pipe transport, role-separated admin settings, and view-only opt-in observer are not yet built.",
    },
    GapDef {
        id: "gap-skills-engine",
        title: "Consented skill recorder, dry-run, and replay engine",
        status: "in_progress",
        detail: "Only declarative sample schemas and offline validation exist; live recording and replay execution remain unbuilt.",
    },
    GapDef {
        id: "gap-signed-distribution",
        title: "Signed offline bundle, SBOM, and clean-machine rollback",
        status: "in_progress",
        detail: "Staging and diagnostics tools exist, but cryptographic signing, SBOM, and clean-machine upgrade/uninstall verification are incomplete.",
    },
];

pub const ALLOWED_SKILL_ACTIONS: [&str; 6] = [
    "focus_field",
    "fill_text",
    "select_option",
    "click_target",
    "wait_ready",
    "read_back",
];

const FORBIDDEN_SKILL_MARKERS: [&str; 9] = [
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

#[derive(Clone, Debug)]
pub struct SkillRecord {
    pub id: String,
    pub name: String,
    pub version: String,
    pub scope: String,
    pub status: String,
    pub purpose: String,
    pub parameters: Vec<String>,
    pub preconditions: Vec<String>,
    pub target_role: String,
    pub target_name: String,
    pub bounded_wait_ms: i64,
    pub action: String,
    pub verification: String,
    pub require_confirmation: bool,
    pub exclude_passwords: bool,
}

impl SkillRecord {
    pub fn to_json_value(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "version": self.version,
            "scope": self.scope,
            "status": self.status,
            "purpose": self.purpose,
            "parameters": self.parameters,
            "preconditions": self.preconditions,
            "targetRole": self.target_role,
            "targetName": self.target_name,
            "boundedWaitMs": self.bounded_wait_ms,
            "action": self.action,
            "verification": self.verification,
            "requireConfirmation": self.require_confirmation,
            "excludePasswords": self.exclude_passwords,
        })
    }

    pub fn from_json_value(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let s = |k: &str| {
            obj.get(k)
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string()
        };
        let arr = |k: &str| {
            obj.get(k)
                .and_then(|x| x.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|i| i.as_str().map(|t| t.to_string()))
                        .collect()
                })
                .unwrap_or_default()
        };
        Some(Self {
            id: s("id"),
            name: s("name"),
            version: s("version"),
            scope: s("scope"),
            status: if s("status").is_empty() {
                "local_draft".to_string()
            } else {
                s("status")
            },
            purpose: s("purpose"),
            parameters: arr("parameters"),
            preconditions: arr("preconditions"),
            target_role: s("targetRole"),
            target_name: s("targetName"),
            bounded_wait_ms: obj
                .get("boundedWaitMs")
                .and_then(|x| x.as_i64())
                .unwrap_or(3000),
            action: s("action"),
            verification: s("verification"),
            require_confirmation: obj
                .get("requireConfirmation")
                .and_then(|x| x.as_bool())
                .unwrap_or(true),
            exclude_passwords: obj
                .get("excludePasswords")
                .and_then(|x| x.as_bool())
                .unwrap_or(true),
        })
    }
}

pub fn sample_skills() -> Vec<SkillRecord> {
    vec![
        SkillRecord {
            id: "skill-sample-invoice-ref".into(),
            name: "Fill Approved Reference Field".into(),
            version: "1.0.0".into(),
            scope: "local-browser-fixture".into(),
            status: "demo_sample".into(),
            purpose: "Declaratively enter a synthetic reference code into the approved target input without touching sibling controls.".into(),
            parameters: vec!["reference_code".into()],
            preconditions: vec![
                "Explicit session consent granted".into(),
                "Local fixture page loaded".into(),
                "Approved target count == 1".into(),
            ],
            target_role: "textbox".into(),
            target_name: "Approved Reference Input".into(),
            bounded_wait_ms: 3000,
            action: "fill_text".into(),
            verification: "Read back Approved Reference Input value equals reference_code and sibling control remains unchanged.".into(),
            require_confirmation: true,
            exclude_passwords: true,
        },
        SkillRecord {
            id: "skill-sample-status-select".into(),
            name: "Select Offline Review Status".into(),
            version: "1.0.0".into(),
            scope: "local-browser-fixture".into(),
            status: "demo_sample".into(),
            purpose: "Choose a review status option in an isolated local form and confirm selection via accessibility read-back.".into(),
            parameters: vec!["status_option".into()],
            preconditions: vec![
                "Explicit session consent granted".into(),
                "Status combobox visible and enabled".into(),
            ],
            target_role: "combobox".into(),
            target_name: "Review Status".into(),
            bounded_wait_ms: 2500,
            action: "select_option".into(),
            verification: "Read back Review Status selected value matches status_option.".into(),
            require_confirmation: true,
            exclude_passwords: true,
        },
        SkillRecord {
            id: "skill-sample-submit-confirm".into(),
            name: "Confirm & Submit Local Draft".into(),
            version: "1.0.0".into(),
            scope: "local-browser-fixture".into(),
            status: "demo_sample".into(),
            purpose: "Wait for draft readiness, request explicit user confirmation, and trigger the local submit button.".into(),
            parameters: vec![],
            preconditions: vec![
                "All required fields verified".into(),
                "Explicit user confirmation obtained".into(),
            ],
            target_role: "button".into(),
            target_name: "Submit Local Draft".into(),
            bounded_wait_ms: 5000,
            action: "click_target".into(),
            verification: "Read back confirmation banner text indicating local draft saved.".into(),
            require_confirmation: true,
            exclude_passwords: true,
        },
    ]
}

pub struct SkillValidation {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub normalized: SkillRecord,
}

pub fn validate_declarative_skill(draft: &SkillRecord) -> SkillValidation {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    let name = draft.name.trim().to_string();
    let version = draft.version.trim().to_string();
    let scope = draft.scope.trim().to_string();
    let target_role = draft.target_role.trim().to_string();
    let target_name = draft.target_name.trim().to_string();
    let action = draft.action.trim().to_string();
    let verification = draft.verification.trim().to_string();
    let purpose = draft.purpose.trim().to_string();

    if name.is_empty() {
        errors.push("Skill name is required.".into());
    }
    if version.is_empty() {
        errors.push("Skill version is required (e.g. 1.0.0).".into());
    }
    if scope.is_empty() {
        errors.push("Skill scope is required (named local app or fixture).".into());
    }
    if target_role.is_empty() || target_name.is_empty() {
        errors
            .push("Both targetRole and targetName are required for unambiguous grounding.".into());
    }
    if verification.is_empty() {
        errors.push("Verification read-back description is required.".into());
    }
    if !ALLOWED_SKILL_ACTIONS.contains(&action.as_str()) {
        let shown = if action.is_empty() {
            "(empty)"
        } else {
            &action
        };
        errors.push(format!(
            "Action \"{}\" is not in the allowlisted declarative set: {}.",
            shown,
            ALLOWED_SKILL_ACTIONS.join(", ")
        ));
    }
    if !draft.exclude_passwords {
        errors.push(
            "excludePasswords must be true; password fields cannot be recorded or replayed.".into(),
        );
    }
    if !draft.require_confirmation {
        warnings.push(
            "requireConfirmation is recommended to stay true for consequential actions.".into(),
        );
    }

    let clamped_wait = draft.bounded_wait_ms.clamp(100, 30000);
    if draft.bounded_wait_ms < 100 || draft.bounded_wait_ms > 30000 {
        errors.push(format!(
            "boundedWaitMs ({}) must be within 100..30000 ms (clamped to {}).",
            draft.bounded_wait_ms, clamped_wait
        ));
    }

    let mut combined = String::new();
    for part in [
        &name,
        &version,
        &scope,
        &purpose,
        &target_role,
        &target_name,
        &action,
        &verification,
    ] {
        combined.push_str(part);
        combined.push('\n');
    }
    for p in &draft.parameters {
        combined.push_str(p);
        combined.push('\n');
    }
    for p in &draft.preconditions {
        combined.push_str(p);
        combined.push('\n');
    }
    let lower = combined.to_lowercase();
    for marker in FORBIDDEN_SKILL_MARKERS {
        if lower.contains(marker) {
            errors.push(format!(
                "Executable script or network marker \"{}\" is forbidden in declarative skills.",
                marker
            ));
        }
    }

    let normalized = SkillRecord {
        id: if draft.id.trim().is_empty() {
            "draft-skill".into()
        } else {
            draft.id.trim().into()
        },
        name,
        version,
        scope,
        status: "demo_sample".into(),
        purpose,
        parameters: draft.parameters.clone(),
        preconditions: draft.preconditions.clone(),
        target_role,
        target_name,
        bounded_wait_ms: clamped_wait,
        action,
        verification,
        require_confirmation: draft.require_confirmation,
        exclude_passwords: draft.exclude_passwords,
    };

    SkillValidation {
        valid: errors.is_empty(),
        errors,
        warnings,
        normalized,
    }
}

pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn is_safe_single_segment_filename(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || raw != trimmed || trimmed == "." || trimmed == ".." {
        return false;
    }
    if trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.contains("..")
    {
        return false;
    }
    true
}

pub struct ManifestCheckResult {
    pub ok: bool,
    pub code: &'static str,
    pub reason: String,
    pub parsed_manifest: Option<Value>,
}

pub fn validate_manifest_policy(
    pin_hex: &str,
    manifest_json: &str,
    simulation_mode: bool,
) -> ManifestCheckResult {
    let policy_note = "UI policy-shape check only: never loads model weights and never modifies DEFAULT_RELEASE_CONFIG.";
    let mode_note = if simulation_mode {
        " Simulation mode active (does not validate Normal mode startup)."
    } else {
        ""
    };

    let trimmed_pin = pin_hex.trim();
    if trimmed_pin.is_empty() {
        return ManifestCheckResult {
            ok: false,
            code: "manifest_pin_missing",
            reason: format!(
                "Trusted manifest SHA-256 pin is missing from the release configuration. Start stays disabled. {}{}",
                policy_note, mode_note
            ),
            parsed_manifest: None,
        };
    }
    if !is_sha256_hex(trimmed_pin) {
        return ManifestCheckResult {
            ok: false,
            code: "manifest_pin_invalid",
            reason: format!(
                "Trusted manifest SHA-256 pin must be exactly 64 hexadecimal characters. Start stays disabled. {}{}",
                policy_note, mode_note
            ),
            parsed_manifest: None,
        };
    }
    if manifest_json.trim().is_empty() {
        return ManifestCheckResult {
            ok: false,
            code: "manifest_invalid",
            reason: format!("Manifest JSON text is empty. {}{}", policy_note, mode_note),
            parsed_manifest: None,
        };
    }
    let parsed: Value = match serde_json::from_str(manifest_json) {
        Ok(v) => v,
        Err(_) => {
            return ManifestCheckResult {
                ok: false,
                code: "manifest_invalid",
                reason: format!(
                    "Manifest JSON is malformed and could not be parsed. {}{}",
                    policy_note, mode_note
                ),
                parsed_manifest: None,
            };
        }
    };
    let obj = match parsed.as_object() {
        Some(o) => o,
        None => {
            return ManifestCheckResult {
                ok: false,
                code: "manifest_invalid",
                reason: format!(
                    "Manifest JSON must be a top-level object. {}{}",
                    policy_note, mode_note
                ),
                parsed_manifest: None,
            };
        }
    };
    let sha = obj.get("sha256").and_then(|v| v.as_str()).unwrap_or("");
    if !is_sha256_hex(sha) {
        return ManifestCheckResult {
            ok: false,
            code: "manifest_invalid",
            reason: format!(
                "Manifest \"sha256\" field must be a 64-character hex digest. {}{}",
                policy_note, mode_note
            ),
            parsed_manifest: None,
        };
    }
    let size_bytes = match obj.get("size_bytes") {
        None | Some(Value::Null) => None,
        Some(Value::Number(n)) => match n.as_u64() {
            Some(u) => Some(u),
            None => {
                return ManifestCheckResult {
                    ok: false,
                    code: "manifest_invalid",
                    reason: format!(
                        "Manifest \"size_bytes\" field must be a non-negative integer when provided. {}{}",
                        policy_note, mode_note
                    ),
                    parsed_manifest: None,
                };
            }
        },
        Some(_) => {
            return ManifestCheckResult {
                ok: false,
                code: "manifest_invalid",
                reason: format!(
                    "Manifest \"size_bytes\" field must be a non-negative integer when provided. {}{}",
                    policy_note, mode_note
                ),
                parsed_manifest: None,
            };
        }
    };
    let file = obj.get("file").and_then(|v| v.as_str()).unwrap_or("");
    if !is_safe_single_segment_filename(file) {
        return ManifestCheckResult {
            ok: false,
            code: "manifest_invalid",
            reason: format!(
                "Manifest \"file\" must be a safe single-segment filename with no \"/\", \"\\\", \":\", or \"..\". {}{}",
                policy_note, mode_note
            ),
            parsed_manifest: None,
        };
    }

    ManifestCheckResult {
        ok: true,
        code: "policy_shape_valid",
        reason: format!(
            "Pin and manifest JSON shape passed offline policy checks (weights not hashed or loaded in UI). {}{}",
            policy_note, mode_note
        ),
        parsed_manifest: Some(json!({
            "file": file,
            "sha256": sha.to_lowercase(),
            "size_bytes": size_bytes,
        })),
    }
}

pub fn sanitize_display_name(raw: &str) -> String {
    let mut cleaned = String::new();
    let mut prev_space = false;
    for ch in raw.chars() {
        let mapped = if ch.is_control() { ' ' } else { ch };
        if mapped.is_whitespace() {
            if !prev_space && !cleaned.is_empty() {
                cleaned.push(' ');
            }
            prev_space = true;
        } else {
            cleaned.push(mapped);
            prev_space = false;
        }
    }
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return DEFAULT_DISPLAY_NAME.to_string();
    }
    trimmed
        .chars()
        .take(40)
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn pick_greeting(name: &str, seed: usize) -> (String, &'static str) {
    let safe_name = sanitize_display_name(name);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let hour = ((secs / 3600) % 24) as usize;
    let (templates, subtitle) = if (5..=11).contains(&hour) {
        (
            [
                "Good morning, {name}. Local workbench is ready in offline demo mode.",
                "Morning, {name}. All fixtures are local and inert\u{2014}pick a workspace or check readiness.",
                "Good morning, {name}. Zero network connections active; ready for offline review.",
                "Welcome back this morning, {name}. Choose an agent or inspect the offline gates.",
            ],
            "Local offline workbench \u{00b7} inert fixtures only \u{00b7} no network calls",
        )
    } else if (12..=16).contains(&hour) {
        (
            [
                "Good afternoon, {name}. Offline workbench fixtures are loaded and ready.",
                "Afternoon, {name}. Everything here runs locally with inert demo fixtures.",
                "Good afternoon, {name}. Pick an agent, scenario, or policy check to inspect.",
                "Welcome back, {name}. Ready for an offline afternoon session.",
            ],
            "Local offline workbench \u{00b7} inert fixtures only \u{00b7} no live model loaded",
        )
    } else if (17..=21).contains(&hour) {
        (
            [
                "Good evening, {name}. Local workbench is running in strict offline demo mode.",
                "Evening, {name}. All checks and fixtures stay on this machine.",
                "Good evening, {name}. Review readiness, manifest policy, or declarative skills below.",
                "Welcome back this evening, {name}. Select an agent or capability to explore.",
            ],
            "Local offline workbench \u{00b7} inert fixtures only \u{00b7} no host execution",
        )
    } else {
        (
            [
                "Working late, {name}. Offline workbench is ready with inert local fixtures.",
                "Good night, {name}. Everything stays strictly local\u{2014}no network or weights loaded.",
                "Quiet hours, {name}. Inspect readiness, browser scenarios, or skill drafts offline.",
                "Late session ready, {name}. Local demo mode is active with zero external calls.",
            ],
            "Local offline workbench \u{00b7} inert fixtures only \u{00b7} read-only demo state",
        )
    };
    let idx = seed % templates.len();
    (templates[idx].replace("{name}", &safe_name), subtitle)
}

pub struct ChatReply {
    pub agent: String,
    pub text: String,
    pub suggested_view: Option<usize>,
    pub suggested_commands: Vec<&'static str>,
}

pub fn normalize_agent(name: &str) -> &'static str {
    let trimmed = name.trim();
    for a in &AGENTS {
        if a.name.eq_ignore_ascii_case(trimmed) {
            return a.name;
        }
    }
    "Coder"
}

pub fn build_offline_chat_reply(agent_name: &str, user_text: &str) -> ChatReply {
    let safe_agent = normalize_agent(agent_name).to_string();
    let q = user_text.trim().to_lowercase();
    let base_disclaimer = "Offline deterministic response (not live LLM generation): local Gemma E2B inference is unverified/unavailable (DEFAULT_RELEASE_CONFIG.manifest_sha256 = None, zero network calls).";

    if q.contains("model")
        || q.contains("manifest")
        || q.contains("sha")
        || q.contains("gemma")
        || q.contains("pin")
    {
        return ChatReply {
            agent: safe_agent,
            text: format!("{base_disclaimer} Open Models to test manifest policy shape offline, or run the startup check CLI against a local manifest."),
            suggested_view: Some(5),
            suggested_commands: vec![
                "python -B -m workstreams.inference.model_startup_check --help",
                "python -B -m apps.employee_preview --scenario normal-mode-blocked --json",
            ],
        };
    }
    if q.contains("ready")
        || q.contains("readiness")
        || q.contains("consent")
        || q.contains("first")
    {
        return ChatReply {
            agent: safe_agent,
            text: format!("{base_disclaimer} Open Readiness to inspect the inert-first-run-v1 fixture and consent/stop invariants."),
            suggested_view: Some(2),
            suggested_commands: vec![
                "python -B -m apps.preview_readiness --demo",
                "python -B -m apps.preview_readiness --demo --json",
            ],
        };
    }
    if q.contains("create") || q.contains("draft") || q.contains("validate") {
        return ChatReply {
            agent: safe_agent,
            text: format!("{base_disclaimer} Open Skill Creator to validate a declarative skill draft (no executable scripts or network calls allowed)."),
            suggested_view: Some(4),
            suggested_commands: vec![],
        };
    }
    if q.contains("skill") || q.contains("record") || q.contains("replay") {
        return ChatReply {
            agent: safe_agent,
            text: format!("{base_disclaimer} Open Skills to inspect the 3 read-only declarative sample skills; the recorder/replay engine itself is still unbuilt."),
            suggested_view: Some(3),
            suggested_commands: vec![],
        };
    }
    if q.contains("browser")
        || q.contains("isolat")
        || q.contains("scenario")
        || q.contains("guest")
    {
        return ChatReply {
            agent: safe_agent,
            text: format!("{base_disclaimer} Open Isolation to review all 5 normal demo and 16 browser-fixture scenarios."),
            suggested_view: Some(6),
            suggested_commands: vec![
                "python -B -m apps.employee_preview --scenario all --json",
                "python -B -m apps.employee_preview --browser-fixture --scenario all --json",
            ],
        };
    }
    if q.contains("portable") || q.contains("bundle") || q.contains("stage") || q.contains("diag") {
        return ChatReply {
            agent: safe_agent,
            text: format!("{base_disclaimer} Open Portable to inspect bundle, verify, launch, staging, and diagnostics CLI tools."),
            suggested_view: Some(7),
            suggested_commands: vec![
                "python -B -m tools.portable_tester_stage --help",
                "python -B -m tools.portable_tester_diagnostics --help",
            ],
        };
    }
    if q.contains("setting")
        || q.contains("gate")
        || q.contains("gap")
        || q.contains("pipe")
        || q.contains("observer")
    {
        return ChatReply {
            agent: safe_agent,
            text: format!("{base_disclaimer} Open Settings to review guardrails, preferences, and remaining unbuilt workstreams."),
            suggested_view: Some(8),
            suggested_commands: vec!["python -B -m apps.preview_readiness --demo --json"],
        };
    }

    ChatReply {
        agent: safe_agent,
        text: format!("{base_disclaimer} Use Crew Runs for simulated agent runs, or jump to Readiness, Models, Isolation, Skills, or Portable."),
        suggested_view: Some(1),
        suggested_commands: vec![
            "python -B -m apps.preview_readiness --demo",
            "python -B -m apps.employee_preview --demo",
        ],
    }
}

pub fn is_safe_folder_path(raw: &str) -> bool {
    let folder = raw.trim();
    if folder.is_empty()
        || folder.contains("..")
        || folder.starts_with('/')
        || folder.starts_with('\\')
        || folder.contains('\\')
        || folder.contains(':')
    {
        return false;
    }
    folder
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_validation_accepts_samples_and_rejects_scripts() {
        for sk in sample_skills() {
            let res = validate_declarative_skill(&sk);
            assert!(res.valid, "sample {} failed: {:?}", sk.id, res.errors);
        }
        let mut bad = sample_skills().remove(0);
        bad.exclude_passwords = false;
        bad.purpose = "Run powershell now".into();
        let res = validate_declarative_skill(&bad);
        assert!(!res.valid);
        assert!(res.errors.len() >= 2);
    }

    #[test]
    fn manifest_policy_fail_closed() {
        assert_eq!(
            validate_manifest_policy("", "{}", false).code,
            "manifest_pin_missing"
        );
        assert_eq!(
            validate_manifest_policy("abc", "{}", false).code,
            "manifest_pin_invalid"
        );
        let pin = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let bad_file = format!(
            r#"{{"file":"../bad.gguf","sha256":"{}","size_bytes":10}}"#,
            pin
        );
        assert_eq!(
            validate_manifest_policy(pin, &bad_file, false).code,
            "manifest_invalid"
        );
        let ok_file = format!(
            r#"{{"file":"gemma-e2b-q4.gguf","sha256":"{}","size_bytes":1024}}"#,
            pin
        );
        assert!(validate_manifest_policy(pin, &ok_file, false).ok);
    }

    #[test]
    fn chat_reply_routes_deterministically() {
        let r1 = build_offline_chat_reply("Coder", "Test release manifest SHA-256 pin");
        assert_eq!(r1.suggested_view, Some(5));
        let r2 = build_offline_chat_reply("Chief", "Check first-run readiness");
        assert_eq!(r2.suggested_view, Some(2));
        let r3 = build_offline_chat_reply("Researcher", "List browser-fixture scenarios");
        assert_eq!(r3.suggested_view, Some(6));
    }

    #[test]
    fn folder_path_and_name_sanitization() {
        assert!(is_safe_folder_path("dist/portable-pack"));
        assert!(!is_safe_folder_path("../escape"));
        assert!(!is_safe_folder_path("C:\\bad"));
        assert_eq!(sanitize_display_name("  \n\t "), DEFAULT_DISPLAY_NAME);
        assert_eq!(sanitize_display_name("Alice\nBob"), "Alice Bob");
    }
}
