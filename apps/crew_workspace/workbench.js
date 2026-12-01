(function () {
  'use strict';

  var PREFS_KEY = 'crew_workspace.workbench.v1';
  var TINT_KEY = 'crew_workspace.tint';

  var FIXED_L = 0.62;
  var TARGET_C = 0.19;
  var NEUTRAL_C = 0.02;
  var DEFAULT_HUE = 295;

  var PRESET_HUES = {
    violet: 295,
    cobalt: 255,
    mint: 165,
    slate: 245,
    sunset: 52,
    rose: 10
  };

  var VIEW_TITLES = {
    home: 'Home & Chat',
    workspace: 'Crew Runs',
    readiness: 'Readiness',
    skills: 'Skills',
    'skill-creator': 'Skill Creator',
    models: 'Models',
    isolation: 'Browser & Isolation',
    portable: 'Portable Pack',
    settings: 'Settings'
  };

  var VALID_AGENTS = ['Coder', 'Chief', 'Researcher', 'Auditor'];
  var VALID_BACKDROPS = ['standard', 'soft', 'subtle', 'minimal'];
  var SAFE_FOLDER_RE = /^[a-zA-Z0-9._/-]+$/;

  var data = window.WorkbenchData;
  if (!data) {
    return;
  }

  /* ---------- Guarded Storage ---------- */

  function getStore() {
    try {
      return window.localStorage || null;
    } catch (e) {
      return null;
    }
  }

  function defaultPrefs() {
    return {
      displayName: data.DEFAULT_DISPLAY_NAME || 'hish',
      tintHue: DEFAULT_HUE,
      backdropMode: 'standard',
      defaultAgent: 'Coder',
      chatHistory: [],
      skillDrafts: []
    };
  }

  function normalizeAgent(name) {
    if (window.CrewPlanner && window.CrewPlanner.listAgents().some(a => a.name === name)) return name;
    for (var i = 0; i < VALID_AGENTS.length; i += 1) {
      if (VALID_AGENTS[i].toLowerCase() === String(name || '').trim().toLowerCase()) {
        return VALID_AGENTS[i];
      }
    }
    return 'Coder';
  }

  function normalizeBackdrop(mode) {
    var m = String(mode || '').trim().toLowerCase();
    if (m === 'soft') {
      return 'standard';
    }
    if (VALID_BACKDROPS.indexOf(m) !== -1) {
      return m;
    }
    return 'standard';
  }

  function clampHue(val) {
    var n = Math.round(Number(val));
    if (!isFinite(n)) {
      return DEFAULT_HUE;
    }
    return Math.min(360, Math.max(0, n));
  }

  function loadPrefs() {
    var base = defaultPrefs();
    try {
      var store = getStore();
      if (!store) {
        return base;
      }
      var raw = store.getItem(PREFS_KEY);
      if (!raw) {
        return base;
      }
      var parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
        return base;
      }
      base.displayName = sanitizeName(parsed.displayName);
      base.tintHue = clampHue(parsed.tintHue);
      base.backdropMode = normalizeBackdrop(parsed.backdropMode);
      base.defaultAgent = normalizeAgent(parsed.defaultAgent);
      if (Array.isArray(parsed.chatHistory)) {
        base.chatHistory = parsed.chatHistory.slice(-60);
      }
      if (Array.isArray(parsed.skillDrafts)) {
        base.skillDrafts = parsed.skillDrafts.filter(function (d) {
          return d && typeof d === 'object' && !Array.isArray(d);
        });
      }
    } catch (e) {
      return defaultPrefs();
    }
    return base;
  }

  function savePrefs() {
    try {
      var store = getStore();
      if (store) {
        store.setItem(PREFS_KEY, JSON.stringify(prefs));
      }
    } catch (e) {
      /* ignore quota or file:// restrictions */
    }
  }

  function loadTintPref() {
    try {
      var store = getStore();
      if (!store) {
        return null;
      }
      var raw = store.getItem(TINT_KEY);
      return raw ? JSON.parse(raw) : null;
    } catch (e) {
      return null;
    }
  }

  function saveTintPref(obj) {
    try {
      var store = getStore();
      if (store) {
        store.setItem(TINT_KEY, JSON.stringify(obj));
      }
    } catch (e) {
      /* ignore */
    }
  }

  function sanitizeName(name) {
    if (typeof name !== 'string') {
      return data.DEFAULT_DISPLAY_NAME || 'hish';
    }
    var cleaned = name.replace(/[\r\n\t\x00-\x1f\x7f]/g, ' ').replace(/\s+/g, ' ').trim();
    if (!cleaned) {
      return data.DEFAULT_DISPLAY_NAME || 'hish';
    }
    return cleaned.slice(0, 32).trim() || (data.DEFAULT_DISPLAY_NAME || 'hish');
  }

  /* ---------- OKLCH <-> sRGB Color Math (matches tint.js) ---------- */

  function srgbToLinear(c) {
    return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  }

  function linearToSrgb(c) {
    return c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
  }

  function oklabToLinearRgb(L, a, b) {
    var l_ = L + 0.3963377774 * a + 0.2158037573 * b;
    var m_ = L - 0.1055613458 * a - 0.0638541728 * b;
    var s_ = L - 0.0894841775 * a - 1.2914855480 * b;
    var l = l_ * l_ * l_;
    var m = m_ * m_ * m_;
    var s = s_ * s_ * s_;
    return [
      4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
      -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
      -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s
    ];
  }

  function linearRgbToOklab(r, g, b) {
    var l = Math.cbrt(0.4122214708 * r + 0.5363371362 * g + 0.0514459929 * b);
    var m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    var s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return [
      0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
      1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
      0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
    ];
  }

  function oklchToLinearRgb(L, C, hDeg) {
    var h = (hDeg * Math.PI) / 180;
    return oklabToLinearRgb(L, C * Math.cos(h), C * Math.sin(h));
  }

  function inGamut(rgb) {
    var EPS = 1e-6;
    return (
      rgb[0] >= -EPS && rgb[0] <= 1 + EPS &&
      rgb[1] >= -EPS && rgb[1] <= 1 + EPS &&
      rgb[2] >= -EPS && rgb[2] <= 1 + EPS
    );
  }

  function maxInGamutChroma(L, hDeg, target) {
    if (inGamut(oklchToLinearRgb(L, target, hDeg))) {
      return target;
    }
    var lo = 0;
    var hi = target;
    for (var i = 0; i < 28; i += 1) {
      var mid = (lo + hi) / 2;
      if (inGamut(oklchToLinearRgb(L, mid, hDeg))) {
        lo = mid;
      } else {
        hi = mid;
      }
    }
    return lo;
  }

  function toHexByte(v) {
    var n = Math.round(Math.min(1, Math.max(0, v)) * 255);
    return (n < 16 ? '0' : '') + n.toString(16);
  }

  function linearRgbToHex(rgb) {
    return (
      '#' +
      toHexByte(linearToSrgb(rgb[0])) +
      toHexByte(linearToSrgb(rgb[1])) +
      toHexByte(linearToSrgb(rgb[2]))
    );
  }

  function accentForHue(hDeg, targetC) {
    var c = maxInGamutChroma(FIXED_L, hDeg, targetC);
    return linearRgbToHex(oklchToLinearRgb(FIXED_L, c, hDeg));
  }

  function normalizeHex(val) {
    if (typeof val !== 'string') {
      return null;
    }
    var s = val.trim().toLowerCase();
    if (/^#[0-9a-f]{3}$/.test(s)) {
      s = '#' + s[1] + s[1] + s[2] + s[2] + s[3] + s[3];
    }
    return /^#[0-9a-f]{6}$/.test(s) ? s : null;
  }

  function hexToOklabHue(hex) {
    var norm = normalizeHex(hex);
    if (!norm) {
      return DEFAULT_HUE;
    }
    var r = srgbToLinear(parseInt(norm.slice(1, 3), 16) / 255);
    var g = srgbToLinear(parseInt(norm.slice(3, 5), 16) / 255);
    var b = srgbToLinear(parseInt(norm.slice(5, 7), 16) / 255);
    var lab = linearRgbToOklab(r, g, b);
    var chroma = Math.sqrt(lab[1] * lab[1] + lab[2] * lab[2]);
    if (chroma < NEUTRAL_C) {
      return DEFAULT_HUE;
    }
    var hue = (Math.atan2(lab[2], lab[1]) * 180) / Math.PI;
    if (hue < 0) {
      hue += 360;
    }
    return Math.round(hue);
  }

  /* ---------- DOM Helpers ---------- */

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) {
      node.className = className;
    }
    if (text !== undefined && text !== null) {
      node.textContent = String(text);
    }
    return node;
  }

  function pillClass(status) {
    if (status === 'connected') return 'wb-pill wb-pill--connected';
    if (status === 'demo') return 'wb-pill wb-pill--demo';
    if (status === 'cli') return 'wb-pill wb-pill--cli';
    if (status === 'unavailable') return 'wb-pill wb-pill--unavailable';
    return 'wb-pill wb-pill--progress';
  }

  function copyText(text, btn) {
    var original = btn ? btn.textContent : '';
    function feedback(msg) {
      if (!btn) return;
      btn.textContent = msg;
      setTimeout(function () {
        btn.textContent = original;
      }, 1600);
    }

    if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
      try {
        navigator.clipboard.writeText(text).then(
          function () {
            feedback('Copied');
          },
          function () {
            feedback('Copy manually');
          }
        );
        return;
      } catch (e) {
        /* fall through */
      }
    }
    feedback('Clipboard unavailable');
  }

  function makeCmdBox(cmdText) {
    var wrap = el('div', 'wb-cmd-box');
    var code = el('code', 'wb-cmd', cmdText);
    var btn = el('button', 'wb-ghost-btn', 'Copy');
    btn.type = 'button';
    btn.addEventListener('click', function () {
      copyText(cmdText, btn);
    });
    wrap.appendChild(code);
    wrap.appendChild(btn);
    return wrap;
  }

  /* ---------- State ---------- */

  var prefs = loadPrefs();
  var activeView = 'home';
  var lastGreetingIndex = -1;
  var capFilter = 'all';
  var isoFilter = 'all';
  var selectedSkillId = null;

  /* ---------- 1. Navigation ---------- */

  function switchView(viewId) {
    if (!Object.prototype.hasOwnProperty.call(VIEW_TITLES, viewId)) {
      viewId = 'home';
    }
    activeView = viewId;

    var panels = document.querySelectorAll('section.wb-view[data-view-panel]');
    for (var i = 0; i < panels.length; i += 1) {
      var panel = panels[i];
      panel.hidden = panel.getAttribute('data-view-panel') !== viewId;
    }

    var navBtns = document.querySelectorAll('#wb-nav [data-view], #rail-settings-btn[data-view]');
    for (var j = 0; j < navBtns.length; j += 1) {
      var btn = navBtns[j];
      if (btn.getAttribute('data-view') === viewId) {
        btn.setAttribute('aria-current', 'page');
      } else {
        btn.removeAttribute('aria-current');
      }
    }

    var areaEl = document.getElementById('wb-bar-area');
    if (areaEl) {
      areaEl.textContent = VIEW_TITLES[viewId] || 'Workbench';
    }
  }

  function initNavigation() {
    var nav = document.getElementById('wb-nav');
    if (nav) {
      nav.addEventListener('click', function (e) {
        var btn = e.target && e.target.closest ? e.target.closest('[data-view]') : null;
        if (btn) {
          switchView(btn.getAttribute('data-view'));
        }
      });
    }

    var settingsBtn = document.getElementById('rail-settings-btn');
    if (settingsBtn) {
      settingsBtn.addEventListener('click', function () {
        switchView('settings');
      });
    }

    var botsNav = document.getElementById('bots');
    if (botsNav) {
      botsNav.addEventListener('click', function (e) {
        var btn = e.target && e.target.closest ? e.target.closest('button') : null;
        if (btn) {
          switchView('workspace');
        }
      });
    }

    switchView('home');
  }

  /* ---------- 2. Greeting & Display Name ---------- */

  function renderGreeting() {
    var picked = data.pickGreeting(prefs.displayName, new Date(), lastGreetingIndex);
    lastGreetingIndex = picked.index;

    var greetEl = document.getElementById('wb-greeting');
    var subEl = document.getElementById('wb-greeting-sub');
    var nameInput = document.getElementById('wb-name-input');
    var setNameInput = document.getElementById('set-name-input');

    if (greetEl) {
      greetEl.textContent = picked.text;
    }
    if (subEl) {
      subEl.textContent = picked.subtitle;
    }
    if (nameInput && document.activeElement !== nameInput) {
      nameInput.value = prefs.displayName;
    }
    if (setNameInput && document.activeElement !== setNameInput) {
      setNameInput.value = prefs.displayName;
    }
  }

  function initGreetingControls() {
    var editBtn = document.getElementById('wb-edit-name-btn');
    var nameForm = document.getElementById('wb-name-form');
    var nameInput = document.getElementById('wb-name-input');
    var cancelBtn = document.getElementById('wb-name-cancel');
    var shuffleBtn = document.getElementById('wb-shuffle-greeting');

    if (editBtn && nameForm && nameInput) {
      editBtn.addEventListener('click', function () {
        nameInput.value = prefs.displayName;
        nameForm.hidden = false;
        nameInput.focus();
      });
    }

    if (cancelBtn && nameForm) {
      cancelBtn.addEventListener('click', function () {
        nameForm.hidden = true;
      });
    }

    if (nameForm && nameInput) {
      nameForm.addEventListener('submit', function (e) {
        e.preventDefault();
        prefs.displayName = sanitizeName(nameInput.value);
        savePrefs();
        nameForm.hidden = true;
        renderGreeting();
      });
    }

    if (shuffleBtn) {
      shuffleBtn.addEventListener('click', function () {
        renderGreeting();
      });
    }

    renderGreeting();
  }

  /* ---------- 3. Tint Hue Slider & Backdrop Sync ---------- */

  function syncHueControls(hue, hex, clearSwatches) {
    var hueTop = document.getElementById('tint-hue');
    var hueTopVal = document.getElementById('tint-hue-val');
    var hueSet = document.getElementById('set-tint-hue');
    var hueSetVal = document.getElementById('set-tint-hue-val');
    var hexSet = document.getElementById('set-tint-hex');
    var customPicker = document.getElementById('custom');

    document.documentElement.style.setProperty('--tint-hue', String(hue));
    if (hex) {
      document.documentElement.style.setProperty('--accent', hex);
    }

    if (hueTop) hueTop.value = String(hue);
    if (hueTopVal) hueTopVal.textContent = hue + '°';
    if (hueSet) hueSet.value = String(hue);
    if (hueSetVal) hueSetVal.textContent = hue + '°';
    if (hexSet && hex) hexSet.value = hex;
    if (customPicker && hex) customPicker.value = hex;

    if (clearSwatches) {
      var swatchBtns = document.querySelectorAll('#swatches button');
      for (var i = 0; i < swatchBtns.length; i += 1) {
        swatchBtns[i].setAttribute('aria-pressed', 'false');
      }
    }
  }

  function applyCustomHue(rawHue, persist) {
    var hue = clampHue(rawHue);
    var hex = accentForHue(hue, TARGET_C);
    syncHueControls(hue, hex, true);
    prefs.tintHue = hue;
    if (persist) {
      saveTintPref({ kind: 'custom', hex: hex });
      savePrefs();
    }
  }

  function resetTintToViolet() {
    var hex = accentForHue(DEFAULT_HUE, TARGET_C);
    syncHueControls(DEFAULT_HUE, hex, false);
    var swatchBtns = document.querySelectorAll('#swatches button');
    for (var i = 0; i < swatchBtns.length; i += 1) {
      var isViolet = swatchBtns[i].getAttribute('data-tint') === 'violet';
      swatchBtns[i].setAttribute('aria-pressed', isViolet ? 'true' : 'false');
    }
    prefs.tintHue = DEFAULT_HUE;
    saveTintPref({ kind: 'preset', id: 'violet' });
    savePrefs();
  }

  function applyBackdrop(mode) {
    var normalized = normalizeBackdrop(mode);
    prefs.backdropMode = normalized;
    document.documentElement.setAttribute('data-backdrop', normalized);
    var sel = document.getElementById('set-backdrop-mode');
    if (sel) {
      sel.value = normalized;
    }
  }

  function initTintAndBackdrop() {
    var hueTop = document.getElementById('tint-hue');
    var hueSet = document.getElementById('set-tint-hue');
    var hexSet = document.getElementById('set-tint-hex');
    var resetBtn = document.getElementById('set-tint-reset');
    var swatches = document.getElementById('swatches');
    var customPicker = document.getElementById('custom');
    var backdropSel = document.getElementById('set-backdrop-mode');

    function bindHueSlider(slider) {
      if (!slider) return;
      slider.addEventListener('input', function () {
        applyCustomHue(slider.value, false);
      });
      slider.addEventListener('change', function () {
        applyCustomHue(slider.value, true);
      });
    }

    bindHueSlider(hueTop);
    bindHueSlider(hueSet);

    if (hexSet) {
      hexSet.addEventListener('change', function () {
        var norm = normalizeHex(hexSet.value);
        if (!norm) {
          hexSet.value = accentForHue(prefs.tintHue, TARGET_C);
          return;
        }
        var hue = hexToOklabHue(norm);
        applyCustomHue(hue, true);
      });
    }

    if (swatches) {
      swatches.addEventListener('click', function (e) {
        var btn = e.target && e.target.closest ? e.target.closest('button[data-tint]') : null;
        if (!btn) return;
        var id = btn.getAttribute('data-tint');
        var hue = Object.prototype.hasOwnProperty.call(PRESET_HUES, id) ? PRESET_HUES[id] : DEFAULT_HUE;
        var hex = accentForHue(hue, id === 'slate' ? NEUTRAL_C : TARGET_C);
        syncHueControls(hue, null, false);
        var hexEl = document.getElementById('set-tint-hex');
        if (hexEl) hexEl.value = hex;
        prefs.tintHue = hue;
        savePrefs();
      });
    }

    if (customPicker) {
      var onCustomPick = function (persist) {
        var norm = normalizeHex(customPicker.value);
        if (!norm) return;
        var hue = hexToOklabHue(norm);
        var mapped = accentForHue(hue, TARGET_C);
        syncHueControls(hue, null, false);
        var hexEl = document.getElementById('set-tint-hex');
        if (hexEl) hexEl.value = mapped;
        prefs.tintHue = hue;
        if (persist) {
          savePrefs();
        }
      };
      customPicker.addEventListener('input', function () {
        onCustomPick(false);
      });
      customPicker.addEventListener('change', function () {
        onCustomPick(true);
      });
    }

    if (resetBtn) {
      resetBtn.addEventListener('click', resetTintToViolet);
    }

    if (backdropSel) {
      backdropSel.addEventListener('change', function () {
        applyBackdrop(backdropSel.value);
        savePrefs();
      });
    }

    // Initial sync with tint.js stored state or workbench prefs
    var storedTint = loadTintPref();
    if (storedTint && storedTint.kind === 'preset' && PRESET_HUES[storedTint.id] !== undefined) {
      var pHue = PRESET_HUES[storedTint.id];
      var pHex = accentForHue(pHue, TARGET_C);
      syncHueControls(pHue, null, false);
      if (hexSet) hexSet.value = pHex;
      prefs.tintHue = pHue;
    } else if (storedTint && storedTint.kind === 'custom' && normalizeHex(storedTint.hex)) {
      var cHue = hexToOklabHue(storedTint.hex);
      syncHueControls(cHue, null, false);
      if (hexSet) hexSet.value = accentForHue(cHue, TARGET_C);
      prefs.tintHue = cHue;
    } else if (prefs.tintHue !== DEFAULT_HUE) {
      applyCustomHue(prefs.tintHue, false);
    } else {
      syncHueControls(DEFAULT_HUE, accentForHue(DEFAULT_HUE, TARGET_C), false);
    }

    applyBackdrop(prefs.backdropMode);
  }

  /* ---------- 4. Offline Chat & Home Cards ---------- */

  function renderChatChips(agentName) {
    var chipsWrap = document.getElementById('wb-chat-chips');
    if (!chipsWrap) return;
    chipsWrap.replaceChildren();

    var agentObj = data.AGENTS[0];
    for (var i = 0; i < data.AGENTS.length; i += 1) {
      if (data.AGENTS[i].name === agentName) {
        agentObj = data.AGENTS[i];
        break;
      }
    }

    var starters = agentObj && Array.isArray(agentObj.starters) ? agentObj.starters : [];
    starters.forEach(function (promptText) {
      var chip = el('button', 'wb-chip', promptText);
      chip.type = 'button';
      chip.addEventListener('click', function () {
        submitChatPrompt(promptText);
      });
      chipsWrap.appendChild(chip);
    });
  }

  function renderChatLog() {
    var logEl = document.getElementById('wb-chat-log');
    if (!logEl) return;
    logEl.replaceChildren();

    if (!prefs.chatHistory.length) {
      var empty = el(
        'div',
        'wb-chat-msg wb-chat-msg--agent',
        'Offline simulated chat ready. Messages are deterministic and stay in local browser storage; no live LLM or network calls are active.'
      );
      logEl.appendChild(empty);
      return;
    }

    prefs.chatHistory.forEach(function (entry) {
      var isUser = entry.role === 'user';
      var bubble = el('div', 'wb-chat-msg ' + (isUser ? 'wb-chat-msg--user' : 'wb-chat-msg--agent'));

      if (!isUser) {
        var meta = el('div', 'wb-btn-row');
        var who = el('strong', '', entry.agent || 'Coder');
        var badge = el('span', 'wb-pill wb-pill--demo', 'Simulated offline');
        meta.appendChild(who);
        meta.appendChild(badge);
        bubble.appendChild(meta);
      }

      var body = el('p', '', entry.text || '');
      bubble.appendChild(body);

      if (!isUser && entry.suggestedView && VIEW_TITLES[entry.suggestedView]) {
        var actions = el('div', 'wb-btn-row');
        var jumpBtn = el('button', 'wb-secondary-btn', 'Open ' + VIEW_TITLES[entry.suggestedView]);
        jumpBtn.type = 'button';
        jumpBtn.addEventListener('click', function () {
          switchView(entry.suggestedView);
        });
        actions.appendChild(jumpBtn);
        bubble.appendChild(actions);
      }

      if (!isUser && Array.isArray(entry.suggestedCommands) && entry.suggestedCommands.length) {
        entry.suggestedCommands.forEach(function (cmd) {
          bubble.appendChild(makeCmdBox(cmd));
        });
      }

      logEl.appendChild(bubble);
    });

    logEl.scrollTop = logEl.scrollHeight;
  }

  function submitChatPrompt(rawText) {
    var text = String(rawText || '').trim();
    if (!text) return;

    var agentSel = document.getElementById('wb-chat-agent');
    var agentName = normalizeAgent(agentSel ? agentSel.value : prefs.defaultAgent);

    prefs.chatHistory.push({
      role: 'user',
      agent: agentName,
      text: text
    });

    var reply = VALID_AGENTS.includes(agentName) ? data.buildOfflineChatReply(agentName, text) : {agent:agentName,text:'Message saved in this offline conversation. This custom agent has no model connected.'};
    prefs.chatHistory.push({
      role: 'agent',
      agent: reply.agent,
      text: reply.text,
      suggestedView: reply.suggestedView || null,
      suggestedCommands: Array.isArray(reply.suggestedCommands) ? reply.suggestedCommands : []
    });

    if (prefs.chatHistory.length > 60) {
      prefs.chatHistory = prefs.chatHistory.slice(-60);
    }

    savePrefs();
    renderChatLog();
  }

  function renderHomeCards() {
    var container = document.getElementById('wb-home-cards');
    if (!container) return;
    container.replaceChildren();

    var cards = [
      {
        title: 'Simulated Crew Runs',
        badge: 'Demo only',
        badgeClass: 'wb-pill wb-pill--demo',
        desc: 'Watch simulated agent steps, pending stop acknowledgments, and local run logs.',
        view: 'workspace',
        cta: 'Open Crew Runs'
      },
      {
        title: 'First-Run Readiness',
        badge: 'Connected · Local UI',
        badgeClass: 'wb-pill wb-pill--connected',
        desc: 'Inspect inert-first-run-v1 status, consent invariants, and the 6 milestone gates.',
        view: 'readiness',
        cta: 'Open Readiness'
      },
      {
        title: 'Models & Manifest Pin',
        badge: 'Connected · Local UI',
        badgeClass: 'wb-pill wb-pill--connected',
        desc: 'Exercise fail-closed SHA-256 manifest policy checks offline; live Gemma E2B is blocked.',
        view: 'models',
        cta: 'Open Models'
      },
      {
        title: 'Browser & Isolation',
        badge: 'Offline CLI',
        badgeClass: 'wb-pill wb-pill--cli',
        desc: 'Review all 21 offline scenarios (5 normal demo + 16 browser fixture) and CLI runners.',
        view: 'isolation',
        cta: 'Open Isolation'
      },
      {
        title: 'Portable Pack & Diagnostics',
        badge: 'Offline CLI',
        badgeClass: 'wb-pill wb-pill--cli',
        desc: 'Generate sanitized offline Python CLI commands for staging, verification, and diagnostics.',
        view: 'portable',
        cta: 'Open Portable Pack'
      },
      {
        title: 'Skills & Skill Creator',
        badge: 'Unavailable (in progress)',
        badgeClass: 'wb-pill wb-pill--unavailable',
        desc: 'Draft and validate declarative skills locally; live recorder and replay remain unbuilt.',
        view: 'skills',
        cta: 'Open Skills'
      }
    ];

    cards.forEach(function (c) {
      var card = el('article', 'wb-card');
      var head = el('div', 'wb-btn-row');
      head.appendChild(el('h3', '', c.title));
      head.appendChild(el('span', c.badgeClass, c.badge));
      card.appendChild(head);
      card.appendChild(el('p', '', c.desc));
      var btn = el('button', 'wb-secondary-btn', c.cta);
      btn.type = 'button';
      btn.addEventListener('click', function () {
        switchView(c.view);
      });
      card.appendChild(btn);
      container.appendChild(card);
    });
  }

  function initHomeChat() {
    var agentSel = document.getElementById('wb-chat-agent');
    var form = document.getElementById('wb-chat-form');
    var input = document.getElementById('wb-chat-input');
    var clearBtn = document.getElementById('wb-chat-clear');

    if (agentSel) {
      agentSel.value = prefs.defaultAgent;
      renderChatChips(agentSel.value);
      agentSel.addEventListener('change', function () {
        renderChatChips(agentSel.value);
      });
    }

    if (form && input) {
      form.addEventListener('submit', function (e) {
        e.preventDefault();
        var val = input.value;
        input.value = '';
        submitChatPrompt(val);
      });
    }

    if (clearBtn) {
      clearBtn.addEventListener('click', function () {
        prefs.chatHistory = [];
        savePrefs();
        renderChatLog();
      });
    }

    renderChatLog();
    renderHomeCards();
  }

  /* ---------- 5. Readiness & Capabilities ---------- */

  function renderReadiness() {
    var banner = document.getElementById('wb-readiness-banner');
    var list = document.getElementById('wb-readiness-list');
    var fixtureBox = document.getElementById('wb-readiness-fixture');
    var filtersWrap = document.getElementById('wb-cap-filters');
    var gatesWrap = document.getElementById('wb-milestone-gates');

    var rf = data.READINESS_FIXTURE;
    if (banner && rf) {
      banner.textContent = rf.banner;
    }

    if (list && rf && Array.isArray(rf.items)) {
      list.replaceChildren();
      rf.items.forEach(function (item) {
        var card = el('article', 'wb-card');
        var head = el('div', 'wb-btn-row');
        head.appendChild(el('h3', '', item.title));
        var tagClass =
          item.key === 'simulator'
            ? 'wb-pill wb-pill--demo'
            : item.key === 'consent'
              ? 'wb-pill wb-pill--unavailable'
              : 'wb-pill wb-pill--progress';
        head.appendChild(el('span', tagClass, item.statusTag));
        card.appendChild(head);
        card.appendChild(el('p', '', item.fixedText));
        card.appendChild(el('p', '', item.testerNote));
        card.appendChild(el('code', 'wb-code', item.stateCode));
        list.appendChild(card);
      });
    }

    if (fixtureBox && rf) {
      fixtureBox.replaceChildren();
      fixtureBox.appendChild(el('h3', '', rf.label));
      var meta = el(
        'pre',
        'wb-json-preview',
        JSON.stringify(
          {
            ticketId: rf.ticketId,
            fixtureId: rf.fixtureId,
            offline: rf.offline,
            demoOnly: rf.demoOnly,
            productionRuntimeReady: rf.productionRuntimeReady,
            consentGranted: rf.consentGranted,
            dispatchAllowed: rf.dispatchAllowed
          },
          null,
          2
        )
      );
      fixtureBox.appendChild(meta);
    }

    if (filtersWrap) {
      filtersWrap.replaceChildren();
      var filterDefs = [
        { id: 'all', label: 'All' },
        { id: 'connected', label: 'Connected' },
        { id: 'demo', label: 'Demo' },
        { id: 'cli', label: 'CLI' },
        { id: 'in_progress', label: 'In progress' },
        { id: 'unavailable', label: 'Unavailable' }
      ];
      filterDefs.forEach(function (f) {
        var chip = el('button', 'wb-chip', f.label);
        chip.type = 'button';
        chip.setAttribute('aria-pressed', capFilter === f.id ? 'true' : 'false');
        chip.addEventListener('click', function () {
          capFilter = f.id;
          renderReadiness();
        });
        filtersWrap.appendChild(chip);
      });
    }

    renderCapabilityInventory();

    if (gatesWrap && Array.isArray(data.MILESTONE_GATES)) {
      gatesWrap.replaceChildren();
      data.MILESTONE_GATES.forEach(function (gate) {
        var card = el('article', 'wb-card');
        var head = el('div', 'wb-btn-row');
        head.appendChild(el('h3', '', gate.order + '. ' + gate.name));
        var statusCls =
          gate.status === 'partial'
            ? 'wb-pill wb-pill--demo'
            : gate.status === 'in_progress'
              ? 'wb-pill wb-pill--progress'
              : 'wb-pill wb-pill--unavailable';
        head.appendChild(el('span', statusCls, gate.status));
        card.appendChild(head);
        card.appendChild(el('p', '', 'Owner: ' + gate.owner));
        card.appendChild(el('p', '', gate.notes));
        gatesWrap.appendChild(card);
      });
    }
  }

  function renderCapabilityInventory() {
    var invWrap = document.getElementById('wb-cap-inventory');
    if (!invWrap || !Array.isArray(data.CAPABILITY_INVENTORY)) return;
    invWrap.replaceChildren();

    var items = data.CAPABILITY_INVENTORY.filter(function (cap) {
      return capFilter === 'all' || cap.status === capFilter;
    });

    items.forEach(function (cap) {
      var card = el('article', 'wb-card');
      var head = el('div', 'wb-btn-row');
      head.appendChild(el('h3', '', cap.title));
      head.appendChild(el('span', pillClass(cap.status), cap.statusLabel));
      card.appendChild(head);
      card.appendChild(el('p', '', cap.group + ' · ' + cap.repoPath));
      card.appendChild(el('p', '', cap.summary));

      if (Array.isArray(cap.commands)) {
        cap.commands.forEach(function (cmd) {
          card.appendChild(makeCmdBox(cmd));
        });
      }

      if (cap.viewTarget && VIEW_TITLES[cap.viewTarget]) {
        var btn = el('button', 'wb-ghost-btn', 'Open ' + VIEW_TITLES[cap.viewTarget]);
        btn.type = 'button';
        btn.addEventListener('click', function () {
          switchView(cap.viewTarget);
        });
        card.appendChild(btn);
      }

      invWrap.appendChild(card);
    });
  }

  /* ---------- 6. Skills Screen ---------- */

  function getAllSkills() {
    var samples = Array.isArray(data.SAMPLE_SKILLS) ? data.SAMPLE_SKILLS : [];
    var drafts = Array.isArray(prefs.skillDrafts) ? prefs.skillDrafts : [];
    return samples.concat(drafts);
  }

  function renderSkillDetail(skill) {
    var detailWrap = document.getElementById('wb-skill-detail');
    if (!detailWrap) return;
    detailWrap.replaceChildren();

    if (!skill) {
      detailWrap.appendChild(el('h3', '', 'Select a skill'));
      detailWrap.appendChild(el('p', '', 'Choose a sample skill or local draft to inspect its declarative spec and validation status.'));
      return;
    }

    var isDraft = skill.status === 'local_draft';
    var head = el('div', 'wb-btn-row');
    head.appendChild(el('h3', '', skill.name || '(unnamed)'));
    head.appendChild(
      el(
        'span',
        isDraft ? 'wb-pill wb-pill--demo' : 'wb-pill wb-pill--cli',
        isDraft ? 'Unapproved local draft · Demo only' : 'Demo sample (read-only)'
      )
    );
    detailWrap.appendChild(head);

    detailWrap.appendChild(el('p', '', skill.purpose || 'No purpose specified.'));

    var check = data.validateDeclarativeSkill(skill);
    var statusText = check.valid
      ? 'Dry-run validation: PASSED (' + check.warnings.length + ' warnings)'
      : 'Dry-run validation: FAILED (' + check.errors.join(' ') + ')';
    detailWrap.appendChild(el('p', '', statusText));
    detailWrap.appendChild(el('pre', 'wb-json-preview', JSON.stringify(skill, null, 2)));

    var btnRow = el('div', 'wb-btn-row');
    var loadBtn = el('button', 'wb-primary-btn', 'Load into Skill Creator');
    loadBtn.type = 'button';
    loadBtn.addEventListener('click', function () {
      loadSkillIntoCreator(skill);
      switchView('skill-creator');
    });
    btnRow.appendChild(loadBtn);

    if (isDraft) {
      var delBtn = el('button', 'wb-danger-btn', 'Delete local draft');
      delBtn.type = 'button';
      delBtn.addEventListener('click', function () {
        prefs.skillDrafts = prefs.skillDrafts.filter(function (d) {
          return d.id !== skill.id;
        });
        savePrefs();
        selectedSkillId = null;
        renderSkills();
      });
      btnRow.appendChild(delBtn);
    }

    detailWrap.appendChild(btnRow);
  }

  function renderSkills() {
    var listWrap = document.getElementById('wb-skills-list');
    var searchEl = document.getElementById('wb-skill-search');
    if (!listWrap) return;
    listWrap.replaceChildren();

    var query = searchEl ? searchEl.value.trim().toLowerCase() : '';
    var all = getAllSkills().filter(function (s) {
      if (!query) return true;
      var hay = [s.name, s.scope, s.purpose, s.action, s.targetName].join(' ').toLowerCase();
      return hay.indexOf(query) !== -1;
    });

    if (!all.length) {
      listWrap.appendChild(el('p', '', 'No skills match your filter.'));
      renderSkillDetail(null);
      return;
    }

    var selected = null;
    all.forEach(function (skill) {
      if (skill.id === selectedSkillId) {
        selected = skill;
      }
      var isDraft = skill.status === 'local_draft';
      var card = el('article', 'wb-card');
      var head = el('div', 'wb-btn-row');
      head.appendChild(el('h3', '', skill.name || '(unnamed)'));
      head.appendChild(
        el(
          'span',
          isDraft ? 'wb-pill wb-pill--demo' : 'wb-pill wb-pill--cli',
          isDraft ? 'Local draft' : 'Demo sample'
        )
      );
      card.appendChild(head);
      card.appendChild(el('p', '', 'v' + (skill.version || '0.1.0') + ' · ' + (skill.scope || 'workspace') + ' · ' + (skill.action || '')));
      card.appendChild(el('p', '', skill.purpose || ''));

      var inspectBtn = el('button', 'wb-secondary-btn', 'Inspect spec');
      inspectBtn.type = 'button';
      inspectBtn.addEventListener('click', function () {
        selectedSkillId = skill.id;
        renderSkillDetail(skill);
      });
      card.appendChild(inspectBtn);
      listWrap.appendChild(card);
    });

    renderSkillDetail(selected || all[0]);
  }

  function initSkills() {
    var searchEl = document.getElementById('wb-skill-search');
    var newBtn = document.getElementById('wb-new-skill-btn');

    if (searchEl) {
      searchEl.addEventListener('input', renderSkills);
    }

    if (newBtn) {
      newBtn.addEventListener('click', function () {
        resetSkillCreatorForm();
        switchView('skill-creator');
      });
    }

    renderSkills();
  }

  /* ---------- 7. Skill Creator Screen ---------- */

  function parseListInput(raw) {
    var text = String(raw || '').trim();
    if (!text) return [];
    if (text[0] === '[') {
      try {
        var parsed = JSON.parse(text);
        if (Array.isArray(parsed)) {
          return parsed.map(function (x) { return String(x).trim(); }).filter(Boolean);
        }
      } catch (e) {
        /* fallback to comma/newline split */
      }
    }
    return text
      .split(/[\n,]+/)
      .map(function (x) { return x.trim(); })
      .filter(Boolean);
  }

  function readSkillCreatorDraft() {
    var g = function (id) { return document.getElementById(id); };
    return {
      name: g('sk-name') ? g('sk-name').value : '',
      version: g('sk-version') ? g('sk-version').value : '',
      scope: g('sk-scope') ? g('sk-scope').value : '',
      purpose: g('sk-purpose') ? g('sk-purpose').value : '',
      parameters: parseListInput(g('sk-params') ? g('sk-params').value : ''),
      preconditions: parseListInput(g('sk-preconditions') ? g('sk-preconditions').value : ''),
      targetRole: g('sk-target-role') ? g('sk-target-role').value : '',
      targetName: g('sk-target-name') ? g('sk-target-name').value : '',
      boundedWaitMs: Number(g('sk-wait-ms') ? g('sk-wait-ms').value : 250),
      action: g('sk-action') ? g('sk-action').value : '',
      verification: g('sk-verify') ? g('sk-verify').value : '',
      requireConfirmation: Boolean(g('sk-confirm') && g('sk-confirm').checked),
      excludePasswords: Boolean(g('sk-exclude-pw') && g('sk-exclude-pw').checked)
    };
  }

  function loadSkillIntoCreator(skill) {
    var setVal = function (id, val) {
      var node = document.getElementById(id);
      if (node) node.value = val !== undefined && val !== null ? String(val) : '';
    };
    var setChk = function (id, val) {
      var node = document.getElementById(id);
      if (node) node.checked = Boolean(val);
    };

    setVal('sk-name', skill.name || '');
    setVal('sk-version', skill.version || '0.1.0');
    setVal('sk-scope', skill.scope || 'workspace');
    setVal('sk-purpose', skill.purpose || '');
    setVal('sk-params', Array.isArray(skill.parameters) ? skill.parameters.join(', ') : '');
    setVal('sk-preconditions', Array.isArray(skill.preconditions) ? skill.preconditions.join(', ') : '');
    setVal('sk-target-role', skill.targetRole || '');
    setVal('sk-target-name', skill.targetName || '');
    setVal('sk-wait-ms', skill.boundedWaitMs !== undefined ? skill.boundedWaitMs : 250);
    setVal('sk-action', skill.action || '');
    setVal('sk-verify', skill.verification || '');
    setChk('sk-confirm', skill.requireConfirmation !== false);
    setChk('sk-exclude-pw', skill.excludePasswords !== false);
    updateSkillCreatorPreview();
  }

  function resetSkillCreatorForm() {
    var form = document.getElementById('wb-skill-form');
    if (form) form.reset();
    updateSkillCreatorPreview();
  }

  function renderValidationResult(outEl, result) {
    if (!outEl) return;
    outEl.replaceChildren();

    var badge = el(
      'span',
      result.valid ? 'wb-pill wb-pill--connected' : 'wb-pill wb-pill--unavailable',
      result.valid ? 'Valid declarative skill' : 'Validation failed'
    );
    outEl.appendChild(badge);

    if (result.errors.length) {
      var errList = el('ul');
      result.errors.forEach(function (err) {
        errList.appendChild(el('li', '', err));
      });
      outEl.appendChild(errList);
    }

    if (result.warnings.length) {
      var warnList = el('ul');
      result.warnings.forEach(function (w) {
        warnList.appendChild(el('li', '', 'Warning: ' + w));
      });
      outEl.appendChild(warnList);
    }
  }

  function updateSkillCreatorPreview() {
    var draft = readSkillCreatorDraft();
    var result = data.validateDeclarativeSkill(draft);
    var previewEl = document.getElementById('sk-json-preview');
    var outEl = document.getElementById('sk-validation-out');

    if (previewEl) {
      previewEl.textContent = JSON.stringify(result.normalized || draft, null, 2);
    }
    renderValidationResult(outEl, result);
    return result;
  }

  function initSkillCreator() {
    var form = document.getElementById('wb-skill-form');
    var validateBtn = document.getElementById('sk-validate-btn');
    var saveBtn = document.getElementById('sk-save-btn');
    var exportBtn = document.getElementById('sk-export-btn');
    var resetBtn = document.getElementById('sk-reset-btn');
    var approveBtn = document.getElementById('sk-approve-btn');

    if (approveBtn) {
      approveBtn.disabled = true;
    }

    if (form) {
      form.addEventListener('input', updateSkillCreatorPreview);
      form.addEventListener('change', updateSkillCreatorPreview);
    }

    if (validateBtn) {
      validateBtn.addEventListener('click', updateSkillCreatorPreview);
    }

    if (saveBtn) {
      saveBtn.addEventListener('click', function () {
        var result = updateSkillCreatorPreview();
        var outEl = document.getElementById('sk-validation-out');
        if (!result.valid || !result.normalized) {
          return;
        }
        var saved = Object.assign({}, result.normalized, {
          id: 'draft-' + Date.now(),
          status: 'local_draft'
        });
        prefs.skillDrafts.push(saved);
        savePrefs();
        selectedSkillId = saved.id;
        renderSkills();
        if (outEl) {
          outEl.appendChild(el('p', '', 'Saved locally as Unapproved local draft · Demo only.'));
        }
      });
    }

    if (exportBtn) {
      exportBtn.addEventListener('click', function () {
        var result = updateSkillCreatorPreview();
        var outEl = document.getElementById('sk-validation-out');
        if (!result.valid || !result.normalized) {
          return;
        }
        var jsonText = JSON.stringify(result.normalized, null, 2);
        try {
          var blob = new Blob([jsonText], { type: 'application/json' });
          var url = URL.createObjectURL(blob);
          var a = document.createElement('a');
          var safeSlug = (result.normalized.name || 'skill-draft')
            .toLowerCase()
            .replace(/[^a-z0-9_-]+/g, '-')
            .replace(/^-|-$/g, '') || 'skill-draft';
          a.href = url;
          a.download = safeSlug + '.json';
          document.body.appendChild(a);
          a.click();
          document.body.removeChild(a);
          setTimeout(function () {
            URL.revokeObjectURL(url);
          }, 1000);
          if (outEl) {
            outEl.appendChild(el('p', '', 'Exported local JSON file: ' + a.download));
          }
        } catch (e) {
          copyText(jsonText, exportBtn);
        }
      });
    }

    if (resetBtn) {
      resetBtn.addEventListener('click', resetSkillCreatorForm);
    }

    updateSkillCreatorPreview();
  }

  /* ---------- 8. Models Screen ---------- */

  function initModels() {
    var statusWrap = document.getElementById('wb-model-status');
    var pinForm = document.getElementById('wb-pin-form');
    var pinInput = document.getElementById('mp-pin');
    var simSelect = document.getElementById('mp-sim-mode');
    var manifestInput = document.getElementById('mp-manifest');
    var resultEl = document.getElementById('mp-result');
    var cmdsWrap = document.getElementById('wb-model-cmds');

    if (statusWrap) {
      statusWrap.replaceChildren();
      var cards = [
        {
          title: 'Release Manifest Pin',
          badge: 'Fail-closed',
          cls: 'wb-pill wb-pill--unavailable',
          body: 'DEFAULT_RELEASE_CONFIG.manifest_sha256 = None. Normal mode startup stays blocked until a 64-char SHA-256 pin is verified.'
        },
        {
          title: 'Embedded Gemma E2B Runtime',
          badge: 'Unavailable (in progress)',
          cls: 'wb-pill wb-pill--progress',
          body: 'Local CPU inference library is not yet wired; no model weights are loaded in browser or worker.'
        },
        {
          title: 'Browser Network Isolation',
          badge: 'Connected · Local UI',
          cls: 'wb-pill wb-pill--connected',
          body: 'Strict CSP (connect-src none) guarantees zero outbound requests.'
        }
      ];
      cards.forEach(function (c) {
        var card = el('article', 'wb-card');
        var head = el('div', 'wb-btn-row');
        head.appendChild(el('h3', '', c.title));
        head.appendChild(el('span', c.cls, c.badge));
        card.appendChild(head);
        card.appendChild(el('p', '', c.body));
        statusWrap.appendChild(card);
      });
    }

    if (manifestInput && !manifestInput.value.trim()) {
      manifestInput.value = JSON.stringify(
        {
          file: 'gemma-e2b-q4.gguf',
          sha256: '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef',
          size_bytes: 1024
        },
        null,
        2
      );
    }

    function runPolicyCheck() {
      if (!resultEl) return;
      resultEl.replaceChildren();

      var mode = simSelect ? simSelect.value : 'offline';
      var pin = pinInput ? pinInput.value : '';
      var manifestText = manifestInput ? manifestInput.value : '';
      var res = data.validateManifestPolicy(pin, manifestText, mode !== 'offline');

      var badge = el(
        'span',
        res.ok ? 'wb-pill wb-pill--connected' : 'wb-pill wb-pill--unavailable',
        res.ok ? 'policy_shape_ok (' + res.code + ')' : res.code
      );
      resultEl.appendChild(badge);
      resultEl.appendChild(el('p', '', res.reason));
      if (mode === 'live-blocked') {
        resultEl.appendChild(el('p', '', 'Live mode remains blocked in the offline browser workbench.'));
      }
      if (res.parsedManifest) {
        resultEl.appendChild(el('pre', 'wb-json-preview', JSON.stringify(res.parsedManifest, null, 2)));
      }
    }

    if (pinForm) {
      pinForm.addEventListener('submit', function (e) {
        e.preventDefault();
        runPolicyCheck();
      });
    }

    if (cmdsWrap) {
      cmdsWrap.replaceChildren();
      var cmdCard = el('article', 'wb-card');
      cmdCard.appendChild(el('h3', '', 'Offline Startup Check CLI'));
      cmdCard.appendChild(makeCmdBox('python -B -m workstreams.inference.model_startup_check --help'));
      cmdCard.appendChild(makeCmdBox('python -B -m apps.employee_preview --scenario normal-mode-blocked --json'));
      cmdsWrap.appendChild(cmdCard);
    }

    runPolicyCheck();
  }

  /* ---------- 9. Browser & Isolation Screen ---------- */

  function renderIsolation() {
    var boundariesWrap = document.getElementById('wb-iso-boundaries');
    var scenariosWrap = document.getElementById('wb-iso-scenarios');
    var cmdsWrap = document.getElementById('wb-iso-cmds');

    if (boundariesWrap) {
      boundariesWrap.replaceChildren();
      var boundaries = [
        { title: 'Single-Target Grounding', detail: 'Approved target count must equal 1; sibling controls are verified unchanged via read-back.' },
        { title: 'Explicit Session Consent', detail: 'No browser dispatch occurs without explicit session consent; revoking consent halts queued steps.' },
        { title: 'Fail-Closed Disconnects', detail: 'Worker loss or unconfirmed dispatch surfaces unknown/error state rather than faking completion.' },
        { title: 'Disconnected OS Guest', detail: 'Disposable headless guest VM/container isolation remains in progress (stubbed).' }
      ];
      boundaries.forEach(function (b) {
        var card = el('article', 'wb-card');
        card.appendChild(el('h3', '', b.title));
        card.appendChild(el('p', '', b.detail));
        boundariesWrap.appendChild(card);
      });
    }

    if (scenariosWrap && data.BROWSER_SCENARIOS) {
      scenariosWrap.replaceChildren();

      var filterBar = el('div', 'wb-chips');
      [
        { id: 'all', label: 'All (21)' },
        { id: 'normal', label: 'Normal Demo (5)' },
        { id: 'browser', label: 'Browser Fixture (16)' }
      ].forEach(function (f) {
        var chip = el('button', 'wb-chip', f.label);
        chip.type = 'button';
        chip.setAttribute('aria-pressed', isoFilter === f.id ? 'true' : 'false');
        chip.addEventListener('click', function () {
          isoFilter = f.id;
          renderIsolation();
        });
        filterBar.appendChild(chip);
      });
      scenariosWrap.appendChild(filterBar);

      var list = [];
      if (isoFilter === 'all' || isoFilter === 'normal') {
        (data.BROWSER_SCENARIOS.normalDemo || []).forEach(function (s) {
          list.push(Object.assign({ suite: 'Normal Demo' }, s));
        });
      }
      if (isoFilter === 'all' || isoFilter === 'browser') {
        (data.BROWSER_SCENARIOS.browserFixture || []).forEach(function (s) {
          list.push(Object.assign({ suite: 'Browser Fixture' }, s));
        });
      }

      list.forEach(function (s) {
        var card = el('article', 'wb-card');
        var head = el('div', 'wb-btn-row');
        head.appendChild(el('h3', '', s.title));
        head.appendChild(el('span', 'wb-pill wb-pill--cli', s.suite + ' · ' + s.category));
        card.appendChild(head);
        card.appendChild(el('code', 'wb-code', s.id));
        card.appendChild(el('p', '', s.note));
        scenariosWrap.appendChild(card);
      });
    }

    if (cmdsWrap) {
      cmdsWrap.replaceChildren();
      var cmdCard = el('article', 'wb-card');
      cmdCard.appendChild(el('h3', '', 'Offline Scenario Runner CLI'));
      cmdCard.appendChild(makeCmdBox('python -B -m apps.employee_preview --demo'));
      cmdCard.appendChild(makeCmdBox('python -B -m apps.employee_preview --scenario all --json'));
      cmdCard.appendChild(makeCmdBox('python -B -m apps.employee_preview --browser-fixture --scenario all --json'));
      cmdsWrap.appendChild(cmdCard);
    }
  }

  /* ---------- 10. Portable Pack Screen ---------- */

  function isSafeFolderPath(raw) {
    var folder = String(raw || '').trim();
    if (!folder) return false;
    if (folder.indexOf('..') !== -1) return false;
    if (folder[0] === '/' || folder[0] === '\\') return false;
    if (folder.indexOf('\\') !== -1 || folder.indexOf(':') !== -1) return false;
    return SAFE_FOLDER_RE.test(folder);
  }

  function renderPortableCommands() {
    var folderEl = document.getElementById('pk-folder');
    var routeEl = document.getElementById('pk-route');
    var modeEl = document.getElementById('pk-mode');
    var jsonEl = document.getElementById('pk-json');
    var cmdsWrap = document.getElementById('wb-pack-cmds');
    if (!cmdsWrap) return;
    cmdsWrap.replaceChildren();

    var folder = folderEl ? folderEl.value.trim() : 'dist/portable-pack';
    var route = routeEl && routeEl.value ? routeEl.value : 'readiness';
    var mode = modeEl && modeEl.value ? modeEl.value : 'headless';
    var useJson = Boolean(jsonEl && jsonEl.checked);

    if (!isSafeFolderPath(folder)) {
      var errCard = el('article', 'wb-card');
      errCard.appendChild(el('span', 'wb-pill wb-pill--unavailable', 'Invalid folder path'));
      errCard.appendChild(
        el(
          'p',
          '',
          'Target folder must be a relative path using only letters, digits, ".", "_", "-", and "/" without "..", leading slashes, backslashes, or shell metacharacters.'
        )
      );
      cmdsWrap.appendChild(errCard);
      return;
    }

    var jsonFlag = useJson ? ' --json' : '';
    var launchRoute = route === 'readiness' ? 'readiness' : 'simulator';
    var launchFlag = (mode === 'gui' || mode === 'demo') ? '--gui' : '--headless';
    var entries = [
      {
        title: '1. Stage Portable Tester Directory',
        cmd: 'python -B -m tools.portable_tester_stage --output "' + folder + '"'
      },
      {
        title: '2. Verify Preview Bundle Integrity (Read-Only)',
        cmd: 'python -B -m tools.employee_preview_bundle.verify "' + folder + '"' + jsonFlag
      },
      {
        title: '3. Collect Sanitized Diagnostics (Read-Only)',
        cmd: 'python -B -m tools.portable_tester_diagnostics "' + folder + '"' + jsonFlag
      },
      {
        title: '4. Opt-In Tester Launcher',
        cmd: 'python -B -m tools.preview_tester_launch ' + launchRoute + ' ' + launchFlag,
        note: 'Run inside the staged folder ("' + folder + '") or repo root.'
      }
    ];

    entries.forEach(function (item) {
      var card = el('article', 'wb-card');
      card.appendChild(el('h3', '', item.title));
      card.appendChild(makeCmdBox(item.cmd));
      if (item.note) {
        card.appendChild(el('p', '', item.note));
      }
      cmdsWrap.appendChild(card);
    });
  }

  function initPortable() {
    var form = document.getElementById('wb-pack-form');
    if (form) {
      form.addEventListener('input', renderPortableCommands);
      form.addEventListener('change', renderPortableCommands);
    }
    renderPortableCommands();
  }

  /* ---------- 11. Settings Screen ---------- */

  function setStatusMessage(msg) {
    var statusEl = document.getElementById('set-status');
    if (statusEl) {
      statusEl.textContent = msg;
    }
  }

  function renderSettingsGuardrails() {
    var wrap = document.getElementById('wb-settings-guardrails');
    if (!wrap) return;
    wrap.replaceChildren();

    wrap.appendChild(el('h3', '', 'Offline Guardrails & Role Boundaries'));

    var activeItems = [
      'CSP connect-src \'none\' active (zero network calls)',
      'No live model weights loaded (DEFAULT_RELEASE_CONFIG.manifest_sha256 = None)',
      'Password & secret fields excluded from declarative skill drafts'
    ];
    activeItems.forEach(function (txt) {
      var row = el('div', 'wb-btn-row');
      row.appendChild(el('span', 'wb-pill wb-pill--connected', 'Active'));
      row.appendChild(el('span', '', txt));
      wrap.appendChild(row);
    });

    var adminRow = el('div', 'wb-btn-row');
    var obsBtn = el('button', 'wb-secondary-btn', 'Admin Observer Mode (in progress)');
    obsBtn.type = 'button';
    obsBtn.disabled = true;
    var pipeBtn = el('button', 'wb-secondary-btn', 'OS Pipe Broker Policy (in progress)');
    pipeBtn.type = 'button';
    pipeBtn.disabled = true;
    adminRow.appendChild(obsBtn);
    adminRow.appendChild(pipeBtn);
    wrap.appendChild(adminRow);
  }

  function initSettings() {
    var nameForm = document.getElementById('set-name-form');
    var nameInput = document.getElementById('set-name-input');
    var defaultAgentSel = document.getElementById('set-default-agent');
    var clearChatBtn = document.getElementById('set-clear-chat');
    var clearDraftsBtn = document.getElementById('set-clear-drafts');
    var resetAllBtn = document.getElementById('set-reset-all');

    if (nameInput) {
      nameInput.value = prefs.displayName;
    }

    if (nameForm && nameInput) {
      nameForm.addEventListener('submit', function (e) {
        e.preventDefault();
        prefs.displayName = sanitizeName(nameInput.value);
        savePrefs();
        renderGreeting();
        setStatusMessage('Display name updated to "' + prefs.displayName + '".');
      });
    }

    if (defaultAgentSel) {
      defaultAgentSel.value = prefs.defaultAgent;
      defaultAgentSel.addEventListener('change', function () {
        prefs.defaultAgent = normalizeAgent(defaultAgentSel.value);
        savePrefs();
        var chatAgentSel = document.getElementById('wb-chat-agent');
        if (chatAgentSel) {
          chatAgentSel.value = prefs.defaultAgent;
          renderChatChips(prefs.defaultAgent);
        }
        setStatusMessage('Default chat agent set to ' + prefs.defaultAgent + '.');
      });
    }

    if (clearChatBtn) {
      clearChatBtn.addEventListener('click', function () {
        prefs.chatHistory = [];
        savePrefs();
        renderChatLog();
        setStatusMessage('Local chat history cleared.');
      });
    }

    if (clearDraftsBtn) {
      clearDraftsBtn.addEventListener('click', function () {
        prefs.skillDrafts = [];
        savePrefs();
        selectedSkillId = null;
        renderSkills();
        setStatusMessage('Local skill drafts cleared.');
      });
    }

    if (resetAllBtn) {
      resetAllBtn.addEventListener('click', function () {
        try {
          var store = getStore();
          if (store) {
            store.removeItem(PREFS_KEY);
          }
        } catch (e) {
          /* ignore */
        }
        prefs = defaultPrefs();
        selectedSkillId = null;
        resetTintToViolet();
        applyBackdrop(prefs.backdropMode);
        if (defaultAgentSel) defaultAgentSel.value = prefs.defaultAgent;
        var chatAgentSel = document.getElementById('wb-chat-agent');
        if (chatAgentSel) {
          chatAgentSel.value = prefs.defaultAgent;
          renderChatChips(prefs.defaultAgent);
        }
        renderGreeting();
        renderChatLog();
        renderSkills();
        resetSkillCreatorForm();
        setStatusMessage('All local workbench data reset to defaults.');
      });
    }

    renderSettingsGuardrails();
  }

  /* ---------- Bootstrap ---------- */

  function init() {
    initNavigation();
    initGreetingControls();
    initTintAndBackdrop();
    initHomeChat();
    renderReadiness();
    initSkills();
    initSkillCreator();
    initModels();
    renderIsolation();
    initPortable();
    initSettings();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init, { once: true });
  } else {
    init();
  }
})();
