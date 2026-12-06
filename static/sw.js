// MoonSips — service worker (PWA, ADR-021).
// Disajikan di /sw.js (bukan /static/sw.js) supaya scope-nya seluruh situs.
//
// Strategi:
// - Halaman HTML: selalu dari jaringan. Data order harus selalu terbaru dan
//   halaman admin bersifat pribadi, jadi HTML TIDAK disimpan di cache.
//   Kalau offline → tampilkan /static/offline.html.
// - /static/*: stale-while-revalidate. Langsung dari cache (cepat), sambil
//   mengambil versi baru di belakang untuk kunjungan berikutnya.
// - POST, /uploads, /bayar, dan origin lain: tidak disentuh.
//
// Naikkan VERSION kalau daftar PRECACHE berubah, atau kalau app.js/app.css baru
// harus langsung terpakai tanpa menunggu kunjungan kedua.
const VERSION = "v3";
const CACHE = "moonsips-static-" + VERSION;
const OFFLINE_URL = "/static/offline.html";
const PRECACHE = [
  OFFLINE_URL,
  "/static/app.css",
  "/static/app.js",
  "/static/htmx.min.js",
  "/static/icons/icon-192.png",
];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE).then((c) => c.addAll(PRECACHE)).then(() => self.skipWaiting())
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(
          keys
            .filter((k) => k.startsWith("moonsips-static-") && k !== CACHE)
            .map((k) => caches.delete(k))
        )
      )
      .then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;

  if (req.mode === "navigate") {
    event.respondWith(fetch(req).catch(() => caches.match(OFFLINE_URL)));
    return;
  }

  if (url.pathname.startsWith("/static/")) {
    event.respondWith(
      caches.open(CACHE).then(async (cache) => {
        const cached = await cache.match(req);
        const network = fetch(req)
          .then((res) => {
            if (res.ok) cache.put(req, res.clone());
            return res;
          })
          .catch(() => cached);
        if (cached) {
          event.waitUntil(network);
          return cached;
        }
        return network;
      })
    );
  }
});
