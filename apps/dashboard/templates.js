// Template edits run in an isolated designer. The open tool, planner and original
// SCAD project keep their own state. Sending makes a new project in the editor.
(() => {
  const tools = ['#bins', '#storehouse', '#cases', '#gridclick', '#labels'].map((hash) =>
    document.querySelector('.rail a[href="' + hash + '"]'),
  );
  const boards = document.querySelector('.rail a[href="#enclosures"]');
  tools.push(boards);
  const recent = [];
  const bar = document.createElement('div');
  bar.id = 'scad-templates';
  bar.innerHTML =
    '<button type="button" aria-haspopup="dialog">Templates…</button><button type="button" disabled>Examples…</button><span></span>';
  const picker = document.createElement('dialog');
  picker.id = 'scad-picker';
  picker.setAttribute('aria-label', 'SCAD templates');
  picker.innerHTML =
    '<form method="dialog"><strong>SCAD templates</strong><button>Close</button></form><p>Choose a template, adjust the settings, then select Open copy in SCAD to create a new project. Existing code stays unchanged.</p><div></div><section></section>';
  document.body.append(bar, picker);
  const examples = bar.querySelectorAll('button')[1];
  examples.onclick = () => {
    const frame = document.querySelector('iframe[data-current-editor]');
    if (!frame?.contentDocument.querySelector('canvas[aria-label^="SCAD code"]')) {
      frame?.contentDocument.querySelector('.toolbar [aria-label="Examples"]')?.click();
      return;
    }
    const dialog = document.createElement('dialog');
    dialog.className = 'editor-examples';
    dialog.innerHTML = '<form method="dialog"><strong>SCAD examples</strong><button>Close</button></form>';
    const samples = {
      'Spacer': 'diameter = 24; // [10:50]\nheight = 8; // [2:30]\nbore = 6; // [2:9]\n$fn = 72;\ndifference() {\n    cylinder(d=diameter, h=height);\n    translate([0,0,-1]) cylinder(d=bore, h=height+2);\n}',
      'Mounting plate': 'width = 54; // [32:100]\ndepth = 28; // [22:60]\nthickness = 3; // [1:10]\ndifference() {\n    cube([width,depth,thickness]);\n    for(x=[6,width-6], y=[6,depth-6])\n        translate([x,y,-1]) cylinder(h=thickness+2,d=4,$fn=32);\n}',
      'Washer drawing': 'diameter = 32; // [20:80]\nbore = 8; // [2:16]\n$fn = 96;\ndifference() {\n    circle(d=diameter);\n    circle(d=bore);\n}',
    };
    for (const [name,code] of Object.entries(samples)) {
      const button = document.createElement('button');
      button.textContent = name;
      button.onclick = () => {
        const main = name + '.scad';
        frame.contentWindow.postMessage({ type:'open',main,files:{[main]:code} },location.origin);
        dialog.close();
      };
      dialog.append(button);
    }
    dialog.onclose = () => dialog.remove();
    document.body.append(dialog);
    dialog.showModal();
  };
  let draft;
  let suspended = false;
  const resume = document.createElement('button');
  resume.textContent = 'Resume draft';
  resume.hidden = true;
  resume.onclick = showDraft;
  examples.after(resume);
  function suspend() {
    suspended = Boolean(draft);
    resume.hidden = !draft;
    if (draft) draft.inert = true;
    const cad = document.querySelector('iframe[data-current-editor]');
    if (cad && location.hash === '#cad') cad.inert = false;

    bar.firstElementChild.textContent = 'Templates…';
    bar.firstElementChild.setAttribute('aria-haspopup', 'dialog');
    examples.hidden = false;
    bar.querySelector('span').textContent = '';
  }
  function route() {
    bar.hidden = location.hash !== '#cad';
    if (bar.hidden) picker.close();
    if (draft) {
      draft.inert = bar.hidden || suspended;
      if (!draft.inert) document.querySelector('iframe[data-current-editor]').inert = true;
    }
  }
  function open(tool, query, label) {
    if (draft && !confirm('Replace your current template draft? The edits in it will be lost.')) return;
    picker.close();
    draft?.remove();
    draft = document.createElement('iframe');
    draft.id = 'scad-draft';
    draft.title = 'Template · ' + tool.getAttribute('aria-label');
    draft.scadLabel = label;
    draft.src = tool.dataset.app + '?' + new URLSearchParams(query);
    draft.allow = 'clipboard-write';
    const frame = draft;
    draft.addEventListener(
      'load',
      () => {
        if (frame !== draft) return;
        const doc = draft.contentDocument;
        const edit = doc.querySelector('#cad,#edit-base,[data-scad]');
        if (edit) edit.textContent = 'Open copy in SCAD';
      },
      { once: true },
    );
    document.body.append(draft);
    showDraft();
  }
  function showDraft() {
    suspended = false;
    resume.hidden = true;
    draft.inert = false;
    examples.hidden = true;
    bar.firstElementChild.textContent = '← Return to SCAD';
    bar.firstElementChild.removeAttribute('aria-haspopup');
    bar.querySelector('span').textContent = 'Changes open as a new project.';
    document.querySelector('iframe[data-current-editor]').inert = true;
  }
  function add(parent, title, tool, query, label) {
    const button = document.createElement('button');
    button.textContent = title;
    button.onclick = () => open(tool, query, label);
    parent.append(button);
  }
  for (const tool of tools)
    add(picker.querySelector('div'), tool === boards ? 'Board enclosures' : tool.getAttribute('aria-label'), tool);
  bar.firstElementChild.onclick = () => {
    if (draft && !suspended) {
      suspend();
      return;
    }
    const section = picker.querySelector('section');
    section.replaceChildren();
    if (recent.length) {
      const title = document.createElement('h3');
      title.textContent = 'Reopen generator settings from this session';
      section.append(title);
      for (const item of recent) add(section, item.name, item.tool, item.query, item.label);
    }
    picker.showModal();
  };
  window.cancelTemplate = suspend;
  window.acceptTemplate = ({ name, template }) => {
    const tool = tools.find((t) => t.hash === template?.hash);
    if (tool) {
      const { query, label } = template;
      recent.unshift({ tool, name, query, label });
      if (recent.length > 10) recent.pop();
    }
    if (draft && template?.origin === draft) {
      draft.remove();
      draft = null;
    }
    suspend();
  };
  window.routeTemplates = route;
  route();
})();
