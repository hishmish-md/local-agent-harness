/* Use the pinned Build 23 Settings color function, not the native implementation. */
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const assert = require('node:assert/strict');

const source = fs.readFileSync(path.join(__dirname, '../../../../../apps/crew_workspace/workbench.js'), 'utf8');
const constants = source.indexOf('  var FIXED_L =');
const constantsEnd = source.indexOf('  var VIEW_TITLES =', constants);
const color = source.indexOf('  function srgbToLinear(');
const colorEnd = source.indexOf('  function normalizeHex(', color);
assert.ok(constants >= 0 && constants < constantsEnd && constantsEnd < color && color < colorEnd);
const oracle = vm.runInNewContext(`(function () {
${source.slice(constants, constantsEnd)}
${source.slice(color, colorEnd)}
return {
  defaultHue: DEFAULT_HUE,
  presets: Object.fromEntries(Object.entries(PRESET_HUES).map(([id, hue]) => [
    id, { hue, hex: accentForHue(hue, id === 'slate' ? NEUTRAL_C : TARGET_C) }
  ])),
  hues: Array.from({ length: 361 }, (_, hue) => accentForHue(hue, TARGET_C))
};
}())`, Object.create(null), { timeout: 500 });
assert.equal(oracle.hues.length, 361);
assert.equal(oracle.hues[0], oracle.hues[360]);
assert.equal(oracle.hues[oracle.defaultHue], oracle.presets.violet.hex);
process.stdout.write(JSON.stringify(oracle));
