// Cardfold Reader – Offline-Speicher für die Server-Fassung. bauen.py setzt VERSION, STAND, ZWEITE und DATEIEN ein.
// WICHTIG: Das ist kein Sicherheitsmechanismus. Der Browser holt diese Datei selbst vom Server und ersetzt sie,
// sobald sie sich ändert; wer den Server beherrscht, tauscht sie mit aus und lässt den Vergleich unten einfach weg.
// Der Vergleich mit physikalis.de fängt nur ausgetauschte Leser-Dateien und Fehler beim Hochladen ab.
//
// Ablauf bei einer neuen Fassung (beim Start ohne neue Fassung wird nichts geprüft):
//  1. Die neue sw.js vergleicht beim Installieren sich und ihre Dateien mit fassung.json von GitHub und von physikalis.de.
//     Nötig, weil der Browser einen wartenden Worker ohne Rückfrage aktiviert, sobald alle Fenster zu sind.
//  2. Die alte, laufende sw.js vergleicht noch einmal, bevor die Seite „Neu laden“ anbietet (Nachricht „pruefe“).
//  Ergebnis: "gleich" → anbieten · "warten" (nicht erreichbar, anderer Stand) → alte Fassung behalten, später erneut
//            "anders" (gleicher Stand, andere Prüfsumme) → alte Fassung behalten und warnen
"use strict";
const VERSION = "__VERSION__";
const STAND = "__STAND__";      // Bauzeit der Fassung (UTC); die App-Version bleibt über mehrere Fassungen gleich
const ZWEITE = "__ZWEITE__";    // dieselbe fassung.json auf physikalis.de
const DATEIEN = __DATEIEN__;    // [Pfad, SRI-Prüfsumme]
const PREFIX = "cardfold-leser-";
const CACHE = PREFIX + VERSION;
// Leerer Speicher als Merker „warnen“. Eine Nachricht ginge verloren: Die Seite hört erst zu, wenn das wasm-Modul läuft.
const MERKER = "cardfold-abweichung";   // gleicher Name in www/app.js

const hex = puffer => Array.from(new Uint8Array(puffer), b => b.toString(16).padStart(2, "0")).join("");
const summe = async puffer => hex(await crypto.subtle.digest("SHA-256", puffer));
async function hole(url) {
  const halt = new AbortController(), uhr = setTimeout(() => halt.abort(), 15000);
  try {
    const res = await fetch(url, { cache: "no-store", credentials: "omit", signal: halt.signal });
    if (!res.ok) throw new Error(url + ": " + res.status);
    return await res.arrayBuffer();
  } finally { clearTimeout(uhr); }
}
async function liste(url) {
  const l = JSON.parse(new TextDecoder().decode(await hole(url)));
  if (typeof l.stand !== "string" || typeof l.kennung !== "string" || !l.dateien || typeof l.dateien !== "object") throw new Error(url + ": Format");
  return l;
}
const gleicheListe = (a, b) => {
  const na = Object.keys(a).sort(), nb = Object.keys(b).sort();
  return na.length === nb.length && na.every((n, i) => n === nb[i] && a[n] === b[n]);
};

// neu(liste) liefert die Prüfsummen der wirklich vorliegenden neuen Dateien oder null, wenn sie (noch) nicht da sind.
async function vergleiche(stand, neu) {
  let hier, dort, sw;
  try { [hier, dort, sw] = await Promise.all([liste("fassung.json"), liste(ZWEITE), hole("sw.js")]); } catch (e) { return "warten"; }
  if (hier.stand !== dort.stand || !stand(hier.stand)) return "warten";
  // Während einer Veröffentlichung kann noch die vorige sw.js kommen: kein Alarm
  if (!new TextDecoder().decode(sw).includes(`const STAND = "${hier.stand}"`)) return "warten";
  const dateien = await neu(hier);
  if (!dateien) return "warten";
  dateien["sw.js"] = await summe(sw);
  const passt = l => !!dateien["index.html"] && Object.keys(dateien).every(n => l.dateien[n] === dateien[n]);
  return hier.kennung === dort.kennung && gleicheListe(hier.dateien, dort.dateien) && passt(hier) && passt(dort) ? "gleich" : "anders";
}
// Neue Fassung über sich selbst: Die Prüfsummen in DATEIEN erzwingt der Browser beim Laden (integrity).
const pruefeMich = () => vergleiche(s => s === STAND, async () =>
  Object.fromEntries(DATEIEN.map(([url, sri]) => [decodeURIComponent(url), hex(Uint8Array.from(atob(sri.slice(7)), c => c.charCodeAt(0)))])));
// Laufende Fassung über die neue: liest deren Dateien aus dem Speicher und rechnet selbst.
const pruefeNeue = () => vergleiche(s => s > STAND, async l => {
  if (!/^[0-9a-f]{16}$/.test(l.kennung) || !await caches.has(PREFIX + l.kennung)) return null;
  const cache = await caches.open(PREFIX + l.kennung), basis = new URL("./", location.href).pathname, out = {};
  for (const req of await cache.keys())
    out[decodeURIComponent(new URL(req.url).pathname.slice(basis.length))] = await summe(await (await cache.match(req)).arrayBuffer());
  return out;
});

self.addEventListener("install", event => event.waitUntil((async () => {
  if (self.registration.active) {   // erste Installation: es gibt keine alte Fassung, die man behalten könnte
    const urteil = await pruefeMich();
    if (urteil === "anders") await caches.open(MERKER); else if (urteil === "gleich") await caches.delete(MERKER);
    if (urteil !== "gleich") throw new Error("neue Fassung nicht übernommen: " + urteil);
  }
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

self.addEventListener("message", event => {
  if (event.data === "skipWaiting") self.skipWaiting();
  if (event.data === "pruefe") event.waitUntil(pruefeNeue().catch(() => "warten").then(u => event.ports[0].postMessage(u)));
});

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
