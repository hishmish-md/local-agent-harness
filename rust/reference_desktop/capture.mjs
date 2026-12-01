// Build 23 QA capture. Node 22+; no packages, no production runtime hooks.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { setTimeout as sleep } from 'node:timers/promises';

const origin = 'https://crew.local';
const views = ['home', 'workspace', 'readiness', 'skills', 'skill-creator', 'models', 'isolation', 'portable', 'settings'];
const widths = [961, 960, 861, 860, 601, 600, 320];
const viewport = { width: 1440, height: 1000, deviceScaleFactor: 1, mobile: false };
const fixedDate = '2026-01-15T10:30:00.000Z';
const displayName = 'Reference Tester';
const fixtureCleanup = 'crew-reference-desktop.qa-capture.restore';
const mimeTypes = { html: 'text/html', css: 'text/css', js: 'text/javascript' };
const assets = new Set(['index.html', 'shell.css', 'bots.css', 'workbench.css', 'planner.css', 'bots.js',
  'model.js', 'tint.js', 'workspace.js', 'planner.js', 'workbench_data.js', 'workbench.js', 'roadmap.js']);
const usage = `Usage (Node 22+):
  node capture.mjs --out NEW_ABSOLUTE_SCRATCH_DIR --reference-dir ABSOLUTE_BUILD23_DIR [--chrome ABSOLUTE_CHROME_EXE] [--url ${origin}/index.html]
  node capture.mjs --out NEW_ABSOLUTE_SCRATCH_DIR --cdp http://127.0.0.1:PORT [--url ${origin}/index.html] [--target-id ID]
  Either command accepts --compare ABSOLUTE_BASELINE_MEASUREMENTS_JSON and --controls yes.
  Reference defaults to file://; --url ${origin}/index.html serves pinned assets in CDP without HTTP.
  For parent-served canonical or Desktop captures, use a dedicated QA browser/WebView2 with --cdp.
  Attached pages must be blank or already at the selected local URL; the QA page is reloaded.
  Attached URLs support ${origin}/index.html or http(s)://127.0.0.1:PORT/... .`;

function options(args) {
  const valid = new Set(['--out', '--reference-dir', '--chrome', '--cdp', '--url', '--target-id', '--compare', '--controls']);
  const opts = {};
  for (let i = 0; i < args.length; i += 2) {
    const [flag, value] = args.slice(i, i + 2);
    assert(valid.has(flag) && value && !value.startsWith('--') && !opts[flag], `Invalid or duplicate argument: ${flag}`);
    opts[flag] = value;
  }
  assert(Boolean(opts['--reference-dir']) !== Boolean(opts['--cdp']), 'Choose exactly one of --reference-dir or --cdp');
  assert(!opts['--chrome'] || opts['--reference-dir'], '--chrome requires --reference-dir');
  assert(!opts['--target-id'] || opts['--cdp'], '--target-id requires --cdp');
  assert(!opts['--controls'] || opts['--controls'] === 'yes', '--controls expects yes');
  for (const flag of ['--out', '--reference-dir', '--chrome', '--compare']) {
    if (flag === '--out' || opts[flag]) assert(isAbsolute(opts[flag] ?? ''), `${flag} must be absolute`);
  }
  if (opts['--cdp']) {
    assert(/^http:\/\/127\.0\.0\.1:[0-9]{1,5}\/?$/.test(opts['--cdp']), '--cdp must be http://127.0.0.1:PORT');
    assert(Number(opts['--cdp'].match(/:(\d+)\/?$/)[1]) > 0, 'Invalid CDP port');
    new URL(opts['--cdp']);
  }
  if (opts['--url'] && opts['--reference-dir']) {
    assert.equal(opts['--url'], `${origin}/index.html`, 'Use the default file URL or the exact Desktop origin with --reference-dir');
  }
  return opts;
}

function within(parent, path) {
  const rel = relative(parent, path);
  return rel !== '..' && !rel.startsWith(`..${sep}`) && !isAbsolute(rel);
}

function isLoopback(url) {
  return ['http:', 'https:'].includes(url.protocol) && url.hostname === '127.0.0.1' && !url.username && !url.password;
}

async function until(label, attempt, timeout = 15_000) {
  const end = Date.now() + timeout;
  do {
    const value = await attempt();
    if (value) return value;
    await sleep(75);
  } while (Date.now() < end);
  throw Error(`Timed out waiting for ${label}`);
}

async function connect(endpoint, targetId, entry) {
  const server = new URL(endpoint);
  const response = await fetch(new URL('/json/list', server), { redirect: 'error', signal: AbortSignal.timeout(5000) });
  assert(response.ok, `/json/list returned ${response.status}`);
  const pages = (await response.json()).filter(page => page.type === 'page');
  const safe = page => page.url === 'about:blank' || page.url === entry;
  const targets = pages.filter(page => targetId ? page.id === targetId && safe(page) : safe(page));
  assert.equal(targets.length, 1, 'Expected one eligible QA page; use --target-id if several match');
  const wsUrl = new URL(targets[0].webSocketDebuggerUrl);
  assert(wsUrl.protocol === 'ws:' && wsUrl.host === server.host && !wsUrl.username && !wsUrl.password &&
    wsUrl.pathname.startsWith('/devtools/page/') && !wsUrl.search && !wsUrl.hash, 'Unexpected CDP WebSocket URL');
  const ws = new WebSocket(wsUrl);
  const pending = new Map();
  const listeners = new Map();
  let id = 0;
  ws.addEventListener('close', () => {
    for (const command of pending.values()) command.reject(Error('CDP socket closed'));
  });
  ws.addEventListener('message', ({ data }) => {
    const msg = JSON.parse(data);
    if (msg.id) {
      const command = pending.get(msg.id);
      if (msg.error) command?.reject(Error(`${command.method}: ${msg.error.message}`));
      else command?.resolve(msg.result);
    } else {
      listeners.get(msg.method)?.(msg.params);
    }
  });
  try {
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(Error('CDP open timeout')), 5000);
      ws.addEventListener('open', () => { clearTimeout(timer); resolve(); }, { once: true });
      ws.addEventListener('error', () => { clearTimeout(timer); reject(Error('CDP connection failed')); }, { once: true });
    });
  } catch (error) {
    ws.close();
    throw error;
  }
  return {
    targetId: targets[0].id,
    on: (event, handler) => listeners.set(event, handler),
    close: () => ws.close(),
    send(method, params = {}, timeout = 15_000) {
      return new Promise((resolve, reject) => {
        if (ws.readyState !== WebSocket.OPEN) return reject(Error(`CDP socket not open: ${method}`));
        const finish = (fn, value) => { clearTimeout(timer); pending.delete(n); fn(value); };
        const n = ++id;
        const timer = setTimeout(() => finish(reject, Error(`CDP timeout: ${method}`)), timeout);
        pending.set(n, { method, resolve: value => finish(resolve, value), reject: error => finish(reject, error) });
        try { ws.send(JSON.stringify({ id: n, method, params })); }
        catch (error) { finish(reject, error); }
      });
    },
  };
}

const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');
const equal = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const stack = error => String(error.stack ?? error);

const geometrySelectors = {
  home: ['body', 'main', '#rail', '.bar', '#wb-mode-badge', '.wb-nav-btn', '.wb-nav-icon', '#bots button', '#bots .avatar',
    '#rail-settings-btn', '.wb-view', '.wb-home-hero', '.wb-greeting', '.wb-chat-card', '.wb-chat-form textarea', '#wb-home-cards .wb-card', '#wb-name-form'],
  skills: ['[data-view-panel=skills] .wb-screen-head h2', '.wb-toolbar', '.wb-split', '#wb-skills-list .wb-card', '#wb-skill-detail'],
  workspace: ['.wb-panel-banner', '.workspace', '.well', '.well h1', '.well .prompt', '.dock', '#companion', '#companion svg', '#activity .line', '#status'],
  portable: ['#wb-pack-form', '#pk-folder', '#pk-mode', '#wb-pack-cmds', '#wb-pack-cmds .wb-card:nth-child(1)',
    '#wb-pack-cmds .wb-card:nth-child(2)', '#wb-pack-cmds .wb-card:nth-child(3)', '#wb-pack-cmds .wb-card:nth-child(4)',
    '#wb-pack-cmds .wb-card:nth-child(4) p', '#wb-pack-cmds .wb-card:nth-child(4) .wb-cmd-box',
    '#wb-pack-cmds .wb-card:nth-child(4) .wb-cmd', '.wb-caveat-box'],
};

async function capture(opts) {
  const repo = await realpath(fileURLToPath(new URL('../..', import.meta.url)));
  const requestedOut = resolve(opts['--out']);
  const out = join(await realpath(dirname(requestedOut)), basename(requestedOut));
  assert(!within(repo, out), '--out must be a scratch directory outside the checkout');
  const ref = opts['--reference-dir'] && await realpath(opts['--reference-dir']);
  assert(!ref || !within(ref, out), '--out must be outside the reference directory');
  const entry = new URL(opts['--url'] ?? (ref ? pathToFileURL(join(ref, 'index.html')).href : `${origin}/index.html`));
  assert(ref || entry.href === `${origin}/index.html` || isLoopback(entry), 'Attached page URL must be the Desktop origin or literal IPv4 loopback');
  assert(!entry.search && !entry.hash, 'Capture entry must not use query strings or fragments');
  const pinned = new Map();
  if (ref) {
    for (const name of assets) {
      const path = await realpath(join(ref, name));
      assert(within(ref, path), `Asset escapes pinned reference directory: ${name}`);
      pinned.set(name, await readFile(path));
    }
  }
  const baseline = opts['--compare'] && JSON.parse(await readFile(opts['--compare'], 'utf8'));
  if (baseline) assert.equal(baseline.schema, 1, 'Unsupported comparison baseline schema');
  await mkdir(out);
  const settings = { entry: entry.href, origin: entry.origin, source: ref ?? null,
    mode: ref ? (entry.protocol === 'file:' ? 'chrome-file' : 'chrome-pinned-origin') : 'attached',
    endpoint: opts['--cdp'] ?? null, compare: opts['--compare'] ?? null, viewport, widths, fixedDate,
    locale: 'en-US', timezone: 'UTC', colorScheme: 'light', reducedMotion: 'reduce', displayName,
    pinnedAssets: Object.fromEntries([...pinned].map(([name, bytes]) => [name, sha256(bytes)])) };
  const report = { schema: 1, settings, views: {}, geometry: {}, responsive: {}, pngs: {}, checks: [],
    network: { localRequests: [], externalPageRequests: [], blockedRequests: [], failures: [] },
    runtimeExceptions: [], browserErrors: [], errors: [] };
  let profile, child, childDone, cdp, preload, configured = false;
  const intercepts = new Set();
  const save = (name, data) => writeFile(join(out, name), JSON.stringify(data, null, 2) + '\n');
  try {
    let endpoint = opts['--cdp'];
    if (ref) {
      profile = await mkdtemp(join(out, 'chrome-profile-'));
      const chrome = opts['--chrome'] ?? (process.platform === 'win32' ? 'C:/Program Files/Google/Chrome/Application/chrome.exe' : 'google-chrome');
      child = spawn(chrome, ['--headless=new', '--remote-debugging-address=127.0.0.1', '--remote-debugging-port=0',
        `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', '--disable-background-networking',
        '--disable-component-update', '--disable-sync', '--disable-extensions', '--disable-domain-reliability',
        '--disable-client-side-phishing-detection', '--disable-breakpad', '--no-proxy-server',
        '--host-resolver-rules=MAP * ~NOTFOUND', 'about:blank'], { stdio: 'ignore', windowsHide: true });
      let ended;
      childDone = new Promise(resolve => {
        child.once('error', error => { ended = error; resolve(); });
        child.once('exit', (code, signal) => { ended = Error(`Chrome exited (${code ?? signal})`); resolve(); });
      });
      const port = await until('Chrome DevToolsActivePort', async () => {
        if (ended) throw ended;
        const text = await readFile(join(profile, 'DevToolsActivePort'), 'utf8').catch(error => {
          if (error.code !== 'ENOENT') throw error;
          return '';
        });
        return /^([0-9]+)\r?\n\/devtools\/browser\//.exec(text)?.[1];
      });
      endpoint = `http://127.0.0.1:${port}`;
    }
    cdp = await connect(endpoint, opts['--target-id'], entry.href);
    const { send, on } = cdp;
    settings.targetId = cdp.targetId;
    settings.browser = await send('Browser.getVersion');
    const js = async expression => {
      const result = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
      if (result.exceptionDetails) throw Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
      return result.result.value;
    };
    const assetName = raw => {
      const url = new URL(raw);
      if (url.search || url.hash || url.username || url.password) return null;
      if (entry.protocol === 'file:') {
        for (const name of assets) if (url.href === new URL(name, entry).href) return name;
      } else if (url.origin === entry.origin) {
        const prefix = new URL('.', entry).pathname;
        const name = url.pathname.slice(prefix.length);
        if (url.href === entry.href) return 'index.html';
        if (url.pathname.startsWith(prefix) && assets.has(name)) return name;
      }
      return null;
    };
    const embedded = url => url.startsWith('data:');
    const external = url => !embedded(url) && !assetName(url) && (entry.protocol === 'file:' || new URL(url).origin !== entry.origin);
    const noteExternal = (url, type) => {
      if (!report.network.externalPageRequests.some(item => item.url === url && item.type === type)) {
        report.network.externalPageRequests.push({ url, type });
      }
    };
    const requests = new Map();
    on('Network.requestWillBeSent', ({ requestId, request, type }) => {
      requests.set(requestId, request.url);
      const name = assetName(request.url);
      if (name) report.network.localRequests.push(name);
      if (external(request.url)) noteExternal(request.url, type);
    });
    on('Network.webSocketCreated', ({ url }) => noteExternal(url, 'WebSocket'));
    on('Network.loadingFailed', ({ requestId, errorText, blockedReason }) => {
      report.network.failures.push({ url: requests.get(requestId) ?? null, errorText, blockedReason });
    });
    on('Runtime.exceptionThrown', ({ exceptionDetails: e }) => {
      report.runtimeExceptions.push({ text: e.text, description: e.exception?.description, url: e.url, line: e.lineNumber, column: e.columnNumber });
    });
    on('Log.entryAdded', ({ entry: e }) => {
      if (e.level === 'error') report.browserErrors.push({ source: e.source, text: e.text, url: e.url });
    });
    on('Fetch.requestPaused', ({ requestId, request, resourceType }) => {
      const job = (async () => {
        const { url, method } = request;
        const name = assetName(url);
        if (method === 'GET' && (name || embedded(url))) {
          if (name && settings.mode === 'chrome-pinned-origin') {
            return send('Fetch.fulfillRequest', { requestId, responseCode: 200, body: pinned.get(name).toString('base64'),
              responseHeaders: [{ name: 'Content-Type', value: `${mimeTypes[name.split('.').at(-1)]}; charset=utf-8` },
                { name: 'Cache-Control', value: 'no-store' }] });
          }
          return send('Fetch.continueRequest', { requestId });
        }
        if (external(url)) noteExternal(url, resourceType);
        report.network.blockedRequests.push({ url, method, resourceType });
        // Chromium may probe favicon.ico even though the reference does not ship one.
        if (new URL(url).pathname === '/favicon.ico' && new URL(url).origin === entry.origin && !external(url)) {
          return send('Fetch.fulfillRequest', { requestId, responseCode: 404, body: '' });
        }
        return send('Fetch.failRequest', { requestId, errorReason: 'BlockedByClient' });
      })().catch(error => report.errors.push(stack(error))).finally(() => intercepts.delete(job));
      intercepts.add(job);
    });
    configured = true;
    await send('Page.enable');
    await send('Runtime.enable');
    await send('Log.enable');
    await send('Network.enable');
    await send('Network.setCacheDisabled', { cacheDisabled: true });
    await send('Network.setBypassServiceWorker', { bypass: true });
    await send('Fetch.enable', { patterns: [{ urlPattern: '*', requestStage: 'Request' }] });
    if (ref) await send('Network.emulateNetworkConditions', { offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0 });
    await send('Emulation.setTimezoneOverride', { timezoneId: settings.timezone });
    await send('Emulation.setLocaleOverride', { locale: settings.locale });
    await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: settings.reducedMotion },
      { name: 'prefers-color-scheme', value: settings.colorScheme }] });
    report.viewportProbes = {};
    const resize = async width => {
      // WebView2 can round odd CSS widths at fractional host scale. Measure the
      // actual viewport and media query, never silently count the adjacent case.
      const probes = report.viewportProbes[width] ??= [];
      for (const requested of [width, width - 1, width + 1]) {
        await send('Emulation.setDeviceMetricsOverride', { ...viewport, width: requested });
        const result = await js(`(async () => {
          await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          return { innerWidth, innerHeight, devicePixelRatio, outerWidth,
            clientWidth: document.documentElement.clientWidth,
            mediaMatches: matchMedia('(width: ${width}px)').matches,
            visualWidth: visualViewport.width, visualScale: visualViewport.scale };
        })()`);
        probes.push({ requested, ...result });
        if (result.innerWidth === width && result.innerHeight === viewport.height && result.mediaMatches) return true;
      }
      return false;
    };
    assert(await resize(viewport.width), 'Cannot render the requested desktop viewport');
    ({ identifier: preload } = await send('Page.addScriptToEvaluateOnNewDocument', { source: `(() => {
      if (location.href !== ${JSON.stringify(entry.href)}) return;
      const NativeDate = Date;
      const now = NativeDate.parse(${JSON.stringify(fixedDate)});
      // A proxy preserves instanceof, explicit date arguments, parse and UTC.
      window.Date = new Proxy(NativeDate, {
        apply: () => new NativeDate(now).toString(),
        construct: (target, args, ctor) => Reflect.construct(target, args.length ? args : [now], ctor),
        get: (target, key, receiver) => key === 'now' ? () => now : Reflect.get(target, key, receiver),
      });
      // Stage fixture preferences before application scripts read them. Keep the
      // previous values in the page so attached runs can restore them on detach.
      const prefs = [
        ['crew_workspace.workbench.v1', ${JSON.stringify(JSON.stringify({ displayName, tintHue: 295 }))}],
        ['crew_workspace.tint', null], ['crew.planner.v1', null],
      ];
      let previous = [];
      const put = (key, value) => value === null ? localStorage.removeItem(key) : localStorage.setItem(key, value);
      const key = Symbol.for(${JSON.stringify(fixtureCleanup)});
      Object.defineProperty(window, key, { configurable: true, value() {
        window.Date = NativeDate;
        delete window[key];
        for (const [name, value] of previous) put(name, value);
      } });
      try {
        previous = prefs.map(([name]) => [name, localStorage.getItem(name)]);
        for (const [name, value] of prefs) put(name, value);
      } catch {}
    })();` }));
    const nav = await send('Page.navigate', { url: entry.href });
    assert(!nav.errorText, nav.errorText);
    await until('Build 23 document and navigation', () => js(`location.href === ${JSON.stringify(entry.href)} &&
      document.readyState === 'complete' && !!document.querySelector('#wb-home-cards .wb-card')`));
    const settle = () => js(`(async () => {
      await document.fonts.ready;
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      if (document.fonts.status !== 'loaded') throw Error('Fonts are still loading');
      return true;
    })()`);
    const click = selector => js(`document.querySelector(${JSON.stringify(selector)}).click()`);
    const select = name => click(`[data-view="${name}"]`);
    const styles = selectors => js(`Object.fromEntries(${JSON.stringify(selectors)}.map(s => {
      const e = document.querySelector(s);
      if (!e) return [s, null];
      const c = getComputedStyle(e), b = e.getBoundingClientRect();
      return [s, { rect: [b.x, b.y, b.width, b.height].map(Math.round),
        css: Object.fromEntries(['backgroundColor','color','fontSize','fontWeight','fontFamily','borderRadius',
          'borderTopColor','padding','gap','gridTemplateColumns'].map(key => [key, c[key]])) }];
    }))`);
    async function shot(name, width, full) {
      await settle();
      const { cssContentSize: content } = await send('Page.getLayoutMetrics');
      const height = full ? Math.ceil(Math.max(content.height, viewport.height)) : viewport.height;
      // CDP's visual client width excludes a classic scrollbar; the clip does not.
      assert.equal(await js('innerWidth'), width, `${name}: unexpected device viewport width`);
      const { data } = await send('Page.captureScreenshot', { format: 'png', fromSurface: true, captureBeyondViewport: full,
        clip: { x: 0, y: 0, width, height, scale: 1 } });
      const bytes = Buffer.from(data, 'base64');
      assert.equal(bytes.toString('hex', 0, 8), '89504e470d0a1a0a');
      assert.equal(bytes.readUInt32BE(16), width, name);
      assert.equal(bytes.readUInt32BE(20), height, name);
      const file = `${name}.png`;
      await writeFile(join(out, file), bytes);
      report.pngs[name] = { file, width, height, bytes: bytes.length, sha256: sha256(bytes) };
    }
    assert.deepEqual(await js(`Array.from(document.querySelectorAll('[data-view]'), e => e.dataset.view)`), views);
    assert.equal(await js(`new Date().toISOString()`), fixedDate);
    assert.equal(await js(`document.querySelector('#set-name-input').value`), displayName);
    assert(await js(`document.querySelector('#wb-greeting').textContent.includes(${JSON.stringify(displayName)})`));
    if (ref) assert.equal(await js('navigator.onLine'), false);
    for (const name of views) {
      await select(name);
      await settle();
      const state = await js(`(() => {
        const e = document.querySelector('[data-view-panel="${name}"]');
        return { visible: [...document.querySelectorAll('[data-view-panel]')].filter(n => !n.hidden).map(n => n.dataset.viewPanel),
          current: document.querySelector('[data-view][aria-current=page]')?.dataset.view,
          cards: [...e.querySelectorAll('.wb-card')].map(c => c.querySelector('h2,h3')?.textContent ?? ''),
          disabled: [...e.querySelectorAll('button:disabled')].map(b => b.textContent.trim()) };
      })()`);
      assert.deepEqual(state.visible, [name]);
      assert.equal(state.current, name);
      report.views[name] = state;
      if (geometrySelectors[name]) report.geometry[name] = await styles(geometrySelectors[name]);
      await shot(name, viewport.width, true);
    }
    assert.equal(report.views.home.cards.length, 6);
    assert.equal(await js(`document.querySelectorAll('#wb-settings-guardrails button:disabled').length`), 2);
    await select('readiness');
    assert(await js(`document.querySelector('#wb-readiness-start-disabled').disabled && document.querySelectorAll('#wb-milestone-gates .wb-card').length === 6`));
    await select('skill-creator');
    assert(await js(`document.querySelector('[data-view-panel=skill-creator] button:disabled').textContent.includes('Approve') &&
      document.querySelector('[data-view-panel=skill-creator] .wb-validation-out').textContent.includes('Validation failed')`));
    report.checks.push('Synthetic name and six Home cards', 'Nine navigation panels', 'Settings guardrails disabled',
      'Readiness start disabled and six milestone gates', 'Skill Creator invalid draft and disabled approval');
    for (const width of widths) {
      if (!await resize(width)) {
        report.errors.push(`Cannot render exact responsive viewport ${width}px`);
        continue;
      }
      await select('workspace');
      await shot(`workspace-${width}`, width, false);
      const workspace = await styles(['#rail', '.workspace']);
      await select('skills');
      await shot(`skills-${width}`, width, false);
      const skills = await styles(['.wb-split']);
      const dimensions = await js(`({ pageWidth: document.documentElement.scrollWidth, clientWidth: document.documentElement.clientWidth })`);
      report.responsive[width] = { ...dimensions, ...workspace, ...skills };
      assert.equal(dimensions.pageWidth, dimensions.clientWidth, `Horizontal overflow at ${width}px`);
    }
    report.checks.push('Responsive workspace and skills at seven breakpoint widths');
    assert(await resize(viewport.width), 'Cannot restore the desktop viewport');
    await select('home');
    await settle();
    if (opts['--controls']) {
      await select('workspace');
      // Freeze only this disposable run's scheduled steps. Original synchronous
      // Start renders the running stripe; reduced motion fixes its pixels.
      await js(`(() => {
        const timer = window.setTimeout;
        try { window.setTimeout = () => 0; document.querySelector('#primary').click(); }
        finally { window.setTimeout = timer; }
      })()`);
      const stripe = '#activity .action:not(.done) span[aria-hidden=true]';
      const railWidth = () => js(`document.querySelector('#rail').getBoundingClientRect().width`);
      assert.equal(await railWidth(), 276);
      assert.equal(await js(`document.querySelector('#primary').dataset.state`), 'running');
      report.controlStripeBounds = await js(`(() => {
        const r = document.querySelector(${JSON.stringify(stripe)}).getBoundingClientRect();
        if (r.height !== 3 || r.width <= 0) throw Error('Running stripe geometry changed');
        return [Math.floor(r.left), Math.floor(r.top), Math.ceil(r.right), Math.ceil(r.bottom)];
      })()`);
      await shot('control-before', viewport.width, false);
      try {
        await js(`document.body.style.gridTemplateColumns = '220px 1fr'`);
        assert.equal(await railWidth(), 220);
        await shot('control-rail-220', viewport.width, false);
      } finally {
        await js(`document.body.style.removeProperty('grid-template-columns')`);
      }
      try {
        await js(`document.querySelector(${JSON.stringify(stripe)}).style.visibility = 'hidden'`);
        await shot('control-stripe-hidden', viewport.width, false);
      } finally {
        await js(`document.querySelector(${JSON.stringify(stripe)}).style.removeProperty('visibility')`);
      }
      assert.equal(await railWidth(), 276);
      await shot('control-restored', viewport.width, false);
      await select('home');
    }
    await Promise.all([...intercepts]);
    assert(!report.network.externalPageRequests.length, 'External page access attempted (see measurements.json)');
    const unexpected = report.network.blockedRequests.filter(r => new URL(r.url).pathname !== '/favicon.ico');
    assert(!unexpected.length, 'Unexpected resource requests were blocked (see measurements.json)');
    assert(!report.runtimeExceptions.length, 'Uncaught page exceptions (see measurements.json)');
    if (baseline) {
      report.comparison = {
        sameOrigin: settings.origin !== 'null' && baseline.settings.origin === settings.origin,
        sameFixture: ['viewport', 'widths', 'fixedDate', 'locale', 'timezone', 'colorScheme', 'reducedMotion', 'displayName']
          .every(key => equal(settings[key], baseline.settings[key])),
        viewsChanged: views.filter(name => !equal(report.views[name], baseline.views[name])),
        geometryChanged: Object.keys(report.geometry).filter(name => !equal(report.geometry[name], baseline.geometry[name])),
        responsiveChanged: widths.filter(width => !equal(report.responsive[width], baseline.responsive[width])),
        screenshots: Object.fromEntries([...new Set([...Object.keys(report.pngs), ...Object.keys(baseline.pngs)])].map(name => {
          const current = report.pngs[name], prior = baseline.pngs[name];
          return [name, !current || !prior ? 'missing' : current.sha256 === prior.sha256 ? 'identical' : 'different'];
        })),
      };
    }
  } catch (error) {
    report.errors.push(stack(error));
  } finally {
    if (cdp) {
      const tidy = async (method, params) => {
        try { await cdp.send(method, params, 2000); }
        catch (error) { report.errors.push(`Cleanup: ${error.message}`); }
      };
      if (ref) {
        // Browser.close can close the socket before sending a reply.
        await cdp.send('Browser.close', {}, 2000).catch(() => {});
      } else if (configured) {
        if (preload) {
          await tidy('Page.removeScriptToEvaluateOnNewDocument', { identifier: preload });
          try {
            const { exceptionDetails } = await cdp.send('Runtime.evaluate', {
              expression: `window[Symbol.for(${JSON.stringify(fixtureCleanup)})]?.()`,
            }, 2000);
            if (exceptionDetails) throw Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
          } catch (error) { report.errors.push(`Fixture cleanup: ${error.message}`); }
        }
        await tidy('Emulation.clearDeviceMetricsOverride');
        await tidy('Emulation.setEmulatedMedia', { features: [] });
        await tidy('Emulation.setTimezoneOverride', { timezoneId: '' });
        await tidy('Emulation.setLocaleOverride', {});
        await Promise.all([...intercepts]);
        await tidy('Fetch.disable');
        await tidy('Network.setCacheDisabled', { cacheDisabled: false });
        await tidy('Network.setBypassServiceWorker', { bypass: false });
      }
      cdp.close();
    }
    if (child && child.exitCode === null && child.signalCode === null) {
      await Promise.race([childDone, sleep(2000, undefined, { ref: false })]);
      if (child.exitCode === null && child.signalCode === null) child.kill();
      await Promise.race([childDone, sleep(2000, undefined, { ref: false })]);
    }
    if (profile) {
      try { await rm(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 }); }
      catch (error) { report.errors.push(`Profile cleanup: ${stack(error)}`); }
    }
    report.network.localRequests = [...new Set(report.network.localRequests)].sort();
    report.ok = report.errors.length === 0;
    await Promise.all([save('settings.json', settings), save('measurements.json', report)]);
  }
  console.log(JSON.stringify({ out, ok: report.ok, views: Object.keys(report.views), widths: Object.keys(report.responsive).map(Number),
    screenshots: Object.keys(report.pngs).length, externalRequests: report.network.externalPageRequests.length,
    uncaughtExceptions: report.runtimeExceptions.length, errors: report.errors, comparison: report.comparison }, null, 2));
  if (!report.ok) process.exitCode = 1;
}

if (process.argv.includes('--help')) console.log(usage);
else {
  try { await capture(options(process.argv.slice(2))); }
  catch (error) { console.error(`${error.message}\n\n${usage}`); process.exitCode = 1; }
}
