/* Service worker: the app keeps working on a roof with no signal.
 *
 * This is not a performance trick. The whole calculation — skeleton, faces,
 * quantities — runs in the browser, so the only thing a lost connection
 * actually takes away is loading the page and saving. Without a worker the
 * first is fatal; with one, a roofer who opened Tectora at the van can walk
 * to the far side of the building and still measure.
 *
 * THREE RULES, and they are the whole file:
 *
 *   1. Never cache anything private. /api/** carries projects, tokens and
 *      sessions; a shared cache of those is a data leak, not a feature.
 *   2. Never cache anything but GET. A POST is a change; replaying one from
 *      a cache would save the wrong roof.
 *   3. Hashed assets are cached forever, pages are not. /_next/static/** has
 *      a content hash in the filename, so it can never go stale. A page can,
 *      so it is fetched fresh whenever the network answers.
 */

const VERSION = 'v1';
const SHELL = `tectora-shell-${VERSION}`;
const PAGES = `tectora-pages-${VERSION}`;
const OFFLINE_URL = '/offline';

/** How long to wait for the network before falling back to the cache. */
const NETWORK_TIMEOUT_MS = 3500;

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches
      .open(SHELL)
      .then((cache) => cache.addAll([OFFLINE_URL]))
      // A failed precache must not leave a broken worker installed.
      .catch(() => undefined)
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(
          keys
            .filter((k) => k.startsWith('tectora-') && k !== SHELL && k !== PAGES)
            .map((k) => caches.delete(k)),
        ),
      )
      .then(() => self.clients.claim()),
  );
});

/** Anything under these paths is private, live, or both. Never cached. */
const isPrivate = (url) =>
  url.pathname.startsWith('/api/') || url.pathname.startsWith('/_next/image');

/** Content-hashed by the build, so a cached copy can never be the wrong one. */
const isImmutable = (url) =>
  url.pathname.startsWith('/_next/static/') || url.pathname.startsWith('/brand/');

async function cacheFirst(request, cacheName) {
  const cached = await caches.match(request);
  if (cached) return cached;
  const response = await fetch(request);
  if (response.ok) {
    const cache = await caches.open(cacheName);
    cache.put(request, response.clone());
  }
  return response;
}

/**
 * Fresh when there is a signal, cached when there is not.
 *
 * The timeout matters more than it looks: on a bad connection a request can
 * hang for half a minute before failing, and a roofer staring at a white
 * screen assumes the app is broken. Three and a half seconds, then serve
 * what we have.
 */
async function networkFirst(request, cacheName) {
  const cache = await caches.open(cacheName);

  try {
    const response = await Promise.race([
      fetch(request),
      new Promise((_, reject) =>
        setTimeout(() => reject(new Error('slow network')), NETWORK_TIMEOUT_MS),
      ),
    ]);
    if (response.ok) cache.put(request, response.clone());
    return response;
  } catch {
    const cached = await cache.match(request);
    if (cached) return cached;
    // A page we have never seen, with no way to fetch it: say so honestly
    // rather than showing the browser's dinosaur.
    const fallback = await caches.match(OFFLINE_URL);
    if (fallback) return fallback;
    throw new Error('offline and not cached');
  }
}

self.addEventListener('fetch', (event) => {
  const { request } = event;
  if (request.method !== 'GET') return;

  const url = new URL(request.url);
  // Someone else's server is not ours to cache.
  if (url.origin !== self.location.origin) return;
  if (isPrivate(url)) return;

  if (isImmutable(url)) {
    event.respondWith(cacheFirst(request, SHELL));
    return;
  }

  if (request.mode === 'navigate') {
    event.respondWith(networkFirst(request, PAGES));
  }
});
