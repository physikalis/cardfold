// Cardfold Reader – Offline-Speicher für die Server-Fassung. bauen.py setzt VERSION, STAND, ORTE und DATEIEN ein.
// Der Reader liegt zweimal vollständig vor: auf GitHub und auf cardfold.physikalis.de. Jede Kopie vergleicht sich mit der
// anderen, und zwar vor der Installation und vor jeder Aktualisierung. Übernommen wird eine Fassung nur, wenn beide Kopien
// Datei für Datei gleich sind und alle Prüfsummen stimmen.
// GRENZE: Der Browser holt diese Datei selbst vom Server. Wer den Server beherrscht, von dem du installierst, kann sie
// austauschen und den Vergleich weglassen. Das bemerken nur die beiden Wächter, die täglich beide Kopien prüfen.
//
// Ablauf:
//  1. Die sw.js vergleicht beim Installieren sich und ihre Dateien mit fassung.json hier und dort und lädt dann die andere
//     Kopie vollständig, um deren Dateien selbst nachzurechnen. Nur bei "gleich" wird sie übernommen.
//     Bei Aktualisierungen ist das auch nötig, weil der Browser einen wartenden Worker ohne Rückfrage aktiviert.
//  2. Vor einer Aktualisierung vergleicht zusätzlich die alte, laufende sw.js, bevor die Seite „Neu laden“ anbietet
//     (Nachricht „pruefe“).
//  Ergebnis: "gleich" → übernehmen · "warten" (nicht erreichbar, anderer Stand) → nichts übernehmen, später erneut
//            "anders" (gleicher Stand, aber Dateien oder Prüfsummen verschieden) → nichts übernehmen und warnen
"use strict";
const VERSION = "__VERSION__";
const STAND = "__STAND__";      // Bauzeit der Fassung (UTC); die App-Version bleibt über mehrere Fassungen gleich
const ORTE = __ORTE__;    // Adressen der beiden Kopien
const DORT = ORTE.find(o => o !== new URL("./", location.href).href);    // die jeweils andere
const DATEIEN = __DATEIEN__;    // [Pfad, SRI-Prüfsumme]
const PREFIX = "cardfold-leser-";
const CACHE = PREFIX + VERSION;
// Leerer Speicher als Merker „warnen“. Eine Nachricht ginge verloren: Die Seite hört erst zu, wenn das wasm-Modul läuft.
const MERKER = "cardfold-abweichung";   // gleicher Name in www/app.js

const hex = puffer => Array.from(new Uint8Array(puffer), b => b.toString(16).padStart(2, "0")).join("");
const summe = async puffer => hex(await crypto.subtle.digest("SHA-256", puffer));
async function hole(url, frist = 15000) {
  const halt = new AbortController(), uhr = setTimeout(() => halt.abort(), frist);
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

// Rechnet jede Datei der anderen Kopie nach. Eine Abweichung zählt erst beim zweiten Mal, denn kurz nach einer
// Veröffentlichung kann ein Zwischenspeicher noch eine alte Datei liefern.
async function andereKopie(dateien) {
  const falsch = async namen => (await Promise.all(namen.map(async n =>
    await summe(await hole(DORT + encodeURIComponent(n), 120000)) === dateien[n] ? null : n))).filter(n => n !== null);
  const erst = await falsch(Object.keys(dateien));
  if (!erst.length) return true;
  await new Promise(r => setTimeout(r, 5000));
  return !(await falsch(erst)).length;
}

// neu(liste) liefert die Prüfsummen der wirklich vorliegenden neuen Dateien oder null, wenn sie (noch) nicht da sind.
async function vergleiche(stand, neu) {
  let hier, dort, sw, swDort;
  try { [hier, dort, sw, swDort] = await Promise.all([liste("fassung.json"), liste(DORT + "fassung.json"), hole("sw.js"), hole(DORT + "sw.js")]); } catch (e) { return "warten"; }
  if (hier.stand !== dort.stand || !stand(hier.stand)) return "warten";
  // Während einer Veröffentlichung kann noch die vorige sw.js kommen: kein Alarm
  if ([sw, swDort].some(s => !new TextDecoder().decode(s).includes(`const STAND = "${hier.stand}"`))) return "warten";
  const dateien = await neu(hier);
  if (!dateien) return "warten";
  dateien["sw.js"] = await summe(sw);
  const passt = l => !!dateien["index.html"] && Object.keys(dateien).every(n => l.dateien[n] === dateien[n]);
  if (hier.kennung !== dort.kennung || !gleicheListe(hier.dateien, dort.dateien) || !passt(hier) || !passt(dort)) return "anders";
  try { return await andereKopie(hier.dateien) ? "gleich" : "anders"; } catch (e) { return "warten"; }
}
const sollHex = sri => hex(Uint8Array.from(atob(sri.slice(7)), c => c.charCodeAt(0)));
// Neue Fassung über sich selbst: Gegen die Prüfsummen in DATEIEN rechnet „install“ jede Datei beim Laden nach.
const pruefeMich = () => vergleiche(s => s === STAND, async () =>
  Object.fromEntries(DATEIEN.map(([url, sri]) => [decodeURIComponent(url), sollHex(sri)])));
// Laufende Fassung über die neue: liest deren Dateien aus dem Speicher und rechnet selbst.
const pruefeNeue = () => vergleiche(s => s > STAND, async l => {
  if (!/^[0-9a-f]{16}$/.test(l.kennung) || !await caches.has(PREFIX + l.kennung)) return null;
  const cache = await caches.open(PREFIX + l.kennung), basis = new URL("./", location.href).pathname, out = {};
  for (const req of await cache.keys())
    out[decodeURIComponent(new URL(req.url).pathname.slice(basis.length))] = await summe(await (await cache.match(req)).arrayBuffer());
  return out;
});

self.addEventListener("install", event => event.waitUntil((async () => {
  const urteil = await pruefeMich();   // auch bei der ersten Installation
  if (urteil === "anders") await caches.open(MERKER); else await caches.delete(MERKER);
  if (urteil !== "gleich") throw new Error("Fassung nicht übernommen: " + urteil);
  const cache = await caches.open(CACHE);
  await Promise.all(DATEIEN.map(async ([url, sri]) => {
    // Selbst nachrechnen statt „integrity“: So ist eine falsche Datei von einem Netzfehler zu unterscheiden.
    for (const letzter of [false, true]) {
      const res = await fetch(url, { cache: "reload", credentials: "omit" });
      if (!res.ok || res.redirected) throw new Error("nicht geladen: " + url);
      if (await summe(await res.clone().arrayBuffer()) === sollHex(sri)) return cache.put(url, res);
      if (letzter) { await caches.open(MERKER); await caches.delete(CACHE); throw new Error("Prüfsumme falsch: " + url); }
      await new Promise(r => setTimeout(r, 5000));
    }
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
