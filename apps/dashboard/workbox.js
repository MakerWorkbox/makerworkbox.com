import { layout, snapshot, loadLayout, choosePlan } from './layout.js';
import { projects, readShared } from './projects.js';
import { queue, enqueue, initializeQueue } from './queue.js';

const dialog = document.createElement('dialog');
dialog.id = 'wb';
dialog.setAttribute('aria-label', 'Maker Workbox projects');
dialog.innerHTML = `<div class="wb-head"><nav aria-label="Project tools">
<button data-panel="projects">Projects</button><button data-panel="layout">Layout</button>
<button data-panel="queue">Print queue</button><button id="profiles">Printers</button>
</nav><button aria-label="Close" id="dismiss">×</button></div>
<div id="wb-body"></div><p id="wb-note" role="status"></p>`;
document.body.append(dialog);
const body = dialog.querySelector('#wb-body');
function note(message = '') {
  dialog.querySelector('#wb-note').textContent = message;
}
function close() {
  dialog.close();
}
function open(tab) {
  const planning = tab === 'layout';
  if (planning && location.hash !== '#planner') location.hash = '#planner';
  if (planning !== dialog.classList.contains('planning')) {
    if (dialog.open) dialog.close();
    dialog.classList.toggle('planning', planning);
    dialog.setAttribute('aria-label', planning ? 'Bin planner' : 'Maker Workbox projects');
  }
  if (!dialog.open) planning ? dialog.show() : dialog.showModal();
  note();
  for (const b of dialog.querySelectorAll('[data-panel]'))
    b.setAttribute('aria-pressed', String(b.dataset.panel === tab));
  body.replaceChildren();
  const ui = { body, open, close, note, snapshot, loadLayout };
  ({ layout, queue, projects })[tab](ui);
  dialog.scrollTop = 0;
}
const initialized = initializeQueue();
window.enqueuePrint = async (...jobs) => {
  await initialized;
  enqueue(...jobs);
  open('queue');
};
await initialized;
document.querySelectorAll('[data-panel]').forEach((b) => {
  b.onclick = () => open(b.dataset.panel);
  b.disabled = false;
});
dialog.querySelector('#dismiss').onclick = close;
dialog.querySelector('#profiles').onclick = () => {
  close();
  document.querySelector('#workbox').focus();
  window.openPrinters();
};
const shared = () => readShared({ open, loadLayout, note });
function route() {
  if (location.hash === '#projects' || location.hash === '#queue') {
    const panel = location.hash.slice(1);
    history.replaceState(null, '', '#home');
    open(panel);
    return;
  }
  const shortcut = /^#planner-(hf|gf)$/.exec(location.hash);
  if (shortcut) {
    let message;
    try {
      message = choosePlan(shortcut[1]);
    } catch {
      history.replaceState(null, '', '#home');
      document.querySelector('#offline-note').textContent = 'Could not read the saved layout. Open Planner from the toolbar to check your layout.';
      window.dispatchEvent(new HashChangeEvent('hashchange'));
      return;
    }
    // Keep the shared Planner URL neutral so reload and history restore the current layout.
    history.replaceState(null, '', '#planner');
    open('layout');
    window.dispatchEvent(new HashChangeEvent('hashchange'));
    if (message) note(message);
    return;
  }
  const planning = dialog.classList.contains('planning');
  if (location.hash === '#planner') {
    if (!dialog.open || !planning) open('layout');
  } else {
    if (planning && dialog.open) close();
    shared();
  }
}
dialog.addEventListener('close', () => {
  if (!dialog.open && location.hash === '#planner') open('layout');
});
window.addEventListener('hashchange', route);
route();
