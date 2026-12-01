pub const STATUS_LABEL: &str = "(in progress)";
pub const READ_ONLY_DISCLAIMER: &str =
    "Read-only roadmap reference. No controls are active, no data is written, and no network requests occur.";

pub const CMD_ROADMAP_BASE: usize = 5300;
pub const CMD_ROADMAP_LAST: usize = 5305;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoadmapDestination {
    pub id: &'static str,
    pub cmd_id: usize,
    pub title: &'static str,
    pub status: &'static str,
    pub gate: &'static str,
    pub workstream: &'static str,
    pub summary: &'static str,
    pub current_capabilities: &'static [&'static str],
    pub blockers: &'static [&'static str],
    pub acceptance_criteria: &'static [&'static str],
}

pub const ROADMAP_DESTINATIONS: [RoadmapDestination; 6] = [
    RoadmapDestination {
        id: "observer-consent",
        cmd_id: 5300,
        title: "Observer & Consent",
        status: STATUS_LABEL,
        gate: "Gate 4 — Feature complete (experience + skills) & Roles/Observation",
        workstream: "workstreams/experience · apps/employee_preview",
        summary: "Local admin observation is separate, visible, opt-in, and view-only with immediate pipe revocation; observation and recording start only after informed employee consent.",
        current_capabilities: &[
            "apps/preview_readiness and apps/employee_preview provide offline readiness checks and static preview surfaces.",
            "apps/crew_workspace includes a declarative skill draft validator with explicit confirmation and password-exclusion flags.",
            "No live admin observer pipe or runtime consent broker is active in this static workbench.",
        ],
        blockers: &[
            "Access-controlled OS pipe and policy broker for opt-in, view-only guest observation.",
            "Visible on-screen observer indicator and immediate pipe revocation handler.",
            "Role separation enforcing that employee accounts cannot modify admin observation settings.",
        ],
        acceptance_criteria: &[
            "Observer is off by default; employee cannot change admin settings.",
            "Local authorized view shows only the guest with a visible indicator, rejects input, and terminates on revoke.",
            "Audit logs contain no field values; refusing consent creates zero events or files.",
        ],
    },
    RoadmapDestination {
        id: "recording-replay",
        cmd_id: 5301,
        title: "Recording & Replay",
        status: STATUS_LABEL,
        gate: "Gate 4 — Feature complete (experience + skills) & Skill lifecycle",
        workstream: "workstreams/skills · apps/crew_workspace",
        summary: "Consent-gated recording converts observed events into a versioned, editable declarative skill (parameters, preconditions, target, bounded wait, action, verification, confirmation) without generating executable scripts.",
        current_capabilities: &[
            "apps/crew_workspace provides an offline declarative skill draft editor and validator with local-only draft inspection.",
            "workstreams/isolation/browser_fixture_adapter exists as a fixture adapter for isolated browser testing.",
            "Live browser event recording, dry-run execution, and approved skill replay are not yet wired.",
        ],
        blockers: &[
            "Scoped consent prompt naming apps, duration, and purpose with pause, stop, and password-field exclusion.",
            "Event-to-declarative-skill converter that discards unapproved drafts and encrypts saved local data per user.",
            "Dry-run harness and explicit approval workflow before any skill can be enabled for replay.",
        ],
        acceptance_criteria: &[
            "Grant scoped consent, enter synthetic secret, pause/resume, stop, edit selector/wait, dry run, approve, and replay with zero secrets in artifacts.",
            "Refusing consent produces no events or files; revoking mid-recording, crashing, or deleting prevents automatic resume or retained unapproved recordings.",
            "Never generate executable scripts; require review, dry run, and approval before enablement.",
        ],
    },
    RoadmapDestination {
        id: "qualification-release",
        cmd_id: 5302,
        title: "Qualification & Release",
        status: STATUS_LABEL,
        gate: "Gate 5 & Gate 6 — Offline candidate & Release decision",
        workstream: "workstreams/qualification · tools/employee_preview_bundle",
        summary: "Independent qualification pins toolchain, dependencies, weights, and guest image by digest, generates SBOM and signed offline bundles, and records pass/fail evidence across every acceptance gate.",
        current_capabilities: &[
            "tools/employee_preview_bundle, verify, and portable_tester_* scripts package and verify offline preview packs.",
            "apps/preview_readiness provides local readiness check definitions.",
            "Portable packs currently emit an unsigned INVENTORY.json; full SBOM, bundle signing, and full-matrix qualification runs are pending.",
        ],
        blockers: &[
            "Pinning toolchain, dependencies, model weights, and guest image by cryptographic digest with SBOM and license inventory.",
            "Cryptographic bundle signing and repository/history scan for secrets or non-synthetic artifacts.",
            "Clean disconnected reference-machine verification attaching command, machine config, fixture seed, expected/actual, and pass/fail per gate.",
        ],
        acceptance_criteria: &[
            "Cold install, launch, chat, execute, observe, record, update, and uninstall with NIC disabled produce zero network or loopback attempts.",
            "Each supported fixture passes all state assertions at least ten times and meets signed kickoff latency and RAM budgets.",
            "Any critical privacy, isolation, or offline failure blocks release; tampered bundles are rejected.",
        ],
    },
    RoadmapDestination {
        id: "runtime-settings",
        cmd_id: 5303,
        title: "Runtime Settings (Context & Pace)",
        status: STATUS_LABEL,
        gate: "Gate 3 & Gate 4 — Vertical slice & Feature complete",
        workstream: "workstreams/inference · workstreams/experience",
        summary: "Role-separated runtime settings govern context token budgets, output and policy reservations, bounded readiness waits, and slow/fast execution pace presets for embedded local inference.",
        current_capabilities: &[
            "workstreams/inference/model_startup_check.py validates local model startup preconditions offline.",
            "apps/crew_workspace includes a static model manifest SHA-256 pin checker and local appearance preferences.",
            "Live embedded Gemma E2B context budgeting, readiness-wait polling, and pace-preset enforcement are not yet integrated.",
        ],
        blockers: &[
            "Role-separated configuration store enforcing employee vs. admin boundaries and rejecting out-of-range caps.",
            "Context budget manager reserving output and policy space and compacting or asking instead of dropping consent.",
            "Bounded readiness-wait loop and slow/fast pace controller with immediate cancellation support.",
        ],
        acceptance_criteria: &[
            "Set two supported caps, reject out-of-range values, exhaust budget, and preserve output, policy, and consent.",
            "Inject ready delays of 0, 2, and 8 seconds plus never-ready at slow/fast pace: act exactly once after readiness or time out cleanly.",
            "Cancel while waiting and verify no later action occurs; missing or corrupt weights produce a local error with no download.",
        ],
    },
    RoadmapDestination {
        id: "vision",
        cmd_id: 5304,
        title: "Vision",
        status: STATUS_LABEL,
        gate: "Gate 4 — Feature complete (optional vision)",
        workstream: "workstreams/isolation · workstreams/inference",
        summary: "Optional vision grounding supplements the default bounded accessibility/DOM tree only when policy and explicit session permission allow it, using a redacted guest region without persisting pixels by default.",
        current_capabilities: &[
            "workstreams/isolation/browser_fixture_adapter supports structured local browser fixture grounding.",
            "apps/crew_workspace models isolation boundaries and scenario checks offline.",
            "Redacted guest region capture, policy-gated vision permission, and image-only grounding are not yet built.",
        ],
        blockers: &[
            "Policy check and explicit per-session employee permission gate for optional vision.",
            "Guest-only redacted region capture pipeline that never persists pixels by default.",
            "Immediate capture-stop enforcement upon session permission revocation.",
        ],
        acceptance_criteria: &[
            "Structured-only tasks pass with zero screenshots; ambiguous targets trigger clarification and no click.",
            "With separate consent, enable image-only fixture, then revoke and verify capture stops immediately.",
            "Guest cannot access host screen, host sentinel, clipboard, or another session.",
        ],
    },
    RoadmapDestination {
        id: "rollback",
        cmd_id: 5305,
        title: "Rollback & Updates",
        status: STATUS_LABEL,
        gate: "Gate 4 & Gate 6 — Skill rollback & Signed offline updates",
        workstream: "workstreams/qualification · tools/employee_preview_bundle",
        summary: "Supports versioned skill rollback and manually imported, signed offline application updates with clean rollback on regression and documented user-data keep/delete choices on uninstall.",
        current_capabilities: &[
            "tools/employee_preview_bundle and portable_tester_* exercise offline bundle packaging and verification.",
            "apps/crew_workspace tracks declarative skill version fields in static drafts.",
            "Signed update import, rollback image switching, and skill version rollback are not yet implemented.",
        ],
        blockers: &[
            "Signed offline update media verifier that rejects tampered or unsigned bundles.",
            "Approved rollback image and skill version history mechanism to restore prior working state on regression.",
            "Clean upgrade/uninstall flow on disconnected Windows hardware with documented keep/delete user-data choice.",
        ],
        acceptance_criteria: &[
            "Repeat clean install from signed media without developer tools; reject any tampered bundle.",
            "Upgrade with an existing approved skill, roll back, and run the skill again successfully.",
            "Uninstall removes the application and honors the documented keep/delete choice for local user data; zero silent online channels.",
        ],
    },
];
