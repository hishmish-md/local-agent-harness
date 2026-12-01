(function (global) {
  'use strict';

  var DEFAULT_DISPLAY_NAME = 'hish';

  var TIME_GREETINGS = {
    morning: [
      'Good morning, {name}. Local workbench is ready in offline demo mode.',
      'Morning, {name}. All fixtures are local and inert—pick a workspace or check readiness.',
      'Good morning, {name}. Zero network connections active; ready for offline review.',
      'Welcome back this morning, {name}. Choose an agent or inspect the offline gates.'
    ],
    afternoon: [
      'Good afternoon, {name}. Offline workbench fixtures are loaded and ready.',
      'Afternoon, {name}. Everything here runs locally with inert demo fixtures.',
      'Good afternoon, {name}. Pick an agent, scenario, or policy check to inspect.',
      'Welcome back, {name}. Ready for an offline afternoon session.'
    ],
    evening: [
      'Good evening, {name}. Local workbench is running in strict offline demo mode.',
      'Evening, {name}. All checks and fixtures stay on this machine.',
      'Good evening, {name}. Review readiness, manifest policy, or declarative skills below.',
      'Welcome back this evening, {name}. Select an agent or capability to explore.'
    ],
    night: [
      'Working late, {name}. Offline workbench is ready with inert local fixtures.',
      'Good night, {name}. Everything stays strictly local—no network or weights loaded.',
      'Quiet hours, {name}. Inspect readiness, browser scenarios, or skill drafts offline.',
      'Late session ready, {name}. Local demo mode is active with zero external calls.'
    ]
  };

  var TIME_SUBTITLES = {
    morning: 'Local offline workbench · inert fixtures only · connect-src none',
    afternoon: 'Local offline workbench · inert fixtures only · no live model loaded',
    evening: 'Local offline workbench · inert fixtures only · no host execution',
    night: 'Local offline workbench · inert fixtures only · read-only demo state'
  };

  function getTimeBucket(date) {
    var d = date instanceof Date && !isNaN(date.getTime()) ? date : new Date();
    var hour = d.getHours();
    if (hour >= 5 && hour <= 11) {
      return 'morning';
    }
    if (hour >= 12 && hour <= 16) {
      return 'afternoon';
    }
    if (hour >= 17 && hour <= 21) {
      return 'evening';
    }
    return 'night';
  }

  function sanitizeDisplayName(name) {
    if (typeof name !== 'string') {
      return DEFAULT_DISPLAY_NAME;
    }
    var cleaned = name.replace(/[\r\n\t\x00-\x1f\x7f]/g, ' ').replace(/\s+/g, ' ').trim();
    if (!cleaned) {
      return DEFAULT_DISPLAY_NAME;
    }
    if (cleaned.length > 40) {
      cleaned = cleaned.slice(0, 40).trim();
    }
    return cleaned || DEFAULT_DISPLAY_NAME;
  }

  function pickGreeting(name, date, avoidIndex) {
    var bucket = getTimeBucket(date);
    var templates = TIME_GREETINGS[bucket] || TIME_GREETINGS.morning;
    var safeName = sanitizeDisplayName(name);
    var d = date instanceof Date && !isNaN(date.getTime()) ? date : new Date();
    var index = (d.getHours() + d.getMinutes()) % templates.length;
    if (typeof avoidIndex === 'number' && templates.length > 1 && index === avoidIndex) {
      index = (index + 1) % templates.length;
    }
    var text = templates[index].replace(/\{name\}/g, safeName);
    return {
      text: text,
      subtitle: TIME_SUBTITLES[bucket],
      bucket: bucket,
      index: index
    };
  }

  var AGENTS = [
    {
      id: 'coder',
      name: 'Coder',
      role: 'Workspace & Fixture Builder',
      summary: 'Inspects stale fixtures, drafts cleanup summaries, and walks through local CLI checks.',
      starters: [
        'Show offline model manifest policy check commands',
        'Explain why live Gemma E2B inference is currently blocked',
        'Review stale workspace fixtures in offline demo mode'
      ]
    },
    {
      id: 'chief',
      name: 'Chief',
      role: 'Gate & Readiness Coordinator',
      summary: 'Tracks the six release gates, first-run readiness posture, and stop/consent invariants.',
      starters: [
        'Summarize current status of all six release gates',
        'Check first-run readiness fixture and consent rules',
        'Show portable tester staging and diagnostics commands'
      ]
    },
    {
      id: 'researcher',
      name: 'Researcher',
      role: 'Scenario & Isolation Analyst',
      summary: 'Compares browser-fixture scenarios, evidence origins, and offline isolation boundaries.',
      starters: [
        'List the 16 browser-fixture scenarios and fault checks',
        'Compare normal demo vs browser-fixture isolation modes',
        'Inspect remaining unbuilt isolation and guest gaps'
      ]
    },
    {
      id: 'auditor',
      name: 'Auditor',
      role: 'Policy & Skill Verifier',
      summary: 'Validates declarative skill drafts, password exclusions, and fail-closed startup pins.',
      starters: [
        'Validate a declarative skill draft against safety rules',
        'Test a release manifest SHA-256 pin policy offline',
        'Review evidence-check and release-gate blockers'
      ]
    }
  ];

  var READINESS_FIXTURE = {
    ticketId: 'PREVIEW-FIRST-RUN',
    fixtureId: 'inert-first-run-v1',
    label: 'Offline First-Run Inert Fixture',
    banner: 'OFFLINE DEMO \u2014 INERT FIXTURES ONLY (NOT A WORKING PRODUCTION RUNTIME)',
    offline: true,
    demoOnly: true,
    productionRuntimeReady: false,
    consentGranted: false,
    dispatchAllowed: false,
    items: [
      {
        key: 'simulator',
        title: 'Simulator',
        stateCode: 'simulator_available',
        fixedText: 'Simulator available (offline inert fixture)',
        statusTag: 'AVAILABLE (DEMO)',
        testerNote: 'You can safely explore this offline first-run screen using static inert fixture data.'
      },
      {
        key: 'local_inference',
        title: 'Real local inference',
        stateCode: 'real_local_inference_not_verified',
        fixedText: 'Real local inference not verified',
        statusTag: 'NOT VERIFIED',
        testerNote: 'No local model runtime or release model pin has been verified or loaded in this preview.'
      },
      {
        key: 'consent',
        title: 'Consent',
        stateCode: 'consent_required',
        fixedText: 'Consent required (not granted)',
        statusTag: 'REQUIRED',
        testerNote: 'Explicit user consent is required before any run can begin; nothing is granted automatically.'
      },
      {
        key: 'stop_availability',
        title: 'Stop availability',
        stateCode: 'stop_availability_unknown_until_run',
        fixedText: 'Stop availability unknown until a run exists',
        statusTag: 'UNKNOWN',
        testerNote: 'Stop and cancel availability cannot be observed until an actual run exists.'
      }
    ]
  };

  var MILESTONE_GATES = [
    {
      id: 'kickoff',
      order: 1,
      name: 'Kickoff',
      owner: 'Astra + all',
      status: 'partial',
      notes: 'Planning baseline, schemas, and synthetic fixtures exist; hardware inventory and owner latency/consent signoff remain open.'
    },
    {
      id: 'feasibility',
      order: 2,
      name: 'Feasibility',
      owner: 'isolation + inference',
      status: 'in_progress',
      notes: 'Browser fixture adapter and manifest startup check exist in Python; embedded Gemma E2B CPU inference and disconnected OS guest are not yet joined.'
    },
    {
      id: 'vertical_slice',
      order: 3,
      name: 'Vertical slice',
      owner: 'all six',
      status: 'in_progress',
      notes: 'Preview harness, stop/consent gates, and 21 offline scenarios run via CLI; end-to-end OS pipe broker, native desktop fixture, and live model loop are not wired.'
    },
    {
      id: 'feature_complete',
      order: 4,
      name: 'Feature complete',
      owner: 'experience + skills',
      status: 'not_started',
      notes: 'Role-separated settings, admin observer, skill recorder/replay engine, dry-run executor, and optional redacted vision remain unbuilt.'
    },
    {
      id: 'offline_candidate',
      order: 5,
      name: 'Offline candidate',
      owner: 'qualification + Astra',
      status: 'not_started',
      notes: 'Tester staging/bundle scripts exist, but weight pinning, guest image digest pinning, SBOM, signing, and clean-machine upgrade/uninstall are not complete.'
    },
    {
      id: 'release_decision',
      order: 6,
      name: 'Release decision',
      owner: 'independent reviewer + owner',
      status: 'not_started',
      notes: 'Blocked until all acceptance gates have attached evidence and an independent reviewer + owner sign off.'
    }
  ];

  var CAPABILITY_INVENTORY = [
    {
      id: 'crew_workspace',
      title: 'Crew Workspace UI',
      group: 'Experience',
      repoPath: 'apps/crew_workspace',
      status: 'demo',
      statusLabel: 'Offline Demo UI',
      summary: 'Static browser workbench with strict CSP (connect-src none), simulated agent runs, and offline policy/skill inspectors.',
      commands: ['Open apps/crew_workspace/index.html locally'],
      viewTarget: 'workspace'
    },
    {
      id: 'employee_preview',
      title: 'Employee Preview & Scenario Runner',
      group: 'Experience',
      repoPath: 'apps/employee_preview',
      status: 'cli',
      statusLabel: 'Python CLI / Tkinter',
      summary: 'Offline Tkinter preview and headless scenario runner covering 5 normal-mode and 16 browser-fixture scenarios.',
      commands: [
        'python -B -m apps.employee_preview --demo',
        'python -B -m apps.employee_preview --scenario all --json'
      ],
      viewTarget: 'isolation'
    },
    {
      id: 'preview_readiness',
      title: 'First-Run Readiness Screen',
      group: 'Experience',
      repoPath: 'apps/preview_readiness',
      status: 'cli',
      statusLabel: 'Python CLI / Inert Fixture',
      summary: 'Read-only first-launch readiness screen backed by inert-first-run-v1 fixture; never grants consent or loads weights.',
      commands: [
        'python -B -m apps.preview_readiness --demo',
        'python -B -m apps.preview_readiness --demo --json'
      ],
      viewTarget: 'readiness'
    },
    {
      id: 'employee_preview_bundle',
      title: 'Employee Preview Bundle Builder',
      group: 'Qualification',
      repoPath: 'tools/employee_preview_bundle',
      status: 'cli',
      statusLabel: 'Python CLI Tool',
      summary: 'Packages offline employee preview assets into a reproducible local tester bundle.',
      commands: ['python -B -m tools.employee_preview_bundle --help'],
      viewTarget: 'portable'
    },
    {
      id: 'employee_preview_bundle_verify',
      title: 'Preview Bundle Verifier',
      group: 'Qualification',
      repoPath: 'tools/employee_preview_bundle/verify',
      status: 'cli',
      statusLabel: 'Python CLI Tool',
      summary: 'Verifies offline preview bundle integrity and expected manifest structure.',
      commands: ['python -B -m tools.employee_preview_bundle.verify --help'],
      viewTarget: 'portable'
    },
    {
      id: 'preview_tester_launch',
      title: 'Preview Tester Launcher',
      group: 'Qualification',
      repoPath: 'tools/preview_tester_launch',
      status: 'cli',
      statusLabel: 'Python CLI Tool',
      summary: 'Launches packaged offline preview builds for tester evaluation.',
      commands: ['python -B -m tools.preview_tester_launch --help'],
      viewTarget: 'portable'
    },
    {
      id: 'portable_tester_stage',
      title: 'Portable Tester Staging',
      group: 'Qualification',
      repoPath: 'tools/portable_tester_stage',
      status: 'cli',
      statusLabel: 'Python CLI Tool',
      summary: 'Stages portable offline tester directories for disconnected reference machines.',
      commands: ['python -B -m tools.portable_tester_stage --help'],
      viewTarget: 'portable'
    },
    {
      id: 'portable_tester_diagnostics',
      title: 'Portable Tester Diagnostics',
      group: 'Qualification',
      repoPath: 'tools/portable_tester_diagnostics',
      status: 'cli',
      statusLabel: 'Python CLI Tool',
      summary: 'Collects sanitized local environment diagnostics without network access or secret leakage.',
      commands: ['python -B -m tools.portable_tester_diagnostics --help'],
      viewTarget: 'portable'
    },
    {
      id: 'model_startup_check',
      title: 'Model Manifest Startup Check',
      group: 'Inference',
      repoPath: 'workstreams/inference/model_startup_check.py',
      status: 'connected',
      statusLabel: 'Implemented (Fail-Closed CLI)',
      summary: 'Verifies release-pinned manifest SHA-256 and local model digest offline; DEFAULT_RELEASE_CONFIG.manifest_sha256 is None so Start stays blocked.',
      commands: ['python -B -m workstreams.inference.model_startup_check --help'],
      viewTarget: 'models'
    },
    {
      id: 'workstream_integration',
      title: 'Workstream Integration Harness',
      group: 'Integration',
      repoPath: 'workstreams/integration',
      status: 'in_progress',
      statusLabel: 'Partial (in progress)',
      summary: 'Cross-workstream contracts and integration wiring; full end-to-end chat-to-broker loop is not yet connected.',
      commands: [],
      viewTarget: 'settings'
    },
    {
      id: 'browser_fixture_adapter',
      title: 'Browser Fixture Adapter',
      group: 'Isolation',
      repoPath: 'workstreams/isolation/browser_fixture_adapter',
      status: 'cli',
      statusLabel: 'Python CLI / Fixture Bridge',
      summary: 'Isolated local browser fixture bridge with single-target scoping, read-back verification, and fault-injection scenarios.',
      commands: ['python -B -m apps.employee_preview --browser-fixture --scenario all --json'],
      viewTarget: 'isolation'
    },
    {
      id: 'embedded_gemma_runtime',
      title: 'Embedded Gemma E2B Inference Runtime',
      group: 'Inference',
      repoPath: 'workstreams/inference',
      status: 'unavailable',
      statusLabel: 'Unbuilt (in progress)',
      summary: 'Embedded CPU inference library reading pinned Gemma E2B weights from disk is not yet integrated; no live LLM generation exists.',
      commands: [],
      viewTarget: 'models'
    },
    {
      id: 'disposable_os_guest',
      title: 'Disposable OS Guest & Native App Fixtures',
      group: 'Isolation',
      repoPath: 'workstreams/isolation',
      status: 'in_progress',
      statusLabel: 'Stubbed (in progress)',
      summary: 'Headless disconnected guest VM/container and native desktop app fixtures are not yet provisioned for host-isolated execution.',
      commands: [],
      viewTarget: 'isolation'
    },
    {
      id: 'skills_recorder_replay',
      title: 'Skill Recorder & Replay Engine',
      group: 'Skills',
      repoPath: 'workstreams/skills',
      status: 'unavailable',
      statusLabel: 'Unbuilt (in progress)',
      summary: 'Consented event recorder, pause/stop controls, dry-run executor, and versioned skill replay engine are not yet built.',
      commands: [],
      viewTarget: 'skills'
    },
    {
      id: 'pipe_broker_observer',
      title: 'OS Pipe Policy Broker & Admin Observer',
      group: 'Experience',
      repoPath: 'workstreams/experience',
      status: 'unavailable',
      statusLabel: 'Unbuilt (in progress)',
      summary: 'Access-controlled OS pipe policy broker, role-separated admin settings, and opt-in view-only observer are not yet built.',
      commands: [],
      viewTarget: 'settings'
    },
    {
      id: 'qualification_distribution',
      title: 'Signed Distribution, SBOM & Rollback',
      group: 'Qualification',
      repoPath: 'workstreams/qualification',
      status: 'in_progress',
      statusLabel: 'Partial (in progress)',
      summary: 'SBOM generation, cryptographic bundle signing, license inventory, and clean-machine upgrade/rollback remain in progress.',
      commands: [],
      viewTarget: 'portable'
    }
  ];

  var BROWSER_SCENARIOS = {
    normalDemo: [
      {
        id: 'normal-mode-blocked',
        title: 'Normal mode blocked on unpinned config',
        category: 'Startup Gate',
        note: 'Verifies DEFAULT_RELEASE_CONFIG keeps Play blocked with 0 queued steps even after consent.'
      },
      {
        id: 'normal-completion',
        title: 'Normal demo completion',
        category: 'Lifecycle',
        note: 'Verifies synthetic demo run progresses through all steps to completion.'
      },
      {
        id: 'revoke-during-wait',
        title: 'Consent revoked during wait',
        category: 'Consent',
        note: 'Verifies revoking consent mid-wait halts queued steps without further dispatch.'
      },
      {
        id: 'withheld-stop-ack',
        title: 'Withheld stop acknowledgment',
        category: 'Stop Control',
        note: 'Verifies UI stays in pending stop-requested state until halt is acknowledged.'
      },
      {
        id: 'window-close-cancels',
        title: 'Window close cancels active run',
        category: 'Stop Control',
        note: 'Verifies closing the preview window cancels pending work cleanly.'
      }
    ],
    browserFixture: [
      {
        id: 'browser-missing-backend',
        title: 'Missing browser backend',
        category: 'Fail-Closed',
        note: 'Fails closed when no Playwright or local browser executable is available.'
      },
      {
        id: 'browser-consent-denied',
        title: 'Consent denied',
        category: 'Consent',
        note: 'Blocks dispatch when explicit session consent is not granted.'
      },
      {
        id: 'browser-stop-before-dispatch',
        title: 'Stop before dispatch',
        category: 'Stop Control',
        note: 'Cancels cleanly before any browser write is dispatched.'
      },
      {
        id: 'browser-stop-after-dispatch',
        title: 'Stop after dispatch',
        category: 'Stop Control',
        note: 'Records stop request after dispatch without claiming unverified rollback.'
      },
      {
        id: 'browser-pause-stop-before-dispatch',
        title: 'Pause then stop before dispatch',
        category: 'Stop Control',
        note: 'Pauses prior to dispatch and honors subsequent stop request.'
      },
      {
        id: 'browser-pause-revoke-before-dispatch',
        title: 'Pause then revoke consent before dispatch',
        category: 'Consent',
        note: 'Revoking consent while paused prevents any target write.'
      },
      {
        id: 'browser-dispatch-then-stop',
        title: 'Dispatch then immediate stop',
        category: 'Stop Control',
        note: 'Exercises concurrent stop signal while fill action is in flight.'
      },
      {
        id: 'browser-verified-flow',
        title: 'Verified browser fixture flow',
        category: 'Happy Path',
        note: 'Loads local fixture, fills approved target only, reads back target and sibling unchanged.'
      },
      {
        id: 'browser-window-close',
        title: 'Window close during browser session',
        category: 'Lifecycle',
        note: 'Closes session and cleans up resources when window closes.'
      },
      {
        id: 'browser-live-probe',
        title: 'Live browser prerequisite probe',
        category: 'Diagnostics',
        note: 'Probes local browser availability without falling back to fake sessions.'
      },
      {
        id: 'browser-disconnect-before-dispatch',
        title: 'Disconnect before dispatch',
        category: 'Fault Injection',
        note: 'Handles browser disconnect before target count/dispatch cleanly.'
      },
      {
        id: 'browser-write-sent-result-unknown',
        title: 'Write sent, read-back unknown',
        category: 'Fault Injection',
        note: 'Reports unknown outcome when disconnect occurs between write and read-back.'
      },
      {
        id: 'browser-dispatch-unconfirmed',
        title: 'Dispatch unconfirmed',
        category: 'Fault Injection',
        note: 'Surfaces unconfirmed dispatch error instead of assuming write succeeded.'
      },
      {
        id: 'browser-readback-ok-cleanup-failed',
        title: 'Read-back OK, cleanup failed',
        category: 'Fault Injection',
        note: 'Flags failed session teardown even when target read-back succeeded.'
      },
      {
        id: 'browser-worker-vanishes-after-claim',
        title: 'Worker vanishes after claim',
        category: 'Fault Injection',
        note: 'Handles worker loss after run claim without hanging or faking completion.'
      },
      {
        id: 'browser-success-code-missing-readback',
        title: 'Success code with missing read-back',
        category: 'Fault Injection',
        note: 'Rejects unverified success when read-back evidence is absent.'
      }
    ]
  };

  var SAMPLE_SKILLS = [
    {
      id: 'skill-sample-invoice-ref',
      name: 'Fill Approved Reference Field',
      version: '1.0.0',
      scope: 'local-browser-fixture',
      status: 'demo_sample',
      purpose: 'Declaratively enter a synthetic reference code into the approved target input without touching sibling controls.',
      parameters: ['reference_code'],
      preconditions: ['Explicit session consent granted', 'Local fixture page loaded', 'Approved target count == 1'],
      targetRole: 'textbox',
      targetName: 'Approved Reference Input',
      boundedWaitMs: 3000,
      action: 'fill_text',
      verification: 'Read back Approved Reference Input value equals reference_code and sibling control remains unchanged.',
      requireConfirmation: true,
      excludePasswords: true
    },
    {
      id: 'skill-sample-status-select',
      name: 'Select Offline Review Status',
      version: '1.0.0',
      scope: 'local-browser-fixture',
      status: 'demo_sample',
      purpose: 'Choose a review status option in an isolated local form and confirm selection via accessibility read-back.',
      parameters: ['status_option'],
      preconditions: ['Explicit session consent granted', 'Status combobox visible and enabled'],
      targetRole: 'combobox',
      targetName: 'Review Status',
      boundedWaitMs: 2500,
      action: 'select_option',
      verification: 'Read back Review Status selected value matches status_option.',
      requireConfirmation: true,
      excludePasswords: true
    },
    {
      id: 'skill-sample-submit-confirm',
      name: 'Confirm & Submit Local Draft',
      version: '1.0.0',
      scope: 'local-browser-fixture',
      status: 'demo_sample',
      purpose: 'Wait for draft readiness, request explicit user confirmation, and trigger the local submit button.',
      parameters: [],
      preconditions: ['All required fields verified', 'Explicit user confirmation obtained'],
      targetRole: 'button',
      targetName: 'Submit Local Draft',
      boundedWaitMs: 5000,
      action: 'click_target',
      verification: 'Read back confirmation banner text indicating local draft saved.',
      requireConfirmation: true,
      excludePasswords: true
    }
  ];

  var ALLOWED_SKILL_ACTIONS = [
    'focus_field',
    'fill_text',
    'select_option',
    'click_target',
    'wait_ready',
    'read_back'
  ];

  var FORBIDDEN_SKILL_MARKERS = [
    '<' + 'script',
    'java' + 'script:',
    'ev' + 'al(',
    'powershell',
    'cmd.exe',
    'bash ',
    'ht' + 'tp://',
    'ht' + 'tps://',
    'fetch('
  ];

  function collectStrings(value, out) {
    if (typeof value === 'string') {
      out.push(value);
      return;
    }
    if (Array.isArray(value)) {
      for (var i = 0; i < value.length; i += 1) {
        collectStrings(value[i], out);
      }
      return;
    }
    if (value && typeof value === 'object') {
      var keys = Object.keys(value);
      for (var j = 0; j < keys.length; j += 1) {
        collectStrings(value[keys[j]], out);
      }
    }
  }

  function validateDeclarativeSkill(draft) {
    var errors = [];
    var warnings = [];

    if (!draft || typeof draft !== 'object' || Array.isArray(draft)) {
      return {
        valid: false,
        errors: ['Skill draft must be a JSON object.'],
        warnings: [],
        normalized: null
      };
    }

    var name = typeof draft.name === 'string' ? draft.name.trim() : '';
    var version = typeof draft.version === 'string' ? draft.version.trim() : '';
    var scope = typeof draft.scope === 'string' ? draft.scope.trim() : '';
    var targetRole = typeof draft.targetRole === 'string' ? draft.targetRole.trim() : '';
    var targetName = typeof draft.targetName === 'string' ? draft.targetName.trim() : '';
    var action = typeof draft.action === 'string' ? draft.action.trim() : '';
    var verification = typeof draft.verification === 'string' ? draft.verification.trim() : '';
    var purpose = typeof draft.purpose === 'string' ? draft.purpose.trim() : '';

    if (!name) {
      errors.push('Skill name is required.');
    }
    if (!version) {
      errors.push('Skill version is required (e.g. 1.0.0).');
    }
    if (!scope) {
      errors.push('Skill scope is required (named local app or fixture).');
    }
    if (!targetRole || !targetName) {
      errors.push('Both targetRole and targetName are required for unambiguous grounding.');
    }
    if (!verification) {
      errors.push('Verification read-back description is required.');
    }

    if (ALLOWED_SKILL_ACTIONS.indexOf(action) === -1) {
      errors.push(
        'Action "' + (action || '(empty)') + '" is not in the allowlisted declarative set: ' +
        ALLOWED_SKILL_ACTIONS.join(', ') + '.'
      );
    }

    if (draft.excludePasswords !== true) {
      errors.push('excludePasswords must be true; password fields cannot be recorded or replayed.');
    }

    if (draft.requireConfirmation !== true) {
      warnings.push('requireConfirmation is recommended to stay true for consequential actions.');
    }

    var rawWait = Number(draft.boundedWaitMs);
    var clampedWait = 3000;
    if (!isFinite(rawWait)) {
      errors.push('boundedWaitMs must be a finite number between 100 and 30000.');
    } else {
      clampedWait = Math.min(30000, Math.max(100, Math.round(rawWait)));
      if (rawWait < 100 || rawWait > 30000) {
        errors.push('boundedWaitMs (' + rawWait + ') must be within 100..30000 ms (clamped to ' + clampedWait + ').');
      }
    }

    var allStrings = [];
    collectStrings(draft, allStrings);
    var combinedLower = allStrings.join('\n').toLowerCase();
    for (var m = 0; m < FORBIDDEN_SKILL_MARKERS.length; m += 1) {
      var marker = FORBIDDEN_SKILL_MARKERS[m];
      if (combinedLower.indexOf(marker) !== -1) {
        errors.push('Executable script or network marker "' + marker + '" is forbidden in declarative skills.');
      }
    }

    var normalized = {
      id: typeof draft.id === 'string' && draft.id.trim() ? draft.id.trim() : 'draft-skill',
      name: name,
      version: version,
      scope: scope,
      status: 'demo_sample',
      purpose: purpose,
      parameters: Array.isArray(draft.parameters) ? draft.parameters.slice() : [],
      preconditions: Array.isArray(draft.preconditions) ? draft.preconditions.slice() : [],
      targetRole: targetRole,
      targetName: targetName,
      boundedWaitMs: clampedWait,
      action: action,
      verification: verification,
      requireConfirmation: draft.requireConfirmation === true,
      excludePasswords: draft.excludePasswords === true
    };

    return {
      valid: errors.length === 0,
      errors: errors,
      warnings: warnings,
      normalized: normalized
    };
  }

  var SHA256_HEX_RE = /^[0-9a-fA-F]{64}$/;

  function isSafeSingleSegmentFilename(rawName) {
    if (typeof rawName !== 'string' || !rawName.trim()) {
      return false;
    }
    if (rawName !== rawName.trim()) {
      return false;
    }
    if (rawName === '.' || rawName === '..') {
      return false;
    }
    if (rawName.indexOf('/') !== -1 || rawName.indexOf('\\') !== -1 || rawName.indexOf(':') !== -1) {
      return false;
    }
    if (rawName.indexOf('..') !== -1) {
      return false;
    }
    return true;
  }

  function validateManifestPolicy(pinHex, manifestJsonText, simulationMode) {
    var policyNote = 'UI policy-shape check only: never loads model weights and never modifies DEFAULT_RELEASE_CONFIG.';
    var modeNote = simulationMode
      ? ' Simulation mode active (does not validate Normal mode startup).'
      : '';

    if (typeof pinHex !== 'string' || !pinHex.trim()) {
      return {
        ok: false,
        code: 'manifest_pin_missing',
        reason: 'Trusted manifest SHA-256 pin is missing from the release configuration. Start stays disabled. ' + policyNote + modeNote,
        parsedManifest: null
      };
    }

    var trimmedPin = pinHex.trim();
    if (!SHA256_HEX_RE.test(trimmedPin)) {
      return {
        ok: false,
        code: 'manifest_pin_invalid',
        reason: 'Trusted manifest SHA-256 pin must be exactly 64 hexadecimal characters. Start stays disabled. ' + policyNote + modeNote,
        parsedManifest: null
      };
    }

    if (typeof manifestJsonText !== 'string' || !manifestJsonText.trim()) {
      return {
        ok: false,
        code: 'manifest_invalid',
        reason: 'Manifest JSON text is empty. ' + policyNote + modeNote,
        parsedManifest: null
      };
    }

    var parsed;
    try {
      parsed = JSON.parse(manifestJsonText);
    } catch (err) {
      return {
        ok: false,
        code: 'manifest_invalid',
        reason: 'Manifest JSON is malformed and could not be parsed. ' + policyNote + modeNote,
        parsedManifest: null
      };
    }

    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      return {
        ok: false,
        code: 'manifest_invalid',
        reason: 'Manifest JSON must be a top-level object. ' + policyNote + modeNote,
        parsedManifest: null
      };
    }

    if (typeof parsed.sha256 !== 'string' || !SHA256_HEX_RE.test(parsed.sha256)) {
      return {
        ok: false,
        code: 'manifest_invalid',
        reason: 'Manifest "sha256" field must be a 64-character hex digest. ' + policyNote + modeNote,
        parsedManifest: null
      };
    }

    if (Object.prototype.hasOwnProperty.call(parsed, 'size_bytes') && parsed.size_bytes !== null) {
      if (typeof parsed.size_bytes !== 'number' || !Number.isInteger(parsed.size_bytes) || parsed.size_bytes < 0) {
        return {
          ok: false,
          code: 'manifest_invalid',
          reason: 'Manifest "size_bytes" field must be a non-negative integer when provided. ' + policyNote + modeNote,
          parsedManifest: null
        };
      }
    }

    if (!isSafeSingleSegmentFilename(parsed.file)) {
      return {
        ok: false,
        code: 'manifest_invalid',
        reason: 'Manifest "file" must be a safe single-segment filename with no "/", "\\", ":", or "..". ' + policyNote + modeNote,
        parsedManifest: null
      };
    }

    return {
      ok: true,
      code: 'policy_shape_valid',
      reason: 'Pin and manifest JSON shape passed offline policy checks (weights not hashed or loaded in browser). ' + policyNote + modeNote,
      parsedManifest: {
        file: parsed.file,
        sha256: parsed.sha256.toLowerCase(),
        size_bytes: Object.prototype.hasOwnProperty.call(parsed, 'size_bytes') ? parsed.size_bytes : null
      }
    };
  }

  function buildOfflineChatReply(agentName, userText) {
    var safeAgent = 'Coder';
    for (var i = 0; i < AGENTS.length; i += 1) {
      if (AGENTS[i].name.toLowerCase() === String(agentName || '').trim().toLowerCase()) {
        safeAgent = AGENTS[i].name;
        break;
      }
    }

    var q = typeof userText === 'string' ? userText.trim().toLowerCase() : '';
    var baseDisclaimer =
      'Offline deterministic response (not live LLM generation): local Gemma E2B inference is unverified/unavailable ' +
      '(DEFAULT_RELEASE_CONFIG.manifest_sha256 = None, browser CSP connect-src \'none\').';

    if (q.indexOf('model') !== -1 || q.indexOf('manifest') !== -1 || q.indexOf('sha') !== -1 || q.indexOf('gemma') !== -1 || q.indexOf('pin') !== -1) {
      return {
        agent: safeAgent,
        text: baseDisclaimer + ' Open Models to test manifest policy shape offline, or run the startup check CLI against a local manifest.',
        suggestedView: 'models',
        suggestedCommands: [
          'python -B -m workstreams.inference.model_startup_check --help',
          'python -B -m apps.employee_preview --scenario normal-mode-blocked --json'
        ]
      };
    }

    if (q.indexOf('ready') !== -1 || q.indexOf('readiness') !== -1 || q.indexOf('consent') !== -1 || q.indexOf('first') !== -1) {
      return {
        agent: safeAgent,
        text: baseDisclaimer + ' Open Readiness to inspect the inert-first-run-v1 fixture and consent/stop invariants.',
        suggestedView: 'readiness',
        suggestedCommands: [
          'python -B -m apps.preview_readiness --demo',
          'python -B -m apps.preview_readiness --demo --json'
        ]
      };
    }

    if (q.indexOf('create') !== -1 || q.indexOf('draft') !== -1 || q.indexOf('validate') !== -1) {
      return {
        agent: safeAgent,
        text: baseDisclaimer + ' Open Skill Creator to validate a declarative skill draft (no executable scripts or network calls allowed).',
        suggestedView: 'skill-creator',
        suggestedCommands: []
      };
    }

    if (q.indexOf('skill') !== -1 || q.indexOf('record') !== -1 || q.indexOf('replay') !== -1) {
      return {
        agent: safeAgent,
        text: baseDisclaimer + ' Open Skills to inspect the 3 read-only declarative sample skills; the recorder/replay engine itself is still unbuilt.',
        suggestedView: 'skills',
        suggestedCommands: []
      };
    }

    if (q.indexOf('browser') !== -1 || q.indexOf('isolat') !== -1 || q.indexOf('scenario') !== -1 || q.indexOf('guest') !== -1) {
      return {
        agent: safeAgent,
        text: baseDisclaimer + ' Open Isolation & Scenarios to review all 5 normal demo and 16 browser-fixture scenarios.',
        suggestedView: 'isolation',
        suggestedCommands: [
          'python -B -m apps.employee_preview --scenario all --json',
          'python -B -m apps.employee_preview --browser-fixture --scenario all --json'
        ]
      };
    }

    if (q.indexOf('portable') !== -1 || q.indexOf('bundle') !== -1 || q.indexOf('stage') !== -1 || q.indexOf('diag') !== -1) {
      return {
        agent: safeAgent,
        text: baseDisclaimer + ' Open Portable Tester to inspect bundle, verify, launch, staging, and diagnostics CLI tools.',
        suggestedView: 'portable',
        suggestedCommands: [
          'python -B -m tools.portable_tester_stage --help',
          'python -B -m tools.portable_tester_diagnostics --help'
        ]
      };
    }

    if (q.indexOf('setting') !== -1 || q.indexOf('gate') !== -1 || q.indexOf('gap') !== -1 || q.indexOf('pipe') !== -1 || q.indexOf('observer') !== -1) {
      return {
        agent: safeAgent,
        text: baseDisclaimer + ' Open Settings & Gaps to review the 6 milestone gates, policy boundaries, and remaining unbuilt workstreams.',
        suggestedView: 'settings',
        suggestedCommands: [
          'python -B -m apps.preview_readiness --demo --json'
        ]
      };
    }

    return {
      agent: safeAgent,
      text: baseDisclaimer + ' Use Workspace for simulated agent runs, or jump to Readiness, Models, Isolation, Skills, or Portable Tester.',
      suggestedView: 'workspace',
      suggestedCommands: [
        'python -B -m apps.preview_readiness --demo',
        'python -B -m apps.employee_preview --demo'
      ]
    };
  }

  var REMAINING_GAPS = [
    {
      id: 'gap-gemma-runtime',
      title: 'Embedded Gemma E2B CPU inference runtime',
      status: 'in_progress',
      detail: 'No embedded inference library or pinned Gemma E2B weights are wired yet; DEFAULT_RELEASE_CONFIG.manifest_sha256 remains None.'
    },
    {
      id: 'gap-os-guest',
      title: 'Disposable disconnected OS guest & native app fixtures',
      status: 'in_progress',
      detail: 'Headless guest VM/container isolation and native desktop app fixtures are not yet provisioned.'
    },
    {
      id: 'gap-pipe-broker',
      title: 'Access-controlled OS pipe policy broker & admin observer',
      status: 'in_progress',
      detail: 'OS pipe transport, role-separated admin settings, and view-only opt-in observer are not yet built.'
    },
    {
      id: 'gap-skills-engine',
      title: 'Consented skill recorder, dry-run, and replay engine',
      status: 'in_progress',
      detail: 'Only declarative sample schemas and offline validation exist; live recording and replay execution remain unbuilt.'
    },
    {
      id: 'gap-signed-distribution',
      title: 'Signed offline bundle, SBOM, and clean-machine rollback',
      status: 'in_progress',
      detail: 'Staging and diagnostics tools exist, but cryptographic signing, SBOM, and clean-machine upgrade/uninstall verification are incomplete.'
    }
  ];

  global.WorkbenchData = {
    DEFAULT_DISPLAY_NAME: DEFAULT_DISPLAY_NAME,
    TIME_GREETINGS: TIME_GREETINGS,
    getTimeBucket: getTimeBucket,
    pickGreeting: pickGreeting,
    AGENTS: AGENTS,
    READINESS_FIXTURE: READINESS_FIXTURE,
    MILESTONE_GATES: MILESTONE_GATES,
    CAPABILITY_INVENTORY: CAPABILITY_INVENTORY,
    BROWSER_SCENARIOS: BROWSER_SCENARIOS,
    SAMPLE_SKILLS: SAMPLE_SKILLS,
    validateDeclarativeSkill: validateDeclarativeSkill,
    validateManifestPolicy: validateManifestPolicy,
    buildOfflineChatReply: buildOfflineChatReply,
    REMAINING_GAPS: REMAINING_GAPS
  };
})(typeof window !== 'undefined' ? window : globalThis);
