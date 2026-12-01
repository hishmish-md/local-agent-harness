// QA-only loopback CDP journey for the relocated reference shell. Node 22+.
import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const [endpoint, mode, receiptPath, tracePath] = process.argv.slice(2);
assert(/^http:\/\/127\.0\.0\.1:[0-9]{1,5}$/.test(endpoint));
assert(['stop', 'advance', 'missing', 'blocked'].includes(mode));
const origin = 'https://crew.local';
const entry = `${origin}/index.html`;
const response = await fetch(`${endpoint}/json/list`, { redirect: 'error', signal: AbortSignal.timeout(5000) });
assert(response.ok);
const targets = (await response.json()).filter(p => p.type === 'page' && p.url === entry);
assert.equal(targets.length, 1);
const url = new URL(targets[0].webSocketDebuggerUrl);
assert.equal(url.host, new URL(endpoint).host);
assert.equal(url.protocol, 'ws:');
assert(url.pathname.startsWith('/devtools/page/'));
const ws = new WebSocket(url);
await new Promise((resolve, reject) => {
  const timer = setTimeout(() => reject(Error('CDP connection timed out')), 5000);
  ws.addEventListener('open', () => { clearTimeout(timer); resolve(); }, { once: true });
  ws.addEventListener('error', () => { clearTimeout(timer); reject(Error('CDP connection refused')); }, { once: true });
});
let id = 0;
const pending = new Map();
const requests = [];
ws.addEventListener('message', ({ data }) => {
  const message = JSON.parse(data);
  if (message.method === 'Network.requestWillBeSent') requests.push(message.params.request.url);
  pending.get(message.id)?.(message);
});
function send(method, params = {}) {
  return new Promise((resolve, reject) => {
    const n = ++id;
    const timer = setTimeout(() => { pending.delete(n); reject(Error(`CDP timed out: ${method}`)); }, 8000);
    pending.set(n, message => {
      clearTimeout(timer); pending.delete(n);
      if (message.error) reject(Error(`${method}: ${JSON.stringify(message.error)}`));
      else resolve(message.result);
    });
    ws.send(JSON.stringify({ id: n, method, params }));
  });
}
async function js(expression) {
  const value = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (value.exceptionDetails) throw Error(value.exceptionDetails.exception?.description || value.exceptionDetails.text);
  return value.result.value;
}
async function wait(label, check, timeout = 5000) {
  const end = Date.now() + timeout;
  do {
    const result = await check();
    if (result) return result;
    await delay(80);
  } while (Date.now() < end);
  throw Error(`Timed out waiting for ${label}`);
}
async function click(selector) {
  const sel = JSON.stringify(selector);
  const point = await wait(`clickable ${selector}`, () => js(`(async () => {
    const e = document.querySelector(${sel});
    if (!e || e.disabled) return null;
    e.scrollIntoView({block:'center',behavior:'instant'});
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const r = e.getBoundingClientRect();
    const x = r.x+r.width/2, y = r.y+r.height/2;
    return e.contains(document.elementFromPoint(x,y)) ? [x,y] : null;
  })()`));
  const [x, y] = point;
  await send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
  await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
}
const stateExpr = `document.querySelector('#crew-local-status')?.dataset.state`;
const state = status => wait(status, () => js(`${stateExpr} === ${JSON.stringify(status)}`), status === 'preview' ? 150000 : 6000);
const noFile = path => assert.rejects(readFile(path), { code: 'ENOENT' });
const trace = async () => (await readFile(tracePath, 'utf8')).trim().split(/\r?\n/).map(row => row.split(' ')[1]);
const post = object => js(`window.ipc.postMessage(${JSON.stringify(JSON.stringify(object))}); true`);
const pendingPath = join(dirname(receiptPath), 'stop-requested.json');
try {
  await send('Network.enable');
  // The packaged UI must function without CDP request interception here.
  await click('a[href="sample-stop-receipt.html"]');
  await wait('canonical standalone receipt', () => js(`location.href === '${origin}/sample-stop-receipt.html' && document.readyState === 'complete'`));
  assert.match(await js('document.body.innerText'), /Stop (requested|receipt)/i);
  await send('Page.navigate', { url: entry });
  await wait('home after receipt', () => js(`location.href === '${entry}' && !!document.querySelector('#wb-home-cards .wb-card')`));
  assert.equal(await js('window.isSecureContext'), true);
  // Same-origin unknown resource must be refused by the shell, not resolved from disk.
  await send('Network.setCacheDisabled', { cacheDisabled: true });
  const result = await js(`(async () => {
    const image = new Image();
    return await new Promise(resolve => { image.onerror=()=>resolve('refused'); image.onload=()=>resolve('loaded'); image.src='/missing-test-asset.png'; });
  })()`);
  assert.equal(result, 'refused');
  const key = { key: 'L', code: 'KeyL', modifiers: 10, windowsVirtualKeyCode: 76 };
  await send('Input.dispatchKeyEvent', { type: 'keyDown', ...key });
  await send('Input.dispatchKeyEvent', { type: 'keyUp', ...key });
  await state('idle');
  assert.equal(await js(`document.querySelector('#crew-local-approve').disabled && document.querySelector('#crew-local-advance').disabled`), true);
  await noFile(receiptPath);
  await click('#crew-local-generate');
  if (mode === 'missing') {
    await state('generation_failed');
    const events = await trace();
    assert.deepEqual(events, ['generation_requested']);
    await noFile(receiptPath);
    console.log('PASS: relocated shell opened pinned assets; missing model refused without preview, dispatch or receipt');
  } else {
    await state('preview');
    const preview = await js(`document.querySelector('#crew-local-console pre').textContent`);
    const [, generation, digest] = preview.match(/Generation: (\d+)\nPlan: ([a-f0-9]{64})/);
    await post({action:'approve', generation:Number(generation)+1, digest});
    await post({action:'advance'});
    await delay(180);
    assert.equal(await js(stateExpr), 'preview');
    assert(!(await trace()).some(event => event.startsWith('dispatch_')));
    await click('#crew-local-approve');
    await state('started');
    await noFile(receiptPath);
    if (mode === 'blocked') await writeFile(receiptPath, 'SYNTHETIC SENTINEL', {flag:'wx'});
    if (mode !== 'advance') {
      await click('#crew-local-stop');
      await state('stop_requested');
      const pendingReceipt = JSON.parse(await readFile(pendingPath));
      assert.equal(pendingReceipt.status, 'stop_requested');
      assert.deepEqual(pendingReceipt.dispatches, ['first']);
      await post({action:'advance'});
      await post({action:'ack'});
      await delay(250);
      assert.equal(await js(stateExpr), 'stop_requested');
      await state('stop_confirmed');
    } else {
      await click('#crew-local-advance');
      await state('dispatched');
      await noFile(pendingPath);
    }
    const events = await trace();
    for (const [before, after] of [['generation_requested','model_hash_ok'], ['model_hash_ok','model_generate_ok'], ['model_generate_ok','native_validation_ok'], ['native_validation_ok','preview_ready'], ['preview_ready','dispatch_first']]) {
      assert(events.includes(before) && events.includes(after) && events.indexOf(before) < events.indexOf(after), events.join(' '));
    }
    const expected = mode === 'advance' ? ['first','second'] : ['first'];
    assert.deepEqual(events.filter(x => x.startsWith('dispatch_')), expected.map(x => `dispatch_${x}`));
    if (mode === 'blocked') {
      assert.equal(await readFile(receiptPath, 'utf8'), 'SYNTHETIC SENTINEL');
      assert(events.includes('receipt_save_failed'));
      assert.match(await js(`document.querySelector('#crew-local-console pre').textContent`), /Not saved\./);
    } else {
      const receipt = JSON.parse(await readFile(receiptPath));
      assert.deepEqual(receipt.dispatches, expected);
      assert.equal(receipt.completed, null);
      assert.equal(receipt.simulated, true);
      assert.equal(receipt.status, mode === 'advance' ? 'dispatched' : 'stop_confirmed');
      assert(events.includes('receipt_saved_and_verified'));
      await click('#crew-local-close');
      await js(`document.querySelector('#receipt-file').closest('details').open = true`);
      await send('DOM.enable');
      const { root } = await send('DOM.getDocument');
      const { nodeId } = await send('DOM.querySelector', { nodeId: root.nodeId, selector: '#receipt-file' });
      assert(nodeId);
      await send('DOM.setFileInputFiles', { nodeId, files: [receiptPath] });
      const reopened = await wait('original receipt viewer readback', () => js(`(() => {const t=document.querySelector('#controller-receipt').textContent;return /${mode === 'advance' ? 'second' : 'confirmed'}/i.test(t) ? t : '';})()`));
      assert.doesNotMatch(reopened, /not a supported|invalid|refused/i);
      console.log(reopened);
    }
    console.log(`PASS: ${mode}, fresh QAT preview, generation-bound consent, ${expected.join(' → ')}, ${mode === 'blocked' ? 'sentinel preserved' : 'receipt reopened'}`);
  }
  assert.deepEqual(requests.filter(u => !u.startsWith(`${origin}/`) && !u.startsWith('data:')), []);
} finally {
  ws.close();
}
