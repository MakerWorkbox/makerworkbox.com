// A fragment never reaches the Worker. Only route known, empty launches to a
// different origin. Keep project data and share links under the original origin.
(() => {
  const route = () => {
    const hash = location.hash;
    if (!hash && location.search === '?editor=classic') return location.replace('/workspace.html' + location.search);
    if (!hash || hash === '#home') return;
    const local = location.hostname === 'localhost' || location.hostname === '127.0.0.1';
    const scad = local ? '/workbox/' : 'https://scad.makerworkbox.com/';
    const cutlist = local ? '/cut-optimizer/' : 'https://cutlist.makerworkbox.com/';
    if (navigator.onLine && !location.search) {
      if (hash === '#kerfpath' || hash === '#cutlist') return location.replace(cutlist);
      if (['#scad', '#cad', '#bins', '#storehouse', '#labels', '#gridclick', '#builder', '#64811',
          '#64811-old', '#planner-hf', '#planner-gf'].includes(hash)) return location.replace(scad + hash);
    }
    location.replace('/workspace.html' + location.search + hash);
  };
  route();
  window.addEventListener('hashchange', route);
})();
