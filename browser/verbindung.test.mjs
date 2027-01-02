// node browser/bauen.mjs && node --test browser/verbindung.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import { Gegenstelle } from "./pruefung/gegenstelle.mjs";
import { readFileSync } from "node:fs";
import vm from "node:vm";
const { verbindung, b64, unb64, plus1 } = globalThis.CardfoldVerbindung;
const hex = s => Uint8Array.from(s.match(/../g), x => parseInt(x, 16));

function aufbau(g = new Gegenstelle([{ uuid: "a", name: "A", adressen: ["example.com"], werte: { user: "erika", password: "p" } }]), opt = {}) {
  let gemerkt = {}, ports = [], signale = [];
  const oeffnen = () => {
    const h = [], e = [], p = { onMessage: { addListener: f => h.push(f) }, onDisconnect: { addListener: f => e.push(f) }, tot: false,
      postMessage(m) { if (p.tot) throw new Error("zu"); if (opt.stumm?.(m)) return; const a = g.empfangen(structuredClone(m)); setTimeout(() => h.forEach(f => f(a)), opt.verzug?.(m) ?? 0); },
      trenne() { p.tot = true; e.forEach(f => f()); }, melde: m => h.forEach(f => f(m)) };
    ports.push(p);
    if (opt.fehlt) setTimeout(() => p.trenne(), 0);
    return p;
  };
  const v = verbindung({ oeffnen, lies: async () => gemerkt, schreib: async x => { gemerkt = x; }, signal: a => signale.push(a) });
  return { g, v, ports, signale, gemerkt: () => gemerkt };
}

test("NaCl-Box: Testvektor aus NaCl, derselbe wie in src/browser.rs", () => {
  const c = globalThis.nacl.box(hex("be075fc53c81f2d5cf141316ebeb0c7b5228c52a4c62cbd44b66849b64244ffce5ecbaaf33bd751a1ac728d45e6c61296cdc3c01233561f41db66cce314adb310e3be8250c46f06dceea3a7fa1348057e2f6556ad6b1318a024a838f21af1fde048977eb48f59ffd4924ca1c60902e52f0a089bc76897040e082f937763848645e0705"),
    hex("69696ee955b62b73cd62bda875fc73d68219e0036b7a0b37"), hex("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"), hex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a"));
  assert.equal(Buffer.from(c.slice(0, 32)).toString("hex"), "f3ffc7703f9400e52a7dfb4b3d3305d98e993b9f48681273c29650ba32fc76ce");
  assert.deepEqual([...plus1([255, 255, 3])], [0, 0, 4]);
  assert.deepEqual([...unb64(b64(Uint8Array.of(0, 250, 7)))], [0, 250, 7]);
});
test("verbinden, fragen, sperren, entsperren", async () => {
  const { g, v, ports, signale, gemerkt } = aufbau();
  assert.equal(await v.stand(), "fremd");
  await assert.rejects(v.ruf("cardfold-liste", { url: "https://example.com" }), f => f.stand === "fremd");
  assert.equal(await v.verknuepfen(), "bereit");
  assert.equal(gemerkt()[g.hash].id, "Test");
  assert.equal((await v.ruf("cardfold-liste", { url: "https://example.com" })).eintraege[0].name, "A");
  g.offen = false; ports[0].melde({ action: "database-locked" });
  assert.equal(await v.stand(), "zu");
  assert.equal(await v.stand(true), "zu");
  assert.ok(g.protokoll.at(-1).entsperren);
  g.offen = true; ports[0].melde({ action: "database-unlocked" });
  assert.equal(await v.stand(), "bereit");
  assert.deepEqual(signale, ["database-locked", "database-unlocked"]);
  // Anfragen tragen nie den Zugang im Klartext, und die Liste der bekannten Tresore geht mit.
  assert.deepEqual(g.protokoll.at(-2).connectedKeys, [g.hash]);
});
test("abgelehnt bleibt unverbunden", async () => {
  const { g, v, gemerkt } = aufbau();
  g.zustimmen = false;
  await assert.rejects(v.verknuepfen(), f => f.nr === 6);
  assert.deepEqual(gemerkt(), {});
});
test("gleichzeitige Anfragen: Antworten in anderer Reihenfolge, Fehler ohne Nonce", async () => {
  let n = 0;
  const { v } = aufbau(undefined, { verzug: m => m.action.startsWith("cardfold") ? 60 - 20 * n++ : 0 });
  await v.verknuepfen();
  const [a, b, c] = await Promise.allSettled([v.ruf("cardfold-suche", { text: "a" }), v.ruf("cardfold-pruefen", { url: "https://example.com", user: "erika", pass: "p" }), v.ruf("cardfold-quatsch", {})]);
  assert.equal(a.value.eintraege.length, 1);
  assert.equal(b.value.status, "bekannt");
  assert.equal(c.reason.nr, 12);
});
test("Verbindung bricht ab: nächste Anfrage baut sie neu auf", async () => {
  const { v, ports } = aufbau();
  await v.verknuepfen();
  ports[0].trenne();
  assert.equal(await v.stand(), "bereit");
  assert.equal(ports.length, 2);
});
test("Abriss während der Anfrage: endet sofort; Lesen wird einmal wiederholt, Schreiben nicht", async () => {
  let stumm = "";
  const { g, v, ports } = aufbau(undefined, { stumm: m => m.action === stumm });
  await v.verknuepfen();
  for (const reisse of [() => ports.at(-1).melde({ action: "database-locked", getrennt: true }), () => ports.at(-1).trenne()]) {
    for (const [aktion, opt] of [["set-login", { frist: 300000 }], ["cardfold-werte", { frist: 300000 }], ["cardfold-suche", { frist: 300000, wieder: 3000 }]]) {
      stumm = aktion; const ab = Date.now(), vor = g.protokoll.filter(p => p.action === aktion).length;
      const r = v.ruf(aktion, { text: "a", url: "https://example.com", uuid: "a", rollen: [] }, opt).catch(f => f);
      await new Promise(w => setTimeout(w, 30)); stumm = ""; reisse();
      const a = await r, mal = g.protokoll.filter(p => p.action === aktion).length - vor;
      assert.ok(Date.now() - ab < 1500);
      if (opt.wieder) assert.deepEqual([a.eintraege.length, mal], [1, 1]); else assert.deepEqual([a.nr, a.getrennt, mal], [5, true, 0]);
      assert.equal(await v.stand(), "bereit");
    }
  }
});
test("Abriss und neue Verbindung unmittelbar hintereinander, mit Anfragen in jedem Zustand", async () => {
  let stumm = "";
  const { g, v, ports, signale } = aufbau(undefined, { stumm: m => m.action === stumm });
  await v.verknuepfen();
  for (const pause of [false, true]) for (const aktion of ["get-databasehash", "test-associate", "cardfold-suche", "set-login"]) {
    if (!["cardfold-suche", "set-login"].includes(aktion)) ports[0].melde({ action: "database-unlocked" });
    stumm = aktion; signale.length = 0;
    const schreibt = aktion === "set-login", s = v.stand(), ab = Date.now();
    const r = v.ruf(schreibt ? "set-login" : "cardfold-suche", { text: "a", url: "https://example.com" }, { frist: 300000, wieder: schreibt ? 0 : 3000 }).catch(f => f);
    await new Promise(w => setTimeout(w, 30)); stumm = "";
    ports[0].melde({ action: "database-locked", getrennt: true }); if (pause) await new Promise(w => setTimeout(w, 0)); ports[0].melde({ action: "database-unlocked" });
    assert.equal(await s, "bereit"); assert.equal(await v.stand(), "bereit");
    if (schreibt) assert.equal((await r).getrennt, true); else assert.equal((await r).eintraege.length, 1);
    assert.ok(Date.now() - ab < 1000); assert.deepEqual(signale, ["database-locked", "database-unlocked"]);
  }
  assert.deepEqual([g.gesendet.length, ports.length], [0, 1]);
});
test("Sperren und Entsperren beenden eine laufende Anfrage nicht", async () => {
  const { v, ports } = aufbau(undefined, { verzug: m => m.action === "cardfold-suche" ? 60 : 0 });
  await v.verknuepfen();
  const r = v.ruf("cardfold-suche", { text: "a" });
  await new Promise(w => setTimeout(w, 20));
  ports[0].melde({ action: "database-locked" }); ports[0].melde({ action: "database-unlocked" });
  assert.equal((await r).eintraege.length, 1);
});
test("Cardfold kommt wieder: sofort bereit, obwohl es eben noch fehlte; warten hält die Frist ein", async () => {
  const opt = { stumm: () => false }, { g, v, ports } = aufbau(undefined, opt);
  await v.verknuepfen();
  ports[0].melde({ action: "database-locked" }); opt.stumm = () => true;
  const s = v.stand(); await new Promise(w => setTimeout(w, 20)); ports[0].melde({ action: "database-locked", getrennt: true });
  assert.equal(await s, "aus");
  opt.stumm = () => false; ports[0].melde({ action: "database-unlocked" });
  assert.equal(await v.stand(), "bereit");
  g.offen = false; ports[0].melde({ action: "database-locked" });
  const ab = Date.now(); assert.equal(await v.warten(700), false); assert.ok(Date.now() - ab < 1800);
  setTimeout(() => { g.offen = true; }, 300); assert.equal(await v.warten(3000, true), true);
});
test("Cardfold vergisst die Schlüssel: neu getauscht", async () => {
  const { g, v } = aufbau();
  await v.verknuepfen();
  g.schluessel.clear();
  assert.equal((await v.ruf("cardfold-suche", { text: "a" })).eintraege.length, 1);
  g.schluessel.clear();
  assert.equal(await v.stand(), "bereit");
});
test("ohne Cardfold „aus“, und nicht bei jeder Seite neu gesucht", async () => {
  const { v, ports } = aufbau(undefined, { fehlt: true });
  assert.deepEqual(await Promise.all([v.stand(), v.stand()]), ["aus", "aus"]);
  assert.equal(await v.stand(), "aus");
  assert.equal(ports.length, 1);
});

test("Chromium-Fassung: Dienst ohne Fenster, nur mit den Schnittstellen von Manifest 3", async () => {
  const lies = f => readFileSync(new URL(`./ausgabe/chromium/${f}`, import.meta.url), "utf8"), m = JSON.parse(lies("manifest.json"));
  assert.deepEqual([m.manifest_version, m.background, m.permissions, m.host_permissions], [3, { service_worker: "dienst.js" }, ["nativeMessaging", "storage"], undefined]);
  const g = new Gegenstelle([{ uuid: "a", name: "A", adressen: ["example.com"], werte: { user: "erika", password: "p" } }]), speicher = {}, gesagt = [];
  let stumm = "", melde;
  let hoere = null, name = "";
  const ereignis = { addListener() {} };
  const chrome = {
    runtime: { id: "x", getURL: () => "chrome-extension://x/", onMessage: { addListener: f => { hoere = f; } },
      connectNative: n => { name = n; const h = []; melde = m => h.forEach(f => f(m)); return { onMessage: { addListener: f => h.push(f) }, onDisconnect: ereignis, postMessage: m => { if (m.action === stumm) return; const a = g.empfangen(structuredClone(m)); setTimeout(() => h.forEach(f => f(a)), 0); } }; } },
    storage: { local: { get: async v => ({ ...v, ...speicher }), set: async v => { Object.assign(speicher, v); } } },
    tabs: { query: async () => [], sendMessage: async (tab, m, o) => { gesagt.push([m.was, m.text, o?.frameId]); }, onRemoved: ereignis }, commands: { onCommand: ereignis },
  };
  globalThis.chrome = chrome;
  vm.runInThisContext(lies("dienst.js"));
  const frage = (m, s) => new Promise(r => { if (hoere(m, { id: "x", tab: { id: 1 }, frameId: 0, ...s }, r) !== true) r("abgewiesen"); });
  const seite = { url: "https://example.com/" };
  assert.equal((await frage({ was: "liste" }, seite)).stand, "fremd");
  assert.equal(name, "de.physikalis.cardfold");
  assert.equal(await frage({ was: "verknuepfen" }, seite), "bereit");
  assert.equal((await frage({ was: "liste" }, seite)).eintraege.length, 1);
  // Abriss beim Ausfüllen: Die Seite erfährt den Grund, im Hauptfenster.
  stumm = "cardfold-werte"; const w = frage({ was: "werte", uuid: "a", rollen: ["password"] }, { ...seite, frameId: 7 });
  await new Promise(r => setTimeout(r, 50)); stumm = ""; melde({ action: "database-locked", getrennt: true });
  assert.deepEqual([await w, gesagt.at(-1)], [{ gemeldet: true }, ["hinweis", "getrennt", 0]]);
  // Die Adresse nennt der Browser; was die Seite behauptet, zählt nicht.
  assert.ok((await frage({ was: "werte", url: "https://example.com/", uuid: "a", rollen: ["password"] }, { url: "https://boese.example/" })).fehler);
  assert.equal(await frage({ was: "suche", text: "a" }, seite), "abgewiesen");
  assert.equal(await frage({ was: "liste" }, { id: "fremd", ...seite }), "abgewiesen");
});
