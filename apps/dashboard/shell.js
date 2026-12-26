import init, { picker, workspace_title } from './shell/makerworkbox_shell.js';

const trigger = document.querySelector('#workspace');
const menu = document.querySelector('#workspace-menu');
const input = menu.querySelector('input');
const results = menu.querySelector('section');
const home = document.querySelector('main');
const models = ['#bins', '#storehouse', '#gridclick', '#cases', '#enclosures'];
const icons = new Map(
  [...document.querySelectorAll('.rail a, .info')].map((a) => [a.hash, a.querySelector('svg')]),
);
icons.set('#customizer', icons.get('#bins'));
function icon(route) {
  return (icons.get(route) || document.querySelector('#home-icon').content.firstElementChild).cloneNode(true);
}
function search() {
  results.innerHTML = picker(location.hash, input.value);
  for (const link of results.querySelectorAll('a')) link.querySelector('i').append(icon(link.hash));
}
const templates = document.querySelector('#scad-templates');
const anchor = document.createComment('Template toolbar');
templates.before(anchor);
const wide = matchMedia('(min-width:1180px)');
function arrange() {
  if (wide.matches && location.hash === '#cad') trigger.after(templates);
  else anchor.after(templates);
  if (menu.matches(':popover-open')) menu.hidePopover();
}
function update() {
  arrange();
  const route = location.hash === '#credits' ? '#about' : location.hash;
  trigger.querySelector('span').textContent = workspace_title(route);
  trigger.querySelector('i').replaceChildren(icon(route));
  const library = route === '#customizer';
  home.classList.toggle('library', library);
  if (library) document.title = 'Customizer · Maker Workbox';
  home.querySelector('h1').textContent = library ? 'Choose a model' : 'What are you making?';
  for (const card of home.querySelectorAll('nav a')) {
    card.hidden = library && !models.includes(card.hash) && card.hash !== '#cad';
  }
  if (menu.matches(':popover-open')) menu.hidePopover();
}
try {
  await init();
  if (menu.showPopover) {
    trigger.hidden = false;
    menu.hidden = false;
    document.documentElement.classList.add('workspaces');
    update();
    addEventListener('hashchange', update);
    wide.addEventListener('change', arrange);
    matchMedia('(max-width:850px)').addEventListener('change', arrange);
    menu.addEventListener('toggle', (event) => {
      if (event.newState === 'open') {
        input.value = '';
        search();
        input.focus();
      }
    });
    input.oninput = search;
    menu.addEventListener('click', (e) => {
      if (e.target.closest('a')) menu.hidePopover();
    });
    menu.addEventListener('keydown', (e) => {
      const items = [...results.querySelectorAll('a')];
      if (!items.length) return;
      if (e.key === 'Enter' && e.target === input) {
        items[0].click();
        return;
      }
      if (!['ArrowUp', 'ArrowDown'].includes(e.key)) return;
      e.preventDefault();
      const at = items.indexOf(e.target);
      items[e.key === 'ArrowUp' ? (at <= 0 ? items.length - 1 : at - 1) : (at + 1) % items.length].focus();
    });
  }
} catch (error) {
  // The original anchor rail and hash navigation remain usable without WASM.
  console.warn('Using basic workspace navigation', error);
}
