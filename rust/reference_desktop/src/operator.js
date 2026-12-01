(() => {
  'use strict';
  if (location.href !== 'https://crew.local/index.html' || window !== top) return;
  let dialog, status, preview, state, controls;
  const send = message => window.ipc.postMessage(JSON.stringify(message));
  const describe = {
    idle: 'No local preview generated. No steps queued.', generating: 'Generating a fresh preview with local Gemma QAT. No steps queued.',
    cancelling: 'Cancelling generation. No steps queued.', generation_failed: 'Local generation refused. No steps queued.',
    preview: 'Preview ready. No steps dispatched. Approval applies only to this preview.',
    started: 'First step dispatched in simulation only. Second step not dispatched.',
    stop_requested: 'Stop requested; not confirmed. Second step blocked.',
    stop_confirmed: 'Stop confirmed by simulated acknowledgment. Second step blocked.',
    dispatched: 'Both steps dispatched in simulation only. Completion not reported.',
    flow_refused: 'Simulation refused.',
  };
  function render(view) {
    state = view;
    if (!dialog) return;
    status.textContent = describe[view.status] || describe.flow_refused;
    status.dataset.state = view.status;
    preview.textContent = view.preview ? `1. Select fixture:button (first)\n2. Select fixture:button (second)\nGeneration: ${view.preview.generation}\nPlan: ${view.preview.digest}` : '';
    if (view.lastReceipt) preview.textContent = `${JSON.stringify(view.lastReceipt, null, 2)}\n${view.receiptSaved ? 'Saved and verified locally.' : 'Not saved.'}`;
    for (const [key, button] of Object.entries(controls)) button.disabled = !view[key];
  }
  addEventListener('crew-local-view', event => render(event.detail));
  function open() {
    if (!dialog) {
      dialog = document.createElement('dialog');
      dialog.id = 'crew-local-console';
      dialog.setAttribute('aria-labelledby', 'crew-local-title');
      dialog.style.cssText = 'color:#eef0f6;background:#17191f;width:min(600px,90vw);max-height:85vh;padding:24px;border:1px solid #9167ea;border-radius:14px';
      const title = document.createElement('h2');
      title.id = 'crew-local-title'; title.textContent = 'Local QAT — simulation only';
      status = document.createElement('p'); status.id = 'crew-local-status'; status.setAttribute('role', 'status');
      preview = document.createElement('pre'); preview.style.cssText = 'white-space:pre-wrap;overflow-wrap:anywhere';
      dialog.append(title, status, preview);
      controls = {};
      const add = (id, label, handle) => {
        const button = document.createElement('button');
        button.id = `crew-local-${id}`; button.textContent = label;
        button.addEventListener('click', handle); dialog.append(button); return button;
      };
      controls.canGenerate = add('generate', 'Generate preview', () => send({ action: 'generate' }));
      controls.canApprove = add('approve', 'Approve simulated plan', () => {
        const binding = state?.preview;
        if (binding) send({ action: 'approve', generation: binding.generation, digest: binding.digest });
      });
      controls.canStop = add('stop', 'Stop', () => send({ action: 'stop' }));
      controls.canAdvance = add('advance', 'Advance simulated step', () => send({ action: 'advance' }));
      add('close', 'Close', () => dialog.close());
      document.body.append(dialog);
    }
    if (!dialog.open) dialog.showModal();
    render(state || { status: 'idle', canGenerate: true });
  }
  addEventListener('keydown', event => {
    if (event.ctrlKey && event.shiftKey && !event.altKey && event.code === 'KeyL' && !event.repeat) {
      event.preventDefault(); open(); send({ action: 'status' });
    }
  });
})();
