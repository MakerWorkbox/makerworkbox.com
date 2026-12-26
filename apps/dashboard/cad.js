// Dashboard only. Opens models in the SCAD editor and puts its models into the print queue.
(() => {
  const address = '/cad/';
  const editors = new Set();
  // Models that the editor has not confirmed. A frame that loads again would lose them.
  const waiting = new Map();
  function sendTheme() {
    const theme = document.documentElement.dataset.theme;
    // The viewport samples CSS colors before React applies the new document theme.
    for (const editor of editors) {
      editor.document.documentElement.dataset.theme = theme;
      editor.postMessage({ type: 'theme', theme },location.origin);
    }
  }
  new MutationObserver(sendTheme).observe(document.documentElement, { attributeFilter: ['data-theme'] });

  addEventListener('message', async ({ source, origin, data }) => {
    const isEditor = [...document.querySelectorAll('iframe')].some(
      (frame) => frame.contentWindow === source && frame.getAttribute('src').startsWith(address),
    );
    if (!isEditor || origin !== location.origin || data?.source !== 'makerworkbox-scad') return;
    if (data.type === 'ready') {
      editors.add(source);
      document.querySelector('#scad-templates button:nth-child(2)').disabled = false;
      sendTheme();
      source.postMessage({
        type: 'actions',
        actions: [{ action: 'queue', label: 'Add to print queue', format: 'stl' }],
      }, location.origin);
      waiting.forEach(({ message, target }) => {
        if (target === source) source.postMessage(message,location.origin);
      });
    } else if (data.type === 'reply' && waiting.has(data.id)) {
      const pending = waiting.get(data.id);
      if (pending.target !== source) return;
      waiting.delete(data.id);
      if (data.ok && !pending.local) window.acceptTemplate(pending);
      if (!data.ok) alert(data.error || 'The SCAD editor could not open the model.');
    } else if (data.type === 'action' && data.action === 'queue') {
      const { make3mf } = await import('/bins/three-mf.js');
      // The editor returns the main filename even if the project has been renamed.
      const isCase = /^rugged-(window-)?\d+x\d+-\d+u-\d+u-/.test(data.name);
      const credit = isCase ? (await import('/bins/cases/case-model.js')).attribution : '';
      const blob = new Blob([make3mf(new Uint8Array(data.data), credit)]);
      window.enqueuePrint({ name: data.project || data.name, blob, kind: 'bin' });
    }
  });

  const importPanel = document.querySelector('#model-import');
  const filePicker = importPanel.querySelector('input');
  importPanel.querySelector('button').onclick = () => filePicker.click();
  filePicker.onchange = async () => {
    const [file] = filePicker.files;
    filePicker.value = '';
    if (!file) return;
    const note = importPanel.querySelector('span');
    note.textContent = '';
    try {
      if (!/\.scad$/i.test(file.name) || file.size > 1000000) throw Error('Choose a .scad file up to 1 MB.');
      const text = await file.text();
      const id = crypto.randomUUID();
      const message = {type: 'open', id, main: file.name, files: {[file.name]: text}};
      const target = window.selectEditor(false);
      waiting.set(id,{message,target,local:true});
      if(editors.has(target)) target.postMessage(message,location.origin);
    } catch (error) {
      note.textContent = error.message;
    }
  };

  // The library stays as it is. The main file has the settings and the call that makes the model, so
  // that both can be changed. `library` is the path of a file in `files`. Fonts among the files can be
  // used in the model.
  window.editModel = ({ name, files, library, settings, call, template, choices: hints }) => {
    const code =
      typeof files[library] === 'string' ? files[library] : new TextDecoder().decode(files[library]);
    const assignments = Object.entries(settings).map(([key, value]) => {
      // The choices and limits that the library gives for a setting are used here too.
      const choices = hints?.[key] ?? code.match(
        new RegExp('^\\s*' + key + '\\s*=[^;\\n]*;[ \\t]*(//[ \\t]*\\[.*\\])', 'm'),
      )?.[1];
      return key + ' = ' + JSON.stringify(value) + ';' + (choices ? ' ' + choices : '');
    });
    let main = name + '.scad';
    while (main in files) main = 'my-' + main;
    const fonts = Object.keys(files)
      .filter((path) => path.endsWith('.ttf'))
      .map((path) => 'use <' + path + '>');
    const source = [
      ...fonts,
      'include <' + library + '>',
      '',
      '/* [Settings] */',
      ...assignments,
      '',
      call.trim(),
      '',
    ].join('\n');
    const id = crypto.randomUUID();
    const message = { type: 'open', id, name, main, files: { ...files, [main]: source } };
    // Generated models include libraries and fonts. Use the persistent project editor.
    const target = window.selectEditor(true);
    waiting.set(id, { message, name, template, target });
    if (editors.has(target)) target.postMessage(message,location.origin);
  };
})();
