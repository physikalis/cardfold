// Cardfold Reader – Offline-Speicher für die Server-Fassung. bauen.py setzt VERSION und DATEIEN ein.
// WICHTIG: Das ist kein Sicherheitsmechanismus. Der Browser holt diese Datei selbst vom Server und ersetzt sie,
// sobald sie sich ändert; wer den Server beherrscht, tauscht sie mit aus. Die Prüfsummen unten fangen nur
// halb hochgeladene oder beschädigte Dateien ab.
"use strict";
const VERSION = "__VERSION__";
const DATEIEN = __DATEIEN__;   // [Pfad, SRI-Prüfsumme]
const PREFIX = "cardfold-leser-";
const CACHE = PREFIX + VERSION;

self.addEventListener("install", event => event.waitUntil((async () => {
  const cache = await caches.open(CACHE);
  await Promise.all(DATEIEN.map(async ([url, integrity]) => {
    const res = await fetch(new Request(url, { integrity, cache: "reload", credentials: "omit" }));
    if (!res.ok || res.redirected) throw new Error("nicht geladen: " + url);
    await cache.put(url, res);
  }));
})()));

self.addEventListener("activate", event => event.waitUntil((async () => {
  for (const key of await caches.keys()) if (key.startsWith(PREFIX) && key !== CACHE) await caches.delete(key);
  await self.clients.claim();
})()));

self.addEventListener("message", event => { if (event.data === "skipWaiting") self.skipWaiting(); });

self.addEventListener("fetch", event => {
  const req = event.request, url = new URL(req.url);
  if (req.method !== "GET" || url.origin !== location.origin) return;
  event.respondWith((async () => {
    const cache = await caches.open(CACHE);
    let hit = await cache.match(req, { ignoreSearch: true });
    if (!hit && req.mode === "navigate" && url.pathname === new URL("./", location.href).pathname) hit = await cache.match("index.html");
    return hit || fetch(req);
  })());
});
