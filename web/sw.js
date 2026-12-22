// Evo offline app-shell service worker.
// scripts/assemble.mjs writes the version of the build in place of "dev".
const CACHE = "evo-vdev";
const SHELL = [
  "/",
  "/biology",
  "/sound",
  "/manifest.json",
  "/favicon.svg",
  "/icon-192.png",
  "/icon-512.png",
  "/icon-maskable.png",
  "/apple-touch-icon.png",
  "/css/article.css",
  "/css/fonts.css",
  "/fonts/inter-latin-wght-normal.woff2",
  "/fonts/jetbrains-mono-latin-wght-normal.woff2",
];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(SHELL))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("fetch", (event) => {
  const { request } = event;
  if (request.method !== "GET") return;

  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;

  // Network-first for HTML navigations so fresh deploys and ?v= asset versions
  // take effect immediately while falling back to the cached shell offline.
  // Key navigation cache by pathname so ?habitat=...&seed=... variants don't duplicate entries.
  if (request.mode === "navigate" || (request.headers.get("accept") || "").includes("text/html")) {
    const cacheKey = url.pathname;
    event.respondWith(
      fetch(request)
        .then((res) => {
          if (res.ok) {
            const copy = res.clone();
            caches.open(CACHE).then((cache) => cache.put(cacheKey, copy)).catch(() => {});
          }
          return res;
        })
        .catch(() => caches.match(cacheKey).then((hit) => hit || caches.match("/"))),
    );
    return;
  }

  // Cache-first for versioned static assets (?v=<sha>) and icons.
  event.respondWith(
    caches.match(request).then((hit) => {
      if (hit) return hit;
      return fetch(request).then((res) => {
        if (res.ok) {
          const copy = res.clone();
          caches.open(CACHE).then((cache) => cache.put(request, copy)).catch(() => {});
        }
        return res;
      });
    }),
  );
});
