// Territorio — Service Worker de producción (v4)
// Cachea únicamente activos inmutables e iconos del shell.
// Toda navegación HTML usa network-first sin caché heurística y nunca se cachean respuestas privadas de /api/.

const CACHE_NAME = 'territorio-shell-v4';
const PRECACHE_ASSETS = [
  '/manifest.webmanifest',
  '/icons/icon.svg',
  '/icons/icon-192.png',
  '/icons/icon-512.png'
];
const CACHE_FIRST_ASSETS = [
  '/manifest.webmanifest',
  '/icons/icon.svg',
  '/icons/icon-192.png',
  '/icons/icon-512.png'
];

self.addEventListener('install', (event) => {
  event.waitUntil(
    (async () => {
      const cache = await caches.open(CACHE_NAME);
      await cache.addAll(PRECACHE_ASSETS);
      try {
        const res = await fetch('/index.html', { cache: 'reload', credentials: 'same-origin' });
        if (res.ok) {
          await cache.put('/index.html', res);
        }
      } catch {
        // Sin red durante instalación; el fallback se actualizará en la siguiente navegación.
      }
      await self.skipWaiting();
    })()
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    (async () => {
      const keys = await caches.keys();
      const hadLegacyCache = keys.some((k) => k !== CACHE_NAME);
      await Promise.all(keys.filter((k) => k !== CACHE_NAME).map((k) => caches.delete(k)));
      await self.clients.claim();
      if (hadLegacyCache) {
        const clients = await self.clients.matchAll({ type: 'window' });
        await Promise.allSettled(clients.map((c) => c.navigate(c.url).catch(() => {})));
      }
    })()
  );
});

self.addEventListener('fetch', (event) => {
  const { request } = event;
  if (request.method !== 'GET') return;

  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  if (url.pathname.startsWith('/api/')) return;

  if (url.pathname.startsWith('/_app/immutable/') || CACHE_FIRST_ASSETS.includes(url.pathname)) {
    event.respondWith(
      caches.match(request).then(
        (cached) =>
          cached ||
          fetch(request).then((response) => {
            if (response.ok) {
              const copy = response.clone();
              caches.open(CACHE_NAME).then((cache) => cache.put(request, copy));
            }
            return response;
          })
      )
    );
    return;
  }

  if (request.mode === 'navigate' || url.pathname === '/' || url.pathname === '/index.html') {
    event.respondWith(
      fetch('/index.html', { cache: 'no-cache', credentials: 'same-origin' })
        .then((response) => {
          if (response.ok) {
            const copy = response.clone();
            caches.open(CACHE_NAME).then((cache) => cache.put('/index.html', copy));
          }
          return response;
        })
        .catch(() => caches.match('/index.html').then((r) => r || Response.error()))
    );
  }
});
