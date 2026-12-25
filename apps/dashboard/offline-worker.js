// The build prepends prefix, version and the final asset list.
const cacheName = prefix + version;
const paths = new Set(files.map(([path]) => path));
const editorOnly = prefix === 'makerworkbox-scad-';
async function matches(response, integrity) {
  const digest = await crypto.subtle.digest('SHA-256', await response.clone().arrayBuffer());
  return 'sha256-' + btoa(String.fromCharCode(...new Uint8Array(digest))) === integrity;
}

// Cloudflare adds its beacon after the build. Cache only the exact HTML we shipped.
async function verifiedPage(path, integrity) {
  const response = await fetch(path, { cache: 'reload', referrerPolicy: 'no-referrer' });
  if (!response.ok) throw Error('Could not load ' + path);
  if (await matches(response, integrity)) return response;
  const html = (await response.text()).replace(
    /<script type="module" src="https:\/\/static\.cloudflareinsights\.com\/beacon\.min\.js\/[^"]+"[^>]*><\/script>\r?\n/,
    '',
  );
  const headers = new Headers(response.headers);
  for (const key of ['content-encoding', 'content-length', 'etag']) headers.delete(key);
  const clean = new Response(html, { headers });
  if (!(await matches(clean, integrity))) throw Error('Offline integrity mismatch for ' + path);
  return clean;
}

self.addEventListener('install', (event) =>
  event.waitUntil(
    (async () => {
      const cache = await caches.open(cacheName);
      const previous = (await caches.keys())
        .filter((key) => key.startsWith(prefix) && key !== cacheName)
        .at(-1);
      const old = previous && (await caches.open(previous));
      const pending = files.slice();
      // Copy only verified bytes. An incomplete version is never activated.
      async function copy() {
        while (pending.length) {
          const [path, integrity] = pending.pop();
          const hit = old && (await old.match(path, { ignoreVary: true }));
          if (hit && (await matches(hit, integrity))) {
            await cache.put(path, hit);
            continue;
          }
          if (path.endsWith('.html')) {
            await cache.put(path, await verifiedPage(path, integrity));
            continue;
          }
          await cache.add(
            new Request(path, { cache: 'reload', integrity, referrerPolicy: 'no-referrer' }),
          );
        }
      }
      try {
        const copied = await Promise.allSettled(Array.from({ length: 6 }, copy));
        const failed = copied.find((r) => r.status === 'rejected');
        if (failed) throw failed.reason;
        // Activate verified editor updates without reloading any open projects.
        if (editorOnly) await self.skipWaiting();
      } catch (error) {
        await caches.delete(cacheName);
        throw error;
      }
    })(),
  ),
);
self.addEventListener('activate', (event) =>
  event.waitUntil(
    (async () => {
      const obsolete = (await caches.keys()).filter(
        (name) => name.startsWith(prefix) && name !== cacheName,
      );
      // An open editor can still request a lazy chunk from the preceding build.
      if (editorOnly) obsolete.pop();
      for (const name of obsolete) await caches.delete(name);
      await self.clients.claim();
    })(),
  ),
);
self.addEventListener('fetch', (event) => {
  const request = event.request,
    url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== location.origin || request.headers.has('Range'))
    return;
  const path = url.pathname.endsWith('/') ? url.pathname + 'index.html' : url.pathname;
  if (!paths.has(path)) {
    if (editorOnly && path.startsWith('/cad/assets/')) {
      event.respondWith(
        (async () => {
          const previous = (await caches.keys()).find(
            (name) => name.startsWith(prefix) && name !== cacheName,
          );
          const old =
            previous && (await caches.match(path, { cacheName: previous, ignoreVary: true }));
          return old || fetch(request);
        })(),
      );
    }
    return;
  }
  event.respondWith(
    (async () => {
      const cache = await caches.open(cacheName);
      const hit = await cache.match(path, { ignoreVary: true });
      if (!hit) return fetch(request);
      // Both the suite and editor workers can control the editor iframe. Vite assets
      // have content hashes, but the page, toolbar icon and theme keep stable URLs.
      if (path.startsWith('/cad/') && !path.startsWith('/cad/assets/')) {
        const controller = new AbortController();
        const timeout = setTimeout(() => controller.abort(), 5000);
        try {
          const fresh = await fetch(request, { cache: 'no-cache', signal: controller.signal });
          if (fresh.ok) return fresh;
        } catch {
          // The last verified copy remains usable offline.
        } finally {
          clearTimeout(timeout);
        }
      }
      // Preserve the requesting worker's URL (including its model query) without caching user parameters.
      return new Response(hit.body, { status: hit.status, headers: hit.headers });
    })(),
  );
});
