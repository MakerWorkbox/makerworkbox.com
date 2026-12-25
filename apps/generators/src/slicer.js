const apps = [
  ['OrcaSlicer', 'orcaslicer', 'orca'],
  ['Bambu Studio', 'bambustudio', 'bambu'],
  ['Creality Print', 'crealityprintlink', 'creality'],
];
function logo(id) {
  const ns = 'http://www.w3.org/2000/svg';
  const icon = document.createElementNS(ns, 'svg');
  icon.setAttribute('aria-hidden', 'true');
  icon.setAttribute('class', 'slicer-icon');
  icon.dataset.slicer = id;
  const mark = document.createElementNS(ns, 'use');
  mark.setAttribute('href', '/bins/slicers/marks.svg#' + id);
  icon.append(mark);
  return icon;
}
// Open a snapshot of the current export. Only Prepare transfers the model.
export function openSlicer(choices) {
  const dialog = document.createElement('dialog');
  dialog.className = 'slicer-picker';
  dialog.setAttribute('aria-labelledby', 'slicer-title');
  dialog.innerHTML = `
    <style>
      .slicer-picker { margin:auto; background:light-dark(white,#252b2f); color:light-dark(#173431,#e6eeeb); border:1px solid light-dark(#cfdad7,#61787b);
        padding:22px; width:min(440px,94vw); border-radius:14px; font:14px/1.5 system-ui; box-shadow:0 12px 56px #142f3033 }
      .slicer-picker::backdrop { background:#0a262385 }
      .slicer-picker h2 { margin:0; font:650 20px/1.3 system-ui; color:inherit }
      .slicer-picker p { margin:12px 0; font:14px/1.45 system-ui; color:light-dark(#455e60,#b6c6c4) }
      .slicer-picker :is(button,a,select) { display:flex; align-items:center; justify-content:center;
        width:100%; padding:9px; margin:8px 0 0; background:light-dark(white,#252b2f); color:light-dark(#075944,#96dec5); border:1px solid light-dark(#bfd3cc,#61787b);
        border-radius:7px; cursor:pointer; font:600 14px/1.4 system-ui; text-decoration:none }
      .slicer-picker button.primary, .slicer-picker .slicer-links a:first-child {background:#086651;color:white}
      .slicer-picker button:disabled {opacity:.6;cursor:wait}
      .slicer-picker :is(button,a):hover {box-shadow:inset 0 0 0 1px #086651}
      .slicer-picker :is(a,button) { box-sizing:border-box; gap:10px; min-height:44px; }
      .slicer-picker :is(.manual,.slicer-links a) { justify-content:flex-start; padding-inline:14px }
      .slicer-picker .slicer-icon { display:block; width:24px; height:24px; flex:none; fill:currentColor; stroke:none; color:light-dark(#344745,#d7e3df) }
      .slicer-picker .prepare {flex-wrap:wrap;gap:6px}
      .slicer-picker .prepare span {display:flex;gap:6px;margin-inline-end:4px}
      .slicer-picker [data-slicer="orca"] {--accent:light-dark(#007f76,#47dfca)}
      .slicer-picker [data-slicer="bambu"] {--accent:light-dark(#008834,#50de82)}
      .slicer-picker [data-slicer="creality"] {--accent:light-dark(#638500,#b3dc4e)}
      .slicer-picker [data-slicer="prusa"] {--accent:light-dark(#d9520b,#ff924e)}
      .slicer-picker [data-slicer="cura"] {--accent:light-dark(#007eb4,#50caff)}
      .slicer-picker :where(.primary,.slicer-links a:first-child) .slicer-icon {color:white}
      .slicer-picker :is(button,a):is(:hover,:focus-visible) .slicer-icon {color:var(--accent)}
      .slicer-picker :is(.primary,.slicer-links a:first-child):is(:hover,:focus-visible) .slicer-icon {
        background:light-dark(white,#252b2f); border-radius:4px; box-shadow:0 0 0 2px light-dark(white,#252b2f) }
      .slicer-picker small {display:block; margin:10px 0; color:inherit; line-height:1.4}
      .slicer-picker [hidden] { display:none }
    </style>
    <h2 id="slicer-title">Open in slicer</h2>
    <select aria-label="3MF project"></select>
    <p role="status">Checking direct links…</p>
    <button type="button" class="prepare primary" hidden>Prepare slicer links</button>
    <div class="slicer-links"></div>
    <button type="button" class="manual" data-app="prusa">Download 3MF for PrusaSlicer</button>
    <button type="button" class="manual" data-app="cura">Download 3MF for Cura</button>
    <small>PrusaSlicer only opens direct links from Printables and Thingiverse. Open the downloaded file in PrusaSlicer or Cura.</small>
    <button type="button" class="close-picker">Close</button>`;
  const find = (selector) => dialog.querySelector(selector);
  const select = find('select'),
    status = find('p'),
    links = find('.slicer-links');
  const prepare = find('.prepare'),
    downloads = [...dialog.querySelectorAll('.manual')];
  const preferred = window.currentPrinter?.()?.slicer;
  const direct = [...apps].sort((a, b) => (b[2] === preferred) - (a[2] === preferred));
  const icons = document.createElement('span');
  icons.append(...direct.map(([, , id]) => logo(id)));
  prepare.prepend(icons);
  for (const button of downloads) {
    button.prepend(logo(button.dataset.app));
    if (button.dataset.app === preferred) {
      button.classList.add('primary');
      prepare.classList.remove('primary');
      status.after(button);
    }
  }
  choices.forEach(({ title }, i) => select.add(new Option(title, String(i))));
  select.hidden = choices.length === 1;
  if (select.hidden) find('h2').textContent = 'Open in slicer · ' + choices[0].title;
  const controller = new AbortController();
  const { signal } = controller;
  let expiry,
    service,
    cached,
    started = false;
  function reset() {
    clearTimeout(expiry);
    links.replaceChildren();
    prepare.hidden = !service;
    status.textContent = service
      ? 'Upload this 3MF for OrcaSlicer, Bambu Studio or Creality Print. Anyone with the link can download it for five minutes without signing in.'
      : 'Direct links need a transfer server. Download the project and open it in your slicer.';
  }
  select.onchange = () => {
    cached = null;
    reset();
  };
  find('.close-picker').onclick = () => dialog.close();
  dialog.onclose = () => {
    clearTimeout(expiry);
    controller.abort();
    dialog.remove();
  };
  async function run(transfer) {
    started = true;
    const choice = choices[select.selectedIndex];
    select.disabled = prepare.disabled = true;
    for (const button of downloads) button.disabled = true;
    status.textContent = 'Preparing 3MF…';
    try {
      cached ??= await choice.get(signal);
      if (signal.aborted) return;
      const name = choice.name.replace(/[^a-zA-Z0-9_-]/g, '-').slice(0, 60) || 'model';
      if (!transfer) {
        const a = document.createElement('a');
        a.href = URL.createObjectURL(cached);
        a.download = name + '.3mf';
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 30000);
        status.textContent =
          'Open the downloaded 3MF in your slicer. Check the printer and material settings.';
        return;
      }
      if (cached.size > service.maxBytes) throw Error('Project too large for direct links.');
      status.textContent = 'Transferring 3MF…';
      const response = await fetch('/slicer/projects', {
        method: 'POST',
        body: cached,
        headers: { 'Content-Type': 'model/3mf' },
        signal,
      });
      if (!response.ok) throw Error('Transfer unavailable (' + response.status + ').');
      const { key, ttl } = await response.json();
      if (!/^(?:[a-f0-9]{32}){1,2}$/.test(key) || ttl !== 300) throw Error('Invalid transfer response.');
      const url = location.origin + '/slicer/projects/' + key + '/' + name + '.3mf';
      for (const [title, scheme, id] of direct) {
        const a = document.createElement('a');
        a.append(logo(id), 'Open in ' + title);
        a.href = scheme + '://open?file=' + url;
        links.append(a);
      }
      prepare.hidden = true;
      status.textContent =
        'Links expire in five minutes. Allow your browser to open the installed app. Check the printer and filaments before slicing.';
      expiry = setTimeout(reset, ttl * 1000);
    } catch (error) {
      status.textContent = error.message + ' Try the regular download.';
    } finally {
      select.disabled = prepare.disabled = false;
      for (const button of downloads) button.disabled = false;
    }
  }
  prepare.onclick = () => run(true);
  for (const button of downloads) button.onclick = () => run(false);
  document.body.append(dialog);
  dialog.showModal();
  fetch('/slicer/status', { signal, cache: 'no-store' })
    .then((r) => (r.ok ? r.json() : null))
    .then((data) => {
      service = data?.ttl === 300 && data.maxBytes > 0 ? data : null;
    })
    .catch(() => {})
    .finally(() => {
      if (!started) reset();
      else prepare.hidden = !service;
    });
}
