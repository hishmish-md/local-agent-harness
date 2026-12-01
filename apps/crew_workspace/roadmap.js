(function () {
  'use strict';

  var STATUS_LABEL = '(in progress)';
  var READ_ONLY_DISCLAIMER =
    'Read-only roadmap reference. No controls are active, no data is written, and no network requests occur.';

  var DESTINATIONS = [
    {
      id: 'observer-consent',
      title: 'Observer & Consent',
      status: STATUS_LABEL,
      gate: 'Gate 4 — Feature complete (experience + skills) & Roles/Observation',
      workstream: 'workstreams/experience · apps/employee_preview',
      summary:
        'Local admin observation is separate, visible, opt-in, and view-only with immediate pipe revocation; observation and recording start only after informed employee consent.',
      currentCapabilities: [
        'apps/preview_readiness and apps/employee_preview provide offline readiness checks and static preview surfaces.',
        'apps/crew_workspace includes a declarative skill draft validator with explicit confirmation and password-exclusion flags.',
        'No live admin observer pipe or runtime consent broker is active in this static workbench.'
      ],
      blockers: [
        'Access-controlled OS pipe and policy broker for opt-in, view-only guest observation.',
        'Visible on-screen observer indicator and immediate pipe revocation handler.',
        'Role separation enforcing that employee accounts cannot modify admin observation settings.'
      ],
      acceptanceCriteria: [
        'Observer is off by default; employee cannot change admin settings.',
        'Local authorized view shows only the guest with a visible indicator, rejects input, and terminates on revoke.',
        'Audit logs contain no field values; refusing consent creates zero events or files.'
      ]
    },
    {
      id: 'recording-replay',
      title: 'Recording & Replay',
      status: STATUS_LABEL,
      gate: 'Gate 4 — Feature complete (experience + skills) & Skill lifecycle',
      workstream: 'workstreams/skills · apps/crew_workspace',
      summary:
        'Consent-gated recording converts observed events into a versioned, editable declarative skill (parameters, preconditions, target, bounded wait, action, verification, confirmation) without generating executable scripts.',
      currentCapabilities: [
        'apps/crew_workspace provides an offline declarative skill draft editor and validator with local-only draft inspection.',
        'workstreams/isolation/browser_fixture_adapter exists as a fixture adapter for isolated browser testing.',
        'Live browser event recording, dry-run execution, and approved skill replay are not yet wired.'
      ],
      blockers: [
        'Scoped consent prompt naming apps, duration, and purpose with pause, stop, and password-field exclusion.',
        'Event-to-declarative-skill converter that discards unapproved drafts and encrypts saved local data per user.',
        'Dry-run harness and explicit approval workflow before any skill can be enabled for replay.'
      ],
      acceptanceCriteria: [
        'Grant scoped consent, enter synthetic secret, pause/resume, stop, edit selector/wait, dry run, approve, and replay with zero secrets in artifacts.',
        'Refusing consent produces no events or files; revoking mid-recording, crashing, or deleting prevents automatic resume or retained unapproved recordings.',
        'Never generate executable scripts; require review, dry run, and approval before enablement.'
      ]
    },
    {
      id: 'qualification-release',
      title: 'Qualification & Release',
      status: STATUS_LABEL,
      gate: 'Gate 5 & Gate 6 — Offline candidate & Release decision',
      workstream: 'workstreams/qualification · tools/employee_preview_bundle',
      summary:
        'Independent qualification pins toolchain, dependencies, weights, and guest image by digest, generates SBOM and signed offline bundles, and records pass/fail evidence across every acceptance gate.',
      currentCapabilities: [
        'tools/employee_preview_bundle, verify, and portable_tester_* scripts package and verify offline preview packs.',
        'apps/preview_readiness provides local readiness check definitions.',
        'Portable packs currently emit an unsigned INVENTORY.json; full SBOM, bundle signing, and full-matrix qualification runs are pending.'
      ],
      blockers: [
        'Pinning toolchain, dependencies, model weights, and guest image by cryptographic digest with SBOM and license inventory.',
        'Cryptographic bundle signing and repository/history scan for secrets or non-synthetic artifacts.',
        'Clean disconnected reference-machine verification attaching command, machine config, fixture seed, expected/actual, and pass/fail per gate.'
      ],
      acceptanceCriteria: [
        'Cold install, launch, chat, execute, observe, record, update, and uninstall with NIC disabled produce zero network or loopback attempts.',
        'Each supported fixture passes all state assertions at least ten times and meets signed kickoff latency and RAM budgets.',
        'Any critical privacy, isolation, or offline failure blocks release; tampered bundles are rejected.'
      ]
    },
    {
      id: 'runtime-settings',
      title: 'Runtime Settings (Context & Pace)',
      status: STATUS_LABEL,
      gate: 'Gate 3 & Gate 4 — Vertical slice & Feature complete',
      workstream: 'workstreams/inference · workstreams/experience',
      summary:
        'Role-separated runtime settings govern context token budgets, output and policy reservations, bounded readiness waits, and slow/fast execution pace presets for embedded local inference.',
      currentCapabilities: [
        'workstreams/inference/model_startup_check.py validates local model startup preconditions offline.',
        'apps/crew_workspace includes a static model manifest SHA-256 pin checker and local appearance preferences.',
        'Live embedded Gemma E2B context budgeting, readiness-wait polling, and pace-preset enforcement are not yet integrated.'
      ],
      blockers: [
        'Role-separated configuration store enforcing employee vs. admin boundaries and rejecting out-of-range caps.',
        'Context budget manager reserving output and policy space and compacting or asking instead of dropping consent.',
        'Bounded readiness-wait loop and slow/fast pace controller with immediate cancellation support.'
      ],
      acceptanceCriteria: [
        'Set two supported caps, reject out-of-range values, exhaust budget, and preserve output, policy, and consent.',
        'Inject ready delays of 0, 2, and 8 seconds plus never-ready at slow/fast pace: act exactly once after readiness or time out cleanly.',
        'Cancel while waiting and verify no later action occurs; missing or corrupt weights produce a local error with no download.'
      ]
    },
    {
      id: 'vision',
      title: 'Vision',
      status: STATUS_LABEL,
      gate: 'Gate 4 — Feature complete (optional vision)',
      workstream: 'workstreams/isolation · workstreams/inference',
      summary:
        'Optional vision grounding supplements the default bounded accessibility/DOM tree only when policy and explicit session permission allow it, using a redacted guest region without persisting pixels by default.',
      currentCapabilities: [
        'workstreams/isolation/browser_fixture_adapter supports structured local browser fixture grounding.',
        'apps/crew_workspace models isolation boundaries and scenario checks offline.',
        'Redacted guest region capture, policy-gated vision permission, and image-only grounding are not yet built.'
      ],
      blockers: [
        'Policy check and explicit per-session employee permission gate for optional vision.',
        'Guest-only redacted region capture pipeline that never persists pixels by default.',
        'Immediate capture-stop enforcement upon session permission revocation.'
      ],
      acceptanceCriteria: [
        'Structured-only tasks pass with zero screenshots; ambiguous targets trigger clarification and no click.',
        'With separate consent, enable image-only fixture, then revoke and verify capture stops immediately.',
        'Guest cannot access host screen, host sentinel, clipboard, or another session.'
      ]
    },
    {
      id: 'rollback',
      title: 'Rollback & Updates',
      status: STATUS_LABEL,
      gate: 'Gate 4 & Gate 6 — Skill rollback & Signed offline updates',
      workstream: 'workstreams/qualification · tools/employee_preview_bundle',
      summary:
        'Supports versioned skill rollback and manually imported, signed offline application updates with clean rollback on regression and documented user-data keep/delete choices on uninstall.',
      currentCapabilities: [
        'tools/employee_preview_bundle and portable_tester_* exercise offline bundle packaging and verification.',
        'apps/crew_workspace tracks declarative skill version fields in static drafts.',
        'Signed update import, rollback image switching, and skill version rollback are not yet implemented.'
      ],
      blockers: [
        'Signed offline update media verifier that rejects tampered or unsigned bundles.',
        'Approved rollback image and skill version history mechanism to restore prior working state on regression.',
        'Clean upgrade/uninstall flow on disconnected Windows hardware with documented keep/delete user-data choice.'
      ],
      acceptanceCriteria: [
        'Repeat clean install from signed media without developer tools; reject any tampered bundle.',
        'Upgrade with an existing approved skill, roll back, and run the skill again successfully.',
        'Uninstall removes the application and honors the documented keep/delete choice for local user data; zero silent online channels.'
      ]
    }
  ];

  var ICON_PATHS = {
    'observer-consent': [
      { tag: 'path', attrs: { d: 'M2 12s3.5-6 10-6 10 6 10 6-3.5 6-10 6-10-6-10-6z' } },
      { tag: 'circle', attrs: { cx: '12', cy: '12', r: '2.5' } }
    ],
    'recording-replay': [
      { tag: 'circle', attrs: { cx: '12', cy: '12', r: '8' } },
      { tag: 'polygon', attrs: { points: '10,8.5 16,12 10,15.5' } }
    ],
    'qualification-release': [
      { tag: 'path', attrs: { d: 'M12 3l7 3v5c0 4.5-3 7.8-7 9-4-1.2-7-4.5-7-9V6z' } },
      { tag: 'path', attrs: { d: 'M9 12l2 2 4-4' } }
    ],
    'runtime-settings': [
      { tag: 'path', attrs: { d: 'M4 7h16M4 12h16M4 17h16' } },
      { tag: 'circle', attrs: { cx: '9', cy: '7', r: '2' } },
      { tag: 'circle', attrs: { cx: '15', cy: '12', r: '2' } },
      { tag: 'circle', attrs: { cx: '11', cy: '17', r: '2' } }
    ],
    vision: [
      { tag: 'rect', attrs: { x: '3', y: '5', width: '18', height: '14', rx: '2' } },
      { tag: 'circle', attrs: { cx: '12', cy: '12', r: '3' } }
    ],
    rollback: [
      { tag: 'path', attrs: { d: 'M3 12a9 9 0 1 0 3-6.7L3 8' } },
      { tag: 'path', attrs: { d: 'M3 3v5h5' } }
    ]
  };

  function deepFreeze(value) {
    if (!value || typeof value !== 'object') {
      return value;
    }
    var keys = Object.keys(value);
    for (var i = 0; i < keys.length; i += 1) {
      deepFreeze(value[keys[i]]);
    }
    return Object.freeze(value);
  }

  function cloneDestination(item) {
    return Object.freeze({
      id: item.id,
      title: item.title,
      status: item.status,
      gate: item.gate,
      workstream: item.workstream,
      summary: item.summary,
      currentCapabilities: Object.freeze(item.currentCapabilities.slice()),
      blockers: Object.freeze(item.blockers.slice()),
      acceptanceCriteria: Object.freeze(item.acceptanceCriteria.slice())
    });
  }

  var FROZEN_DESTINATIONS = Object.freeze(DESTINATIONS.map(cloneDestination));

  function findDestination(id) {
    for (var i = 0; i < FROZEN_DESTINATIONS.length; i += 1) {
      if (FROZEN_DESTINATIONS[i].id === id) {
        return FROZEN_DESTINATIONS[i];
      }
    }
    return null;
  }

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) {
      node.className = className;
    }
    if (typeof text === 'string') {
      node.textContent = text;
    }
    return node;
  }

  function createNavIcon(id) {
    var svgNS = 'http://www.w3.org/2000/svg';
    var svg = document.createElementNS(svgNS, 'svg');
    svg.setAttribute('class', 'wb-nav-icon');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('fill', 'none');
    svg.setAttribute('stroke', 'currentColor');
    svg.setAttribute('stroke-width', '1.8');
    svg.setAttribute('stroke-linecap', 'round');
    svg.setAttribute('stroke-linejoin', 'round');
    svg.setAttribute('aria-hidden', 'true');
    svg.setAttribute('focusable', 'false');

    var shapes = ICON_PATHS[id] || ICON_PATHS.vision;
    for (var i = 0; i < shapes.length; i += 1) {
      var shape = shapes[i];
      var geom = document.createElementNS(svgNS, shape.tag);
      var attrKeys = Object.keys(shape.attrs);
      for (var j = 0; j < attrKeys.length; j += 1) {
        geom.setAttribute(attrKeys[j], shape.attrs[attrKeys[j]]);
      }
      svg.appendChild(geom);
    }
    return svg;
  }

  function injectStyle() {
    if (document.getElementById('wb-roadmap-style')) {
      return;
    }
    var style = document.createElement('style');
    style.id = 'wb-roadmap-style';
    style.textContent = [
      '.wb-roadmap-section { display: flex; flex-direction: column; gap: 6px; }',
      '.wb-roadmap-nav { display: flex; flex-direction: column; gap: 3px; }',
      '.wb-roadmap-btn:focus-visible, .wb-roadmap-dialog button:focus-visible, .wb-roadmap-dialog [tabindex="-1"]:focus-visible { outline: 2px solid #ffffff; outline-offset: 2px; }',
      '.wb-roadmap-dialog { width: min(640px, 94vw); max-height: 86vh; overflow: auto; border: 1px solid var(--border-subtle, #454653); border-radius: 16px; background: var(--bg-panel, #17191f); color: var(--text-primary, #eeedf5); padding: 22px; }',
      '.wb-roadmap-dialog::backdrop { background: rgba(9, 10, 13, 0.76); }',
      '.wb-roadmap-dialog-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; margin-bottom: 12px; }',
      '.wb-roadmap-dialog-title-wrap { display: flex; flex-direction: column; gap: 6px; min-width: 0; }',
      '.wb-roadmap-dialog-title-wrap h2 { margin: 0; font-size: 19px; line-height: 1.25; }',
      '.wb-roadmap-meta { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; font-size: 12px; color: var(--text-secondary, #b8b8c7); }',
      '.wb-roadmap-status-badge { display: inline-block; padding: 2px 8px; border-radius: 999px; font-size: 11px; font-weight: 600; color: var(--text-primary, #eeedf5); background: var(--bg-elevated, #23252e); border: 1px solid var(--border-subtle, #484a58); }',
      '.wb-roadmap-summary { margin: 0 0 10px; font-size: 14px; line-height: 1.5; color: var(--text-primary, #eeedf5); }',
      '.wb-roadmap-disclaimer { margin: 0 0 14px; padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border-subtle, #383945); background: rgba(255, 255, 255, 0.03); font-size: 12px; color: var(--text-secondary, #b8b8c7); }',
      '.wb-roadmap-body { display: grid; gap: 14px; }',
      '.wb-roadmap-group h3 { margin: 0 0 6px; font-size: 13px; text-transform: uppercase; letter-spacing: 0.04em; color: var(--text-secondary, #b8b8c7); }',
      '.wb-roadmap-group ul { margin: 0; padding-left: 18px; display: grid; gap: 6px; }',
      '.wb-roadmap-group li { display: list-item; border: 0; padding: 0; font-size: 13px; line-height: 1.45; color: var(--text-primary, #eeedf5); }',
      '.wb-roadmap-dialog-foot { display: flex; justify-content: flex-end; margin-top: 18px; padding-top: 12px; border-top: 1px solid var(--border-subtle, #383945); }',
      '@media (prefers-reduced-motion: reduce) { .wb-roadmap-section *, .wb-roadmap-dialog * { transition: none !important; animation: none !important; } }'
    ].join('\n');
    (document.head || document.documentElement).appendChild(style);
  }

  function init() {
    if (document.getElementById('wb-roadmap-nav')) {
      return;
    }

    injectStyle();

    var rail = document.getElementById('rail');
    var wbNav = document.getElementById('wb-nav');
    var historySection = document.getElementById('history');

    var section = el('section', 'wb-roadmap-section');
    section.id = 'wb-roadmap-section';
    section.setAttribute('aria-labelledby', 'wb-roadmap-heading');

    var heading = el('p', 'label wb-section-label', 'Roadmap (in progress)');
    heading.id = 'wb-roadmap-heading';

    var nav = el('nav', 'wb-nav wb-roadmap-nav');
    nav.id = 'wb-roadmap-nav';
    nav.setAttribute('aria-label', 'Roadmap destinations (in progress)');

    var buttonsById = Object.create(null);
    var allButtons = [];

    for (var i = 0; i < FROZEN_DESTINATIONS.length; i += 1) {
      var item = FROZEN_DESTINATIONS[i];
      var btn = el('button', 'wb-nav-btn wb-roadmap-btn');
      btn.type = 'button';
      btn.setAttribute('data-roadmap-id', item.id);
      btn.setAttribute('aria-haspopup', 'dialog');
      btn.setAttribute('aria-expanded', 'false');
      var fullLabel = item.title + ' ' + item.status;
      btn.setAttribute('aria-label', fullLabel);
      btn.title = fullLabel;

      btn.appendChild(createNavIcon(item.id));
      btn.appendChild(el('span', 'wb-nav-label', item.title));
      btn.appendChild(el('span', 'wb-nav-tag', item.status));

      (function (destId) {
        btn.addEventListener('click', function () {
          openById(destId);
        });
      })(item.id);

      buttonsById[item.id] = btn;
      allButtons.push(btn);
      nav.appendChild(btn);
    }

    section.appendChild(heading);
    section.appendChild(nav);

    if (wbNav && wbNav.parentNode) {
      wbNav.parentNode.insertBefore(section, wbNav.nextSibling);
    } else if (historySection && historySection.parentNode) {
      historySection.parentNode.insertBefore(section, historySection);
    } else if (rail) {
      rail.appendChild(section);
    } else if (document.body) {
      document.body.appendChild(section);
    }

    var dialog = document.getElementById('wb-roadmap-dialog');
    if (!dialog) {
      dialog = el('dialog', 'crew-planner wb-roadmap-dialog');
      dialog.id = 'wb-roadmap-dialog';
      dialog.setAttribute('aria-modal', 'true');
      dialog.setAttribute('aria-labelledby', 'wb-roadmap-dialog-title');
      dialog.setAttribute('aria-describedby', 'wb-roadmap-dialog-summary');
      (document.body || document.documentElement).appendChild(dialog);
    }

    var dialogHead = el('div', 'wb-roadmap-dialog-head');
    var titleWrap = el('div', 'wb-roadmap-dialog-title-wrap');

    var dialogTitle = el('h2');
    dialogTitle.id = 'wb-roadmap-dialog-title';
    dialogTitle.setAttribute('tabindex', '-1');

    var metaRow = el('div', 'wb-roadmap-meta');
    var statusBadge = el('span', 'wb-roadmap-status-badge', STATUS_LABEL);
    var workstreamSpan = el('span');
    var gateSpan = el('span');
    metaRow.appendChild(statusBadge);
    metaRow.appendChild(workstreamSpan);
    metaRow.appendChild(gateSpan);

    titleWrap.appendChild(dialogTitle);
    titleWrap.appendChild(metaRow);

    var closeTopBtn = el('button', 'wb-ghost-btn', 'Close');
    closeTopBtn.id = 'wb-roadmap-dialog-close';
    closeTopBtn.type = 'button';
    closeTopBtn.setAttribute('aria-label', 'Close dialog');

    dialogHead.appendChild(titleWrap);
    dialogHead.appendChild(closeTopBtn);

    var summaryEl = el('p', 'wb-roadmap-summary');
    summaryEl.id = 'wb-roadmap-dialog-summary';

    var disclaimerEl = el('p', 'wb-roadmap-disclaimer', READ_ONLY_DISCLAIMER);
    var bodyEl = el('div', 'wb-roadmap-body');

    var dialogFoot = el('div', 'wb-roadmap-dialog-foot');
    var closeFootBtn = el('button', 'wb-secondary-btn', 'Close');
    closeFootBtn.type = 'button';
    dialogFoot.appendChild(closeFootBtn);

    dialog.replaceChildren(dialogHead, summaryEl, disclaimerEl, bodyEl, dialogFoot);

    var lastTriggerButton = null;

    function resetExpanded() {
      for (var k = 0; k < allButtons.length; k += 1) {
        allButtons[k].setAttribute('aria-expanded', 'false');
      }
    }

    function renderListSection(titleText, items) {
      var group = el('section', 'wb-roadmap-group');
      group.appendChild(el('h3', '', titleText));
      var ul = el('ul');
      for (var idx = 0; idx < items.length; idx += 1) {
        ul.appendChild(el('li', '', items[idx]));
      }
      group.appendChild(ul);
      return group;
    }

    function isDialogOpen() {
      return Boolean(dialog.open || dialog.hasAttribute('open'));
    }

    function getFocusableElements() {
      var selector = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';
      var nodes = dialog.querySelectorAll(selector);
      var result = [];
      for (var idx = 0; idx < nodes.length; idx += 1) {
        var node = nodes[idx];
        if (!node.hasAttribute('hidden')) {
          result.push(node);
        }
      }
      return result;
    }

    function restoreFocusAndState() {
      resetExpanded();
      if (lastTriggerButton && typeof lastTriggerButton.focus === 'function') {
        lastTriggerButton.focus();
      }
      lastTriggerButton = null;
    }

    function closeDialog() {
      if (!isDialogOpen()) {
        resetExpanded();
        return;
      }
      if (typeof dialog.close === 'function' && dialog.open) {
        dialog.close();
      } else {
        dialog.removeAttribute('open');
        restoreFocusAndState();
      }
    }

    function openById(id) {
      var dest = findDestination(id);
      if (!dest) {
        return false;
      }

      var trigger = buttonsById[dest.id] || null;
      lastTriggerButton = trigger || (document.activeElement instanceof HTMLElement ? document.activeElement : null);

      resetExpanded();
      if (trigger) {
        trigger.setAttribute('aria-expanded', 'true');
      }

      dialogTitle.textContent = dest.title;
      statusBadge.textContent = dest.status;
      workstreamSpan.textContent = 'Workstream: ' + dest.workstream;
      gateSpan.textContent = 'Gate: ' + dest.gate;
      summaryEl.textContent = dest.summary;

      bodyEl.replaceChildren(
        renderListSection('Current capabilities', dest.currentCapabilities),
        renderListSection('Blockers', dest.blockers),
        renderListSection('Acceptance criteria', dest.acceptanceCriteria)
      );

      if (!isDialogOpen()) {
        if (typeof dialog.showModal === 'function') {
          dialog.showModal();
        } else {
          dialog.setAttribute('open', '');
        }
      }

      try {
        dialogTitle.focus({ preventScroll: true });
      } catch (err) {
        dialogTitle.focus();
      }
      return true;
    }

    closeTopBtn.addEventListener('click', closeDialog);
    closeFootBtn.addEventListener('click', closeDialog);

    dialog.addEventListener('cancel', function (event) {
      event.preventDefault();
      closeDialog();
    });

    dialog.addEventListener('close', function () {
      restoreFocusAndState();
    });

    dialog.addEventListener('click', function (event) {
      if (event.target === dialog) {
        closeDialog();
      }
    });

    dialog.addEventListener('keydown', function (event) {
      if (event.key === 'Escape') {
        event.preventDefault();
        closeDialog();
        return;
      }
      if (event.key !== 'Tab') {
        return;
      }
      var focusable = getFocusableElements();
      if (!focusable.length) {
        event.preventDefault();
        dialogTitle.focus();
        return;
      }
      var first = focusable[0];
      var last = focusable[focusable.length - 1];
      if (event.shiftKey) {
        if (document.activeElement === first || document.activeElement === dialogTitle || document.activeElement === dialog) {
          event.preventDefault();
          last.focus();
        }
      } else if (document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    });

    window.CrewRoadmap = deepFreeze({
      destinations: FROZEN_DESTINATIONS.map(cloneDestination),
      open: openById,
      close: closeDialog
    });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init, { once: true });
  } else {
    init();
  }
})();
