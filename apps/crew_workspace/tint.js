/*
 * tint.js — offline accent tint controls for crew_workspace.
 *
 * Classic script, intended to be loaded with `defer` (runs after DOM parse).
 * Expects in the document:
 *   <details id="theme"> … <div id="swatches"></div> … <input id="custom" type="color"> … </details>
 *
 * Contract:
 *   - Writes ONLY the `--accent` custom property on document.documentElement.
 *     Semantic colors (success / warning / danger / info, etc.) are never read or written.
 *   - Six preset buttons are generated into #swatches (default: Violet).
 *   - Every accent is computed in OKLCH at a fixed lightness, then gamut-mapped to
 *     sRGB by binary-searching chroma (hue and lightness preserved).
 *   - The custom color picker contributes only its OKLab hue; lightness and chroma
 *     come from the same fixed policy as the presets (near-gray picks map to neutral).
 *   - Preference persisted in localStorage under "crew_workspace.tint"; all storage
 *     access is guarded (file:// / privacy modes may throw) and failure is silent.
 *   - No network, no external resources, no globals.
 */
(function () {
  'use strict';

  var STORAGE_KEY = 'crew_workspace.tint';
  var FIXED_L = 0.62;          // OKLCH lightness for every accent
  var TARGET_C = 0.19;         // desired chroma before gamut mapping
  var NEUTRAL_C = 0.02;        // picked colors below this chroma are treated as gray
  var DEFAULT_ID = 'violet';

  var PRESETS = [
    { id: 'violet', label: 'Violet', hue: 295 },
    { id: 'cobalt', label: 'Cobalt', hue: 255 },
    { id: 'mint',   label: 'Mint',   hue: 165 },
    { id: 'slate',  label: 'Slate',  hue: 245, neutral: true },
    { id: 'sunset', label: 'Sunset', hue: 52 },
    { id: 'rose',   label: 'Rose',   hue: 10 }
  ];

  /* ---------- color math (OKLab / OKLCH <-> sRGB) ---------- */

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
    var l = l_ * l_ * l_, m = m_ * m_ * m_, s = s_ * s_ * s_;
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
    var h = hDeg * Math.PI / 180;
    return oklabToLinearRgb(L, C * Math.cos(h), C * Math.sin(h));
  }

  function inGamut(rgb) {
    var EPS = 1e-6;
    return rgb[0] >= -EPS && rgb[0] <= 1 + EPS &&
           rgb[1] >= -EPS && rgb[1] <= 1 + EPS &&
           rgb[2] >= -EPS && rgb[2] <= 1 + EPS;
  }

  // Largest chroma <= target that stays inside sRGB at (L, h). Binary search.
  function maxInGamutChroma(L, hDeg, target) {
    if (inGamut(oklchToLinearRgb(L, target, hDeg))) return target;
    var lo = 0, hi = target;
    for (var i = 0; i < 28; i++) {
      var mid = (lo + hi) / 2;
      if (inGamut(oklchToLinearRgb(L, mid, hDeg))) lo = mid; else hi = mid;
    }
    return lo;
  }

  function toHexByte(v) {
    var n = Math.round(Math.min(1, Math.max(0, v)) * 255);
    return (n < 16 ? '0' : '') + n.toString(16);
  }

  function linearRgbToHex(rgb) {
    return '#' + toHexByte(linearToSrgb(rgb[0])) +
                 toHexByte(linearToSrgb(rgb[1])) +
                 toHexByte(linearToSrgb(rgb[2]));
  }

  function accentForHue(hDeg, targetC) {
    var c = maxInGamutChroma(FIXED_L, hDeg, targetC);
    return linearRgbToHex(oklchToLinearRgb(FIXED_L, c, hDeg));
  }

  var HEX_RE = /^#[0-9a-f]{6}$/;

  function normalizeHex(v) {
    if (typeof v !== 'string') return null;
    var s = v.trim().toLowerCase();
    if (/^#[0-9a-f]{3}$/.test(s)) s = '#' + s[1] + s[1] + s[2] + s[2] + s[3] + s[3];
    return HEX_RE.test(s) ? s : null;
  }

  // Custom pick -> OKLab hue -> fixed-L, gamut-mapped accent.
  function accentForCustomHex(hex) {
    var r = srgbToLinear(parseInt(hex.slice(1, 3), 16) / 255);
    var g = srgbToLinear(parseInt(hex.slice(3, 5), 16) / 255);
    var b = srgbToLinear(parseInt(hex.slice(5, 7), 16) / 255);
    var lab = linearRgbToOklab(r, g, b);
    var chroma = Math.sqrt(lab[1] * lab[1] + lab[2] * lab[2]);
    if (chroma < NEUTRAL_C) return accentForHue(0, 0);
    var hue = Math.atan2(lab[2], lab[1]) * 180 / Math.PI;
    if (hue < 0) hue += 360;
    return accentForHue(hue, TARGET_C);
  }

  /* ---------- guarded persistence ---------- */

  function getStore() {
    try {
      var s = window.localStorage;
      return s || null;
    } catch (e) {
      return null; // SecurityError on file:// or blocked storage
    }
  }

  function loadPref() {
    try {
      var s = getStore();
      if (!s) return null;
      var raw = s.getItem(STORAGE_KEY);
      if (!raw) return null;
      var p = JSON.parse(raw);
      if (p && p.kind === 'preset' && findPreset(p.id)) return { kind: 'preset', id: p.id };
      if (p && p.kind === 'custom' && normalizeHex(p.hex)) return { kind: 'custom', hex: normalizeHex(p.hex) };
    } catch (e) { /* ignore corrupt or denied storage */ }
    return null;
  }

  function savePref(pref) {
    try {
      var s = getStore();
      if (s) s.setItem(STORAGE_KEY, JSON.stringify(pref));
    } catch (e) { /* quota / denied: keep working in-memory */ }
  }

  /* ---------- UI ---------- */

  function findPreset(id) {
    for (var i = 0; i < PRESETS.length; i++) if (PRESETS[i].id === id) return PRESETS[i];
    return null;
  }

  for (var p = 0; p < PRESETS.length; p++) {
    PRESETS[p].hex = accentForHue(PRESETS[p].hue, TARGET_C);
  }

  var root = document.documentElement;
  var buttons = [];
  var customInput = null;

  function setAccent(hex) {
    root.style.setProperty('--accent', hex);
  }

  function markPressed(activeId) {
    for (var i = 0; i < buttons.length; i++) {
      buttons[i].setAttribute('aria-pressed', buttons[i].getAttribute('data-tint') === activeId ? 'true' : 'false');
    }
  }

  function applyPref(pref, persist) {
    if (pref && pref.kind === 'custom') {
      setAccent(accentForCustomHex(pref.hex));
      markPressed(null);
      if (customInput && customInput.value !== pref.hex) customInput.value = pref.hex;
    } else {
      var preset = findPreset(pref && pref.id) || findPreset(DEFAULT_ID);
      setAccent(preset.hex);
      markPressed(preset.id);
      if (customInput) customInput.value = preset.hex;
      pref = { kind: 'preset', id: preset.id };
    }
    if (persist) savePref(pref);
  }

  function buildSwatches(container) {
    if (container.getAttribute('data-tint-ready') === 'true') return;
    container.setAttribute('data-tint-ready', 'true');
    container.setAttribute('role', 'group');
    if (!container.hasAttribute('aria-label')) container.setAttribute('aria-label', 'Accent color presets');

    PRESETS.forEach(function (preset) {
      var btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'tint-swatch';
      btn.setAttribute('data-tint', preset.id);
      btn.setAttribute('aria-label', preset.label + ' accent');
      btn.setAttribute('aria-pressed', 'false');
      btn.title = preset.label;
      btn.style.backgroundColor = preset.hex;
      btn.addEventListener('click', function () {
        applyPref({ kind: 'preset', id: preset.id }, true);
      });
      container.appendChild(btn);
      buttons.push(btn);
    });
  }

  function init() {
    var theme = document.getElementById('theme');
    var swatches = document.getElementById('swatches');
    var custom = document.getElementById('custom');

    if (theme && swatches && theme.contains(swatches)) buildSwatches(swatches);

    if (theme && custom && theme.contains(custom) && custom.type === 'color') {
      customInput = custom;
      var hasLabel = custom.hasAttribute('aria-label') || custom.hasAttribute('aria-labelledby') ||
                     (custom.labels && custom.labels.length > 0);
      if (!hasLabel) {
        custom.setAttribute('aria-label', 'Custom accent color');
      }
      custom.addEventListener('input', function () {
        var hex = normalizeHex(custom.value);
        if (hex) applyPref({ kind: 'custom', hex: hex }, false);
      });
      custom.addEventListener('change', function () {
        var hex = normalizeHex(custom.value);
        if (hex) applyPref({ kind: 'custom', hex: hex }, true);
      });
    }

    // Accent is applied even if controls are absent.
    applyPref(loadPref(), false);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init, { once: true });
  } else {
    init();
  }
})();
