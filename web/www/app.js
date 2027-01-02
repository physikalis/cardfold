// Cardfold Reader – Oberfläche. Läuft vollständig lokal; Netzwerkzugriffe verbietet die CSP der Seite.
"use strict";
(() => {
// Alle Texte kommen aus den Cardfold-Sprachdateien (data/l10n/app_*.arb, im wasm-Modul eingebaut) bzw. aus vom Nutzer
// nachgeladenen ARB-Dateien. Solche Texte sind fremde Daten: Sie werden nur als Textknoten (el(), textContent) oder
// über setAttribute eingesetzt, nie als HTML. innerHTML bekommt ausschließlich SVG, das das wasm-Modul erzeugt
// (Beschriftungen dort XML-maskiert).
// Ausnahme: Texte, die gebraucht werden, wenn das wasm-Modul nicht geladen ist (Startfehler unten, Aktualisierung einer
// Fassung, die nicht startet) – dann nur Englisch. NOTFALL muss mit app_en.arb übereinstimmen (Test in web/src/lib.rs).
const NOTFALL = {"readerUpdate": "The server offers a new version.", "readerUpdateNow": "Reload",
  "readerUpdateMismatch": "Warning: the copies of the new version on GitHub and physikalis.de do not match. It was not installed, you are still using the previous one.",
  "readerCheckMismatch": "Warning: the copies on GitHub and physikalis.de differ, or a checksum does not match. Installing and opening are blocked. Do not enter a password here."};
let lang = 1;          // Sprachindex wie in W.lang_list() (0 de, 1 en, 2 es, danach nachgeladene); gemerkt wird das Kürzel
const R = k => W ? W.tr(k, lang) : NOTFALL[k] || k;                          // Text
const RF = (k, args) => W.trf(k, lang, JSON.stringify(args));                // Text mit Platzhaltern {name}
let langList = null;                                                         // zwischengespeichert, nach dem Nachladen neu
const langs = () => langList ??= JSON.parse(W.lang_list());                  // [{code, name}], Position = Index
const langCode = () => langs()[lang]?.code || "en";
const $ = (s, r = document) => r.querySelector(s);
// Baut ein Element. Kinder (auch übersetzte Texte) werden Textknoten, Attribute gehen über setAttribute.
const el = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") e.className = v; else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (v !== false && v != null) e.setAttribute(k, v === true ? "" : v);
  }
  for (const k of kids.flat()) if (k != null && k !== false) e.append(k.nodeType ? k : document.createTextNode(k));
  return e;
};
const G = n => W.glyph(n);
const glyph = (g, cls = "") => el("span", { class: "ic " + cls, "aria-hidden": "true" }, g);

// ---------------------------------------------------------------- Vollbild und App
const ONLINE = location.protocol === "http:" || location.protocol === "https:";   // vom Server geladen, nicht von der Festplatte
const MANIFEST = $("#manifest");
const PWA = ONLINE && !!MANIFEST;                                                  // nur die Online-Fassung (dist/github) hat ein Manifest
const IOS = /iPad|iPhone|iPod/.test(navigator.userAgent) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
const STANDALONE = navigator.standalone === true || matchMedia("(display-mode: standalone)").matches;
// Das iPhone hat keinen Installieren-Knopf, nur den Weg über „Teilen“.
const iosHint = () => PWA && IOS && !STANDALONE && geprueft === "gleich" ? el("p", { class: "note ios" }, R("readerIosHint")) : null;
const svgIcon = d => {
  const ns = "http://www.w3.org/2000/svg", s = document.createElementNS(ns, "svg"), p = document.createElementNS(ns, "path");
  s.setAttribute("viewBox", "0 0 24 24"); s.setAttribute("aria-hidden", "true"); s.setAttribute("class", "svgic"); p.setAttribute("d", d); s.append(p); return s;
};
const fsIcon = () => svgIcon(document.fullscreenElement ? "M5 16h3v3h2v-5H5v2zm3-8H5v2h5V5H8v3zm6 11h2v-3h3v-2h-5v5zm2-11V5h-2v5h5V8h-3z" : "M7 14H5v5h5v-2H7v-3zm-2-4h2V7h3V5H5v5zm12 7h-3v2h5v-5h-2v3zM14 5v2h3v3h2V5h-5z");
const fsTitle = () => document.fullscreenElement ? R("readerFullscreenExit") : R("readerFullscreen");
function fsButton() {
  if (!document.fullscreenEnabled) return null;   // z. B. iPhone-Safari kann das nicht
  return el("button", { type: "button", class: "icon fs", title: fsTitle(), "aria-label": fsTitle(),
    onclick: () => { (document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen()).catch(() => {}); } }, fsIcon());
}
addEventListener("fullscreenchange", () => document.querySelectorAll(".fs").forEach(b => { b.title = fsTitle(); b.setAttribute("aria-label", fsTitle()); b.replaceChildren(fsIcon()); }));

// Vergleich beider Kopien (www/sw.js): "laeuft" · "gleich" · "anders" · "warten". Erst bei "gleich" bekommt die Seite ihr
// Manifest, vorher bietet kein Browser die Installation als App an. Bei "anders" lässt sich auch kein Tresor öffnen, als
// installierte App (iPhone: „Zum Home-Bildschirm“ geht immer) nur nach bestandener Prüfung.
let geprueft = PWA ? "laeuft" : "gleich";
const gesperrt = () => geprueft === "anders" || (PWA && STANDALONE && geprueft !== "gleich");
function pruefstand(neu) {
  geprueft = neu;
  if (neu === "gleich" && PWA) MANIFEST.rel = "manifest";
  if (!W) { if (neu === "anders") document.body.textContent = R("readerCheckMismatch"); return; }
  document.querySelectorAll(".pruefung").forEach(b => b.replaceWith(pruefBox()));
  document.querySelectorAll(".install").forEach(b => b.hidden = !installEvent || neu !== "gleich");
  const go = $("#go"); if (go) go.disabled = gesperrt();
}
function pruefBox() {
  if (!PWA) return null;
  const text = geprueft === "laeuft" ? R("readerCheckRunning") : geprueft === "gleich" ? R("readerCheckOk") : geprueft === "anders" ? R("readerCheckMismatch") : R("readerCheckWait");
  return el("div", { class: "pruefung " + geprueft, role: geprueft === "anders" ? "alert" : "status" }, el("p", {}, text),
    geprueft === "warten" ? el("button", { type: "button", class: "btn text", onclick: () => startWorker() }, R("readerCheckAgain")) : null, iosHint());
}

let installEvent = null;
function installButton() {
  return el("button", { type: "button", class: "btn text install", hidden: !installEvent || geprueft !== "gleich", onclick: async () => {
    const ev = installEvent; if (!ev) return;
    installEvent = null; document.querySelectorAll(".install").forEach(b => b.hidden = true);
    await ev.prompt();
  } }, R("readerInstall"));
}
addEventListener("beforeinstallprompt", e => { if (!PWA) return; e.preventDefault(); installEvent = e; document.querySelectorAll(".install").forEach(b => b.hidden = geprueft !== "gleich"); });

// Offline: Der Service Worker hält die Programmdateien lokal vor. Er ist eine Bequemlichkeit, kein Schutz –
// der Server kann ihn jederzeit austauschen. Vor dem Angebot „Neu laden“ vergleicht die laufende Fassung die neue mit
// den Prüfsummen von GitHub und physikalis.de (www/sw.js); die Seite selbst hat keinen Netzzugriff.
function startWorker() {
  if (!PWA) return;
  if (!("serviceWorker" in navigator)) { pruefstand("warten"); return; }   // z. B. privates Fenster in Firefox
  pruefstand("laeuft");
  let reload = false;
  const offer = w => {
    if ($("#update")) return;
    document.body.append(el("div", { class: "update", id: "update" }, el("span", {}, R("readerUpdate")),
      el("button", { class: "btn", onclick: () => { reload = true; w.postMessage("skipWaiting"); } }, R("readerUpdateNow"))));
  };
  const warne = () => { $("#update")?.remove(); document.body.append(el("div", { class: "update warnung", id: "update", role: "alert" }, el("span", {}, R("readerUpdateMismatch")))); };
  const pruefe = w => {
    const alt = navigator.serviceWorker.controller;
    if (!alt) return;   // erste Installation: nichts zu melden
    const kanal = new MessageChannel();
    kanal.port1.onmessage = e => { if (e.data === "gleich") offer(w); else if (e.data === "anders") warne(); };   // „warten“: beim nächsten Start erneut
    alt.postMessage("pruefe", [kanal.port2]);
  };
  // Die neue Fassung hat sich beim Installieren selbst abgelehnt und den Merker gesetzt (www/sw.js)
  const abgelehnt = async () => { if (await caches.delete("cardfold-abweichung")) warne(); };
  const folge = w => w.addEventListener("statechange", () => { if (w.state === "installed") pruefe(w); else if (w.state === "redundant") abgelehnt(); });
  // Erste Installation: Die sw.js wird nur aktiv, wenn beide Kopien gleich sind. Lehnt sie sich ab, sagt der Merker, warum.
  const erste = w => w.addEventListener("statechange", async () => {
    if (w.state === "installed" || w.state === "activated") pruefstand("gleich");
    else if (w.state === "redundant" && geprueft === "laeuft") pruefstand(await caches.delete("cardfold-abweichung") ? "anders" : "warten");
  });
  navigator.serviceWorker.addEventListener("controllerchange", () => { if (reload) location.reload(); });
  navigator.serviceWorker.register("sw.js").then(reg => {
    if (!reg.active && !reg.waiting) {
      if (reg.installing) erste(reg.installing); else pruefstand("warten");
      return;
    }
    pruefstand("gleich");   // die laufende Fassung hat die Prüfung bestanden
    abgelehnt();
    if (reg.waiting) pruefe(reg.waiting);
    if (reg.installing) folge(reg.installing);   // läuft schon, bevor diese Seite so weit war
    reg.addEventListener("updatefound", () => folge(reg.installing));
  }).catch(e => { console.warn("Offline-Speicher nicht verfügbar:", e); if (geprueft === "laeuft") pruefstand("warten"); });
}

let W = null;          // wasm_bindgen-Exporte
let data = null;       // {name, folders, entries}
let sel = null, back = false, revealed = false, query = "", cat = "_all";
const opened = new Set();   // aufgeklappte Ordner
let fileBytes = null, fileName = "", keyBytes = null;

// ---------------------------------------------------------------- Start
async function boot() {
  await wasm_bindgen({ module_or_path: Uint8Array.from(atob(window.CF_WASM), c => c.charCodeAt(0)) });
  window.CF_WASM = null;
  W = wasm_bindgen;
  // Nachgeladene Sprachen vor der ersten Darstellung wieder einlesen, dann die gemerkte Sprache (Kürzel) wählen
  const verworfen = storedLangsLoad();
  const i = W.lang_index(localStorage.getItem("cf.lang") || navigator.language || "en");
  lang = i ?? 1;
  render();
  for (const [code, r] of verworfen) toast(RF("readerLangDropped", { name: code, error: W.trf(r.key || "langErrJson", lang, JSON.stringify({ detail: r.detail || "" })) }), 8000);
}

// ---------------------------------------------------------------- Sprachen
// Nachgeladene Sprachdateien stehen als Text in localStorage „cf.sprachen“ (Objekt Kürzel → Dateiinhalt) und werden bei
// jedem Start erneut geprüft. Die gewählte Sprache steht als Kürzel in „cf.lang“, denn Indizes können sich ändern.
const MAX_LANG_BYTES = 1024 * 1024;   // wie i18n::MAX_BYTES
function storedLangs() {
  try { const o = JSON.parse(localStorage.getItem("cf.sprachen") || "{}"); return o && typeof o === "object" && !Array.isArray(o) ? o : {}; } catch { return {}; }
}
function storeLangs(o) {
  try { if (Object.keys(o).length) localStorage.setItem("cf.sprachen", JSON.stringify(o)); else localStorage.removeItem("cf.sprachen"); return true; } catch { return false; }
}
// Lädt die gemerkten Sprachdateien; ungültig gewordene (z. B. nach einer neuen Fassung) fallen heraus. Ergebnis: [[Kürzel, Fehler]]
function storedLangsLoad() {
  const o = storedLangs(), weg = [];
  for (const [code, text] of Object.entries(o)) {
    const r = typeof text === "string" ? JSON.parse(W.load_lang(text, 1)) : { error: "" };
    if (r.error != null) { delete o[code]; weg.push([code, r]); }
  }
  langList = null;
  if (weg.length) storeLangs(o);
  return weg;
}

function pickLang(i) {
  lang = i;
  localStorage.setItem("cf.lang", langCode());
  if (data) { data = JSON.parse(W.relabel(lang)); thumbs.clear(); zoomClose(); }
  render();
}

async function langFile(f) {
  if (!f) return;
  if (f.size > MAX_LANG_BYTES) { toast(RF("langErrTooLarge", { detail: MAX_LANG_BYTES / 1024 + " KB" }), 8000); return; }
  let text;
  try { text = await f.text(); } catch (e) { toast(RF("langErrRead", { detail: String(e) }), 8000); return; }
  const r = JSON.parse(W.load_lang(text, lang));
  if (r.error != null) { toast(r.error, 8000); return; }
  langList = null;
  const o = storedLangs(); o[r.code] = text;
  const stored = storeLangs(o);
  pickLang(r.index);
  toast(RF("langLoaded", { name: r.name, count: r.count }) + (stored ? "" : " " + R("readerLangStoreFailed")), stored ? 3500 : 8000);
}

// Vorlage zum Übersetzen als Datei (alle Schlüssel, englischer Text als Wert, deutscher als Beschreibung)
function saveTemplate() {
  const url = URL.createObjectURL(new Blob([W.template()], { type: "application/json" }));
  const a = el("a", { href: url, download: "cardfold-vorlage.arb", hidden: true });
  document.body.append(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 30000);
}

// Nachgeladene Sprachen vergessen: nur im Start- und Hinweisfenster (kein Tresor offen), danach neu laden
function removeLangs() { storeLangs({}); location.reload(); }

let langBoxOpen = false;
function langBox() {
  const inp = el("input", { type: "file", hidden: true, accept: IOS ? false : ".arb,.json", onchange: e => { const f = e.target.files[0]; e.target.value = ""; langFile(f); } });
  const list = langs(), added = Object.keys(storedLangs()).map(c => list[W.lang_index(c) ?? -1]?.name || c);
  return el("details", { class: "verify langbox", open: langBoxOpen, ontoggle: e => { langBoxOpen = e.target.open; } },
    el("summary", {}, R("settingsLanguage")),
    el("p", { class: "note" }, R("langFilesHint")),
    el("div", { class: "row wrap" },
      el("button", { type: "button", class: "btn tonal", onclick: () => inp.click() }, glyph(G("upload_file")), " ", R("langLoad")),
      el("button", { type: "button", class: "btn text", onclick: saveTemplate }, glyph(G("download")), " ", R("langTemplate")), inp),
    added.length ? el("div", { class: "row wrap" }, el("span", { class: "note" }, RF("readerLangAdded", { list: added.join(", ") })),
      el("button", { type: "button", class: "btn text", onclick: removeLangs }, glyph(G("delete_outline")), " ", R("readerLangRemove"))) : null);
}

// ---------------------------------------------------------------- Wappen
// Selbst erzeugte Sammel-SVG (Wappen-Werkstatt), eine Ebene je Land, gelesen wie in src/wappen.rs: Schwarz deckt, Weiß
// ist frei. Die Wappen bleiben nur im Speicher dieses Tabs. Gezeichnet wird als Bild, darin läuft kein Skript.
const WERKSTATT = "https://physikalis.github.io/wappen-werkstatt/";
const MAX_COAT_BYTES = 200 * 1024 * 1024, COAT_SIDE = 1600;
const SVGNS = "http://www.w3.org/2000/svg", INKNS = "http://www.inkscape.org/namespaces/inkscape";
let coatCount = 0, coatBusy = false, coatBoxOpen = false;

const mrzCode = s => /^[A-Z]{1,3}$/.test(s || "") ? (s === "DEU" ? "D" : s) : null;

async function coatImage(doc, layer) {
  const root = doc.documentElement;
  const kids = [...layer.children].filter(c => !["desc", "title", "metadata"].includes(c.localName));
  const one = kids.length === 1 && kids[0].localName === "svg" && kids[0].hasAttribute("viewBox") ? kids[0] : null;
  const vb = (one ? one.getAttribute("viewBox") : root.getAttribute("viewBox") ||
    `0 0 ${parseFloat(root.getAttribute("width")) || 1000} ${parseFloat(root.getAttribute("height")) || 1000}`).trim().split(/[\s,]+/).map(Number);
  if (vb.length !== 4 || !(vb[2] > 0 && vb[3] > 0)) return null;
  const f = COAT_SIDE / Math.max(vb[2], vb[3]), w = Math.max(1, Math.round(vb[2] * f)), h = Math.max(1, Math.round(vb[3] * f));
  let svg;
  if (one) { svg = one.cloneNode(true); svg.removeAttribute("x"); svg.removeAttribute("y"); }
  else {
    svg = doc.createElementNS(SVGNS, "svg");
    svg.setAttribute("viewBox", vb.join(" "));
    for (const d of root.children) if (d.localName === "defs") svg.append(d.cloneNode(true));
    const g = layer.cloneNode(true);
    g.removeAttribute("style"); g.removeAttribute("display");
    svg.append(g);
  }
  svg.setAttribute("width", w); svg.setAttribute("height", h);
  const img = new Image();
  await new Promise((ok, fail) => { img.onload = ok; img.onerror = () => fail(new Error("SVG")); img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(new XMLSerializer().serializeToString(svg)); });
  const c = el("canvas", { width: w, height: h }), ctx = c.getContext("2d", { willReadFrequently: true });
  ctx.drawImage(img, 0, 0, w, h);
  const pix = ctx.getImageData(0, 0, w, h), p = pix.data;
  let x0 = w, y0 = h, x1 = -1, y1 = -1;
  for (let i = 0, x = 0, y = 0; i < p.length; i += 4) {
    const a = Math.round(p[i + 3] * (255 - (p[i] * 299 + p[i + 1] * 587 + p[i + 2] * 114) / 1000) / 255);
    p[i] = p[i + 1] = p[i + 2] = 0; p[i + 3] = a;
    if (a > 8) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
    if (++x === w) { x = 0; y++; }
  }
  if (x1 < 0) return null;
  ctx.putImageData(pix, 0, 0);
  const cut = el("canvas", { width: x1 - x0 + 1, height: y1 - y0 + 1 });
  cut.getContext("2d").drawImage(c, x0, y0, cut.width, cut.height, 0, 0, cut.width, cut.height);
  return cut.toDataURL("image/png");
}

async function coatFile(f) {
  if (!f || coatBusy) return;
  if (f.size > MAX_COAT_BYTES) { toast(R("wappenErrTooLarge"), 8000); return; }
  coatBusy = true;
  const busy = toast(R("wappenRunning"), 600000);
  try {
    const doc = new DOMParser().parseFromString(await f.text(), "image/svg+xml");
    if (doc.querySelector("parsererror") || doc.documentElement.localName !== "svg") throw new Error("SVG");
    const found = new Map();
    for (const g of doc.documentElement.getElementsByTagNameNS(SVGNS, "g")) {
      if (g.getAttribute("class") !== "land" && g.getAttributeNS(INKNS, "groupmode") !== "layer") continue;
      const code = mrzCode(g.getAttribute("id")) || mrzCode((g.getAttributeNS(INKNS, "label") || "").trim());
      if (!code) continue;
      // Eine fehlerhafte Ebene hält die übrigen nicht auf
      try { const uri = await coatImage(doc, g); if (uri) found.set(code, uri); } catch {}
    }
    if (!found.size) { toast(R("wappenErrNoLayers"), 8000); return; }
    W.clear_coats();
    coatCount = [...found].filter(([code, uri]) => W.set_coat(code, uri)).length;
    thumbs.clear();
    toast(RF("wappenCount", { count: String(coatCount) }));
    // Nur die Zeile ändern: neu zeichnen würde das eingetippte Passwort verwerfen
    const n = $("#wcount"); if (n) n.textContent = RF("wappenCount", { count: String(coatCount) });
  } catch (e) { toast(RF("wappenErrRead", { detail: String(e.message || e) }), 8000); }
  finally { coatBusy = false; busy.remove(); }
}

function coatBox() {
  const inp = el("input", { type: "file", id: "coats", hidden: true, accept: IOS ? false : ".svg,image/svg+xml", onchange: e => { const f = e.target.files[0]; e.target.value = ""; coatFile(f); } });
  return el("details", { class: "verify langbox", open: coatBoxOpen, ontoggle: e => { coatBoxOpen = e.target.open; } },
    el("summary", {}, R("wappenTitle")),
    el("p", { class: "note" }, R("wappenHint"), " ", R("readerWappenNote")),
    el("div", { class: "row wrap" },
      el("button", { type: "button", class: "btn tonal", onclick: () => inp.click() }, glyph(G("upload_file")), " ", R("wappenImport")),
      ext(WERKSTATT, R("wappenWeb")), inp),
    el("span", { class: "note", id: "wcount" }, coatCount ? RF("wappenCount", { count: String(coatCount) }) : ""));
}

function render() {
  document.documentElement.lang = langCode();
  document.title = R("readerTitle");
  const root = $("#app"), oben = $("#list")?.scrollTop;
  root.replaceChildren(data ? mainView() : (sessionStorage.getItem("cf.warned") ? startView() : warnView()));
  if (oben && $("#list")) $("#list").scrollTop = oben;
  const pw = $("#pw"); if (pw) pw.focus();
}

// Kürzel-Knöpfe; bei mehr als vier Sprachen (nachgeladene) eine Auswahlliste, damit die Kopfzeile bedienbar bleibt
function langSwitch() {
  const list = langs();
  if (list.length > 4) return el("select", { class: "langsel", title: R("settingsLanguage"), "aria-label": R("settingsLanguage"), onchange: e => pickLang(Number(e.target.value)) },
    list.map((l, i) => el("option", { value: String(i), lang: l.code, selected: i === lang }, l.code.toUpperCase() + " · " + l.name)));
  return el("div", { class: "langs", role: "group", "aria-label": R("settingsLanguage") },
    list.map((l, i) => el("button", { type: "button", class: i === lang ? "on" : "", title: l.name, lang: l.code, "aria-pressed": String(i === lang), onclick: () => pickLang(i) }, l.code.toUpperCase())));
}

function brand() {
  return el("div", { class: "brand" }, el("span", { class: "logo" }, glyph(G("credit_card"))), el("div", {}, el("h1", {}, R("readerTitle")), el("p", {}, R("readerSub"))), el("div", { class: "tools" }, fsButton(), langSwitch()));
}

function warnView() {
  return el("div", { class: "center" }, el("div", { class: "panel" }, brand(),
    el("div", { class: "warn" }, el("h2", {}, glyph(G("warning_amber_rounded")), " ", R("readerWarnHead")), (ONLINE ? [R("readerWarnOnline1"), R("readerWarnOnline2"), R("readerWarnOnline3"), R("readerWarnOnline4")] : [R("readerWarn1"), R("readerWarn2"), R("readerWarn3"), R("readerWarn4")]).map(t => el("p", {}, t)),
      ONLINE ? el("p", {}, ext("https://keepassium.com", "KeePassium (iPhone)"), " · ", ext("https://www.keepassdx.com", "KeePassDX (Android)"), " · ", ext("https://keepassxc.org", "KeePassXC (PC)")) : null), pruefBox(),
    el("div", { class: "row end" }, el("button", { class: "btn", onclick: () => { sessionStorage.setItem("cf.warned", "1"); render(); } }, R("readerUnderstood"))), langBox()));
}

const ext = (href, name) => el("a", { href, target: "_blank", rel: "noopener noreferrer" }, name);

function startView() {
  const fileLabel = el("span", { class: "fname" }, fileName || R("readerDrop"));
  const input = el("input", { type: "file", id: "vault", accept: IOS ? false : ".kdbx", hidden: true, onchange: e => takeFile(e.target.files[0]) });
  const kin = el("input", { type: "file", hidden: true, onchange: async e => { const f = e.target.files[0]; keyBytes = f ? new Uint8Array(await f.arrayBuffer()) : null; $("#kname").textContent = f ? f.name : ""; } });
  async function takeFile(f) { if (!f) return; fileBytes = new Uint8Array(await f.arrayBuffer()); fileName = f.name; fileLabel.textContent = f.name; $("#pw").focus(); }
  const drop = el("div", { class: "drop", ondragover: e => { e.preventDefault(); drop.classList.add("over"); }, ondragleave: () => drop.classList.remove("over"),
    ondrop: e => { e.preventDefault(); drop.classList.remove("over"); takeFile(e.dataTransfer.files[0]); } },
    glyph(G("upload_file"), "big"), el("div", {}, el("button", { type: "button", class: "btn tonal", onclick: () => input.click() }, R("importOtherFile")), " ", fileLabel), input);
  const msg = el("p", { class: "err", id: "msg" });
  const form = el("form", { onsubmit: e => { e.preventDefault(); doOpen(); } },
    el("label", {}, R("readerFile")), drop,
    el("label", { for: "pw" }, R("masterPassword")), el("input", { id: "pw", type: "password", autocomplete: "off", spellcheck: "false" }),
    el("label", {}, R("readerKeyfile")), el("div", { class: "row" }, el("button", { type: "button", class: "btn text", title: R("keyfileChoose"), "aria-label": R("keyfileChoose"), onclick: () => kin.click() }, glyph(G("vpn_key_outlined")), " …"), el("span", { id: "kname", class: "fname" }), kin),
    msg, el("div", { class: "row end" }, el("button", { class: "btn", id: "go", type: "submit", disabled: gesperrt() }, glyph(G("lock_open_outlined")), " ", R("readerOpen"))));
  return el("div", { class: "center" }, el("div", { class: "panel" }, brand(), el("p", { class: "note" }, glyph(G("info_outline")), " ", R("readerReadonly")), pruefBox(), form, coatBox(), verifyBox(), langBox(), PWA ? el("div", { class: "row end" }, installButton()) : null));
}

// Anleitung zur Echtheitsprüfung: je Sprache fest von bauen.py eingebaut (mit Dateiname, Fassung, Fingerabdruck), damit
// eine nachgeladene Sprachdatei sie nicht verändern kann. Nachgeladene Sprachen: Grundsprache („es-PE“ → es), sonst Englisch.
function verifyBox() {
  const v = window.CF_VERIFY || {}, c = langCode();
  return el("details", { class: "verify" }, el("summary", {}, R("readerVerifyHead")), el("pre", {}, ONLINE ? R("readerVerifyOnline") : v[c] || v[c.split(/[-_]/)[0]] || v.en || ""));
}

async function doOpen() {
  if (gesperrt()) return;
  const msg = $("#msg"), go = $("#go"), pw = $("#pw");
  if (!fileBytes) { msg.textContent = R("readerNoFile"); return; }
  go.disabled = true; go.textContent = R("readerOpening"); msg.textContent = "";
  await new Promise(r => setTimeout(r, 30));
  try {
    data = JSON.parse(W.open(fileName, fileBytes, pw.value, keyBytes, lang));
    pw.value = ""; fileBytes = null; keyBytes = null; sel = null; query = ""; cat = "_all"; opened.clear(); thumbs.clear();
    armAutolock(); render();
  } catch (e) {
    go.disabled = false; go.replaceChildren(glyph(G("lock_open_outlined")), " ", R("readerOpen"));
    msg.textContent = String(e) === "wrong-password" ? R("wrongPasswordOrKeyfile") : RF("readerOpenFailed", { error: String(e) });
  }
}

function lock(reason) {
  if (W) W.close();
  zoomClose(); thumbs.clear(); opened.clear();
  data = null; sel = null; fileName = ""; clearTimeout(lockTimer);
  render();
  if (reason) $("#msg").textContent = reason;
}

let lockTimer = 0;
function armAutolock() { clearTimeout(lockTimer); if (data) lockTimer = setTimeout(() => lock(R("readerAutolock")), 5 * 60 * 1000); }
["pointerdown", "keydown", "wheel"].forEach(ev => addEventListener(ev, armAutolock, { passive: true }));

// ---------------------------------------------------------------- Hauptansicht
// Aufbau wie am Handy und am PC: oben die Kategorien als Chips, darunter Ordner (mit Ablaufmarken), Einträge
// ohne Ordner und die Favoriten; rechts bzw. am Handy als eigene Seite der Eintrag mit Karte, Details und Notizen.
const ALL = "_all", EXPIRING = "_expiring";
const byId = id => data.entries.find(x => x.uuid === id);
// „Öffnen“ (open_in_new): fehlt in MaterialIcons-Cardfold.otf, daher als SVG-Pfad (Material Icons, Apache 2.0)
const openIcon = () => svgIcon("M19 19H5V5h7V3H5c-1.11 0-2 .9-2 2v14c0 1.1.89 2 2 2h14c1.1 0 2-.9 2-2v-7h-2v7zM14 3v2h3.59l-9.83 9.83 1.41 1.41L19 6.41V10h2V3h-7z");
const narrow = () => matchMedia("(max-width: 760px)").matches;

function matches(e) {
  if (!query) return true;
  const q = query.toLowerCase();
  return e.title.toLowerCase().includes(q) || e.typeName.toLowerCase().includes(q) || e.path.toLowerCase().includes(q)
    || e.fields.some(f => !f.secret && String(f.shown ?? f.value).toLowerCase().includes(q));
}

// Ablaufmarke: rundes „!“, rot = abgelaufen, gelb = läuft bald ab
const warnDot = (level, title) => level ? el("span", { class: "dot " + (level === 2 ? "red" : "yellow"), title: title || false, "aria-label": title || (level === 2 ? R("expired") : R("sectionExpiring")) }, "!") : null;

function mainView() {
  const search = el("input", { type: "search", placeholder: R("readerSearch"), value: query, oninput: e => { query = e.target.value; $("#list").replaceChildren(...listRows()); } });
  const top = el("header", { class: "top" }, el("span", { class: "logo" }, glyph(G("credit_card"))), el("strong", {}, data.name),
    el("div", { class: "search" }, glyph(G("search")), search), fsButton(), langSwitch(), el("button", { class: "btn text", title: R("lockNow"), "aria-label": R("lockNow"), onclick: () => lock() }, glyph(G("lock_outline")), el("span", { class: "lbl" }, " ", R("lockNow"))));
  const chips = el("nav", { class: "cats", "aria-label": R("categories") }, data.cats.map(c =>
    el("button", { class: "chip" + (cat === c.id && !query ? " on" : ""), "aria-pressed": String(cat === c.id), onclick: () => { cat = c.id; query = ""; sel = narrow() ? null : sel; render(); } },
      glyph(c.glyph), el("span", {}, c.id === EXPIRING && c.count ? `${c.name} (${c.count})` : c.name), warnDot(c.warn))));
  return el("div", { class: "main" + (sel ? " has-sel" : "") }, top, el("div", { class: "cols" },
    el("aside", {}, chips, el("div", { id: "list" }, listRows())),
    el("section", { id: "detail" }, detail())), el("footer", {}, glyph(G("info_outline")), " ", R("readerReadonly"), ONLINE ? " " + R("readerFooterOnline") : ""));
}

// Miniaturen diskret (Nummern verdeckt, Pass als Umschlag, QR-Codes weg); einmal gezeichnet je geöffnetem Tresor
const thumbs = new Map();
function thumb(e) {
  if (!e.isCard) return el("span", { class: "tglyph" }, glyph(e.glyph));
  if (!thumbs.has(e.uuid)) thumbs.set(e.uuid, "data:image/svg+xml;charset=utf-8," + encodeURIComponent(W.card_svg(e.uuid, false, 2) || ""));
  return el("img", { class: "thumb" + (e.portrait ? " portrait" : ""), alt: "", src: thumbs.get(e.uuid) });
}

let shownCards = [];    // Karten der Liste in Anzeigereihenfolge (Blättern in der Vergrößerung)
function entryRow(e, depth, withPath) {
  if (e.isCard) shownCards.push(e.uuid);
  const sub = withPath ? [e.path || R("noFolder"), e.user].filter(Boolean).join(" · ") : (e.user || e.typeName);
  return el("button", { class: "row-e" + (sel === e.uuid ? " sel" : ""), style: `padding-left:${8 + depth * 18}px`, onclick: () => openEntry(e.uuid) },
    thumb(e), el("span", { class: "t" }, el("span", {}, e.favorite ? glyph(G("star"), "fav") : null, e.title),
      el("small", {}, sub, e.badge ? el("span", { class: "badge l" + e.warn }, " · " + e.badge) : null)), warnDot(e.warn, e.badge));
}

function openEntry(uuid) {
  sel = uuid; back = false; revealed = false;
  // Der Ordner der offenen Karte klappt im Baum auf (wie am PC)
  for (let f = byId(uuid)?.folder, n = 0; f && n < 32; n++) { opened.add(f); f = data.folders.find(x => x.uuid === f)?.parent; }
  render();
  if (narrow()) scrollTo(0, 0);
}

const head = t => el("div", { class: "lhead" }, t);
// Sortierung nach der gewählten Sprache; ein Kürzel aus einer Sprachdatei, das Intl nicht kennt, sortiert nach Browserstandard
const sortLocale = () => { try { return Intl.getCanonicalLocales(langCode().replace(/_/g, "-"))[0]; } catch { return undefined; } };
const sorted = a => { const loc = sortLocale(); return a.slice().sort((x, y) => (y.favorite - x.favorite) || x.title.localeCompare(y.title, loc)); };

function listRows() {
  shownCards = [];
  // Suche und Kategorien: flache Liste mit Ordnerpfad
  if (query || cat !== ALL) {
    const items = sorted(data.entries.filter(e => query ? matches(e) : e.cats.includes(cat)));
    if (!items.length) return [el("p", { class: "muted pad" }, !query && cat === EXPIRING ? R("readerNoneExpiring") : R("readerEmpty"))];
    return items.map(e => entryRow(e, 0, true));
  }
  // Startseite: Ordner als Baum, Einträge ohne Ordner, Favoriten
  const out = [];
  const kids = new Map();
  for (const f of data.folders) { if (!kids.has(f.parent)) kids.set(f.parent, []); kids.get(f.parent).push(f); }
  const walk = (parent, depth) => {
    for (const f of (kids.get(parent) || [])) {
      const open = opened.has(f.uuid);
      const icon = f.iconKind === "img" ? el("img", { class: "ficon" + (f.bankMono ? " mono" : ""), src: f.icon, alt: "" }) : glyph(f.icon, "fglyph");
      out.push(el("button", { class: "row-f", style: `padding-left:${4 + depth * 18}px`, "aria-expanded": String(open),
        onclick: () => { open ? opened.delete(f.uuid) : opened.add(f.uuid); $("#list").replaceChildren(...listRows()); } },
        glyph(open ? G("expand_more") : G("chevron_right"), "chev"), icon, el("span", { class: "t" }, f.name, f.archive && f.name.toLowerCase() !== R("archive").toLowerCase() ? el("small", {}, R("archive")) : null), warnDot(f.warn)));
      if (open) { walk(f.uuid, depth + 1); sorted(data.entries.filter(e => e.folder === f.uuid)).forEach(e => out.push(entryRow(e, depth + 1))); }
    }
  };
  if (data.folders.length) out.push(head(R("folders")));
  walk("", 0);
  const known = new Set(data.folders.map(f => f.uuid));
  const loose = sorted(data.entries.filter(e => !e.folder || !known.has(e.folder)));
  if (loose.length) { out.push(head(R("noFolder"))); loose.forEach(e => out.push(entryRow(e, 0))); }
  const favs = sorted(data.entries.filter(e => e.favorite));
  if (favs.length) { out.push(head(R("sectionFavorites"))); favs.forEach(e => out.push(entryRow(e, 0, true))); }
  if (!out.length) return [el("p", { class: "muted pad" }, R("noEntries"))];
  return out;
}

let uid = 0;
function inlineSvg(svg) {
  const p = "c" + (++uid) + "_";
  return svg.replace(/id="([^"]+)"/g, `id="${p}$1"`).replace(/url\(#([^)]+)\)/g, `url(#${p}$1)`).replace(/href="#([^"]+)"/g, `href="#${p}$1"`);
}

// Kartenbild im Eintrag: unverdeckt wie am PC; bei Bankkarten bleiben Nummer und Prüfnummer bis „Nummer zeigen“ verdeckt.
const cardMode = e => (e.hasNumber && !revealed ? 1 : 0);

// Klick auf ein Datenfeld der Karte kopiert es (Nummern ohne Anzeigelücken); auf freier Fläche dreht sich die Karte.
function copyAt(box, uuid, ev) {
  if (!box || !ev?.clientX) return false;
  const c = box.getBoundingClientRect(), pad = Math.max(c.width, c.height) * 0.019, near = [];
  for (const t of box.querySelectorAll('text, [id*="feld-"]')) {
    const r = t.getBoundingClientRect(), x = ev.clientX, y = ev.clientY;
    const d = Math.hypot(Math.max(r.left - x, x - r.right, 0), Math.max(r.top - y, y - r.bottom, 0));
    if (d <= pad) near.push([t.id, t.textContent, d + 0.001 * Math.hypot((r.left + r.right) / 2 - x, (r.top + r.bottom) / 2 - y)]);
  }
  const hit = near.length && W.card_field(uuid, JSON.stringify(near));
  if (!hit) return false;
  const f = JSON.parse(hit); copy(f.value, f.label); return true;
}

// Umdrehen wie am PC: 400 ms, ease-in-out, um die senkrechte Achse. Beim Drehen wird nicht neu aufgebaut,
// sonst gäbe es keine Animation. Die Rückseite (mit Prüfnummer) entsteht erst beim ersten Umdrehen.
function cardView(e) {
  const face = (cls, isBack) => { const d = el("div", { class: "face " + cls }); if (!isBack || back) d.innerHTML = inlineSvg(W.card_svg(e.uuid, isBack, cardMode(e)) || ""); return d; };
  const front = face("front", false), rear = face("rear", true);
  const flipper = el("div", { class: "flipper" + (back ? " turned" : "") }, front, rear);
  const holder = el("div", { class: "bigcard" + (e.portrait ? " portrait" : ""), role: "button", tabindex: "0", onclick: ev => { if (!copyAt(back ? rear : front, e.uuid, ev)) turn(); },
    onkeydown: ev => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); turn(); } } }, flipper);
  const flipBtn = el("button", { class: "btn text", onclick: () => turn() });
  const eyeBtn = e.hasNumber ? el("button", { class: "btn text", onclick: () => { revealed = !revealed; render(); } },
    glyph(revealed ? G("visibility_off_outlined") : G("visibility_outlined")), " ", revealed ? R("hide") : R("readerReveal")) : null;
  const zoomBtn = el("button", { class: "btn text", onclick: () => zoomOpen(e.uuid) }, glyph(G("zoom_in")), " ", R("zoomCard"));
  function update() {
    const label = back ? R("frontSide") : R("backSide");
    holder.title = label; holder.setAttribute("aria-label", label);
    flipBtn.replaceChildren(glyph(G("flip")), " ", label);
    if (eyeBtn) eyeBtn.hidden = back;
    front.setAttribute("aria-hidden", String(back)); rear.setAttribute("aria-hidden", String(!back));
  }
  function turn() {
    back = !back;
    if (back && !rear.firstChild) rear.innerHTML = inlineSvg(W.card_svg(e.uuid, true, cardMode(e)) || "");
    flipper.classList.toggle("turned", back);
    update();
  }
  update();
  return [holder, el("div", { class: "row wrap acts" }, flipBtn, eyeBtn, zoomBtn)];
}

// Weitere Aktionen: QR-Code groß, MRZ kopieren, App des Bezahldienstes öffnen
function extraActions(e) {
  const b = [];
  if (e.code) b.push(el("button", { class: "btn", onclick: () => codeOpen(e) }, glyph(G("qr_code")), " ", e.code.label));
  if (e.qr) b.push(el("button", { class: "btn tonal", onclick: () => qrOpen(e) }, glyph(G("qr_code")), " ", R("qrBig")));
  if (e.mrz) b.push(el("button", { class: "btn tonal", onclick: () => copy(e.mrz, "MRZ") }, glyph(G("copy_outlined")), " ", R("mrzCopy")));
  if (e.app) b.push(el("a", { class: "btn tonal", href: e.app, target: "_blank", rel: "noopener noreferrer" }, openIcon(), " ", R("openApp")));
  return b.length ? el("div", { class: "row wrap acts" }, b) : null;
}

function openTarget(f) {
  const v = String(f.value).trim();
  if (f.kind === "entry") return openEntry(f.target);
  const url = f.kind === "email" ? "mailto:" + v : f.kind === "phone" ? "tel:" + v.replace(/[^\d+]/g, "") : (/^[a-z][a-z0-9+.-]*:/i.test(v) ? v : "https://" + v);
  if (!/^(https?|mailto|tel):/i.test(url)) return;   // nur Webadressen, E-Mail und Telefon
  window.open(url, "_blank", "noopener,noreferrer");
}

// Zwei-Faktor-Code: jede Sekunde neu aus dem Tresor (nur im Speicher), Restzeit als Balken; Klick kopiert.
function totpRow(f) {
  const val = el("span", { class: "v mono totp" }, "");
  const fill = el("span", { class: "totpfill" });
  const left = el("small", { class: "totpleft" }, "");
  const now = () => { try { return JSON.parse(W.totp_now(f.target) || "null"); } catch { return null; } };
  let seen = false;   // Zeile schon im Dokument gewesen? Danach endet die Uhr, sobald sie verschwindet.
  const tick = () => {
    if (val.isConnected) seen = true; else if (seen) { clearInterval(timer); return; }
    const t = now(); if (!t) return;
    val.textContent = t.shown; left.textContent = t.left + " s";
    fill.style.width = (100 * t.left / t.period) + "%";
    fill.classList.toggle("low", t.left <= 5); left.classList.toggle("low", t.left <= 5);
  };
  const doCopy = ev => { ev.stopPropagation(); const t = now(); if (t) copy(t.code, f.label); };
  const cp = el("button", { class: "icon", title: R("copy"), onclick: doCopy }, glyph(G("copy_outlined")));
  const timer = setInterval(tick, 1000);
  tick();
  return el("div", { class: "f tap", onclick: doCopy },
    el("span", { class: "k" }, f.label), el("span", { class: "vw" }, el("span", { class: "totpline" }, val, el("span", { class: "totpbar" }, fill), left)), el("span", { class: "fa" }, cp));
}

function fieldRow(f) {
  if (f.kind === "totp") return totpRow(f);
  const hidden = "••••••••";
  const linky = ["url", "email", "phone", "entry"].includes(f.kind);
  const val = el("span", { class: "v" + (f.secret ? " secret" : "") + (f.kind === "multiline" ? " multi" : "") + (f.mono ? " mono" : "") + (linky ? " link" : "") }, f.secret ? hidden : f.shown);
  let shown = false;
  const toggle = () => { shown = !shown; val.textContent = shown ? f.shown : hidden; val.classList.toggle("secret", !shown); eye.replaceChildren(glyph(G(shown ? "visibility_off_outlined" : "visibility_outlined"))); eye.title = shown ? R("hide") : R("readerShow"); };
  const eye = f.secret ? el("button", { class: "icon", title: R("readerShow"), onclick: ev => { ev.stopPropagation(); toggle(); } }, glyph(G("visibility_outlined"))) : null;
  const open = linky ? el("button", { class: "icon", title: R("openLink"), onclick: ev => { ev.stopPropagation(); openTarget(f); } }, f.kind === "entry" ? glyph(G("chevron_right")) : openIcon()) : null;
  const cp = el("button", { class: "icon", title: R("copy"), onclick: ev => { ev.stopPropagation(); copy(f.kind === "entry" ? f.shown : f.value, f.label); } }, glyph(G("copy_outlined")));
  // Klick auf die Zeile deckt Geheimes auf (wie am PC)
  return el("div", { class: "f" + (f.secret ? " tap" : ""), onclick: f.secret ? toggle : null },
    el("span", { class: "k" }, f.label), el("span", { class: "vw" }, val, f.warn ? el("small", { class: "fwarn" }, f.warn) : null), el("span", { class: "fa" }, eye, cp, open));
}

function detail() {
  const e = byId(sel);
  if (!e) return el("div", { class: "pick muted" }, glyph(G("touch_app_outlined"), "big"), el("p", {}, R("readerPick")));
  const title = el("div", { class: "dhead" },
    el("button", { class: "icon backbtn", title: R("back"), "aria-label": R("back"), onclick: () => { sel = null; render(); } }, glyph(G("arrow_back"))),
    el("div", {}, el("h2", {}, e.title, e.favorite ? glyph(G("star"), "fav") : null), el("p", { class: "muted" }, [e.typeName, e.path].filter(Boolean).join(" · ")),
      e.banner ? el("div", { class: "banner " + (e.bannerRed ? "red" : "yellow") }, warnDot(e.bannerRed ? 2 : 1), el("span", {}, e.banner)) : null));
  const top = el("div", { class: "dtop" + (e.isCard ? " with-card" : "") }, title, e.isCard ? el("div", { class: "cardcol" }, cardView(e), extraActions(e)) : extraActions(e));
  // Details in Gruppen, danach eingetragene Visa und die MRZ
  const det = el("div", { class: "dcol" }, el("h3", { class: "sec" }, R("detailsHead")));
  let group = null;
  for (const f of e.fields) {
    if (f.groupLabel !== group) { group = f.groupLabel; det.append(el("h4", {}, group)); }
    det.append(fieldRow(f));
  }
  if (e.isPassport) det.append(visaTable(e));
  if (e.pagePhoto) det.append(pagePhoto(e.uuid, e.pagePhoto.name, e.pagePhoto.label, e.title));
  if (e.mrzSvg) {
    const strip = el("div", { class: "mrz" }); strip.innerHTML = e.mrzSvg;
    det.append(el("h4", {}, R("mrzHead")), strip, el("p", { class: "mrzok" + (e.mrzBad ? " bad" : "") }, glyph(G(e.mrzBad ? "error_outline" : "check")), " ", e.mrzText));
  }
  if (!e.fields.length && !e.isPassport && !e.pagePhoto && !e.mrzSvg) det.append(el("p", { class: "muted" }, "—"));
  const notes = el("div", { class: "ncol" }, el("h3", { class: "sec" }, R("notesHead")),
    e.notes ? el("p", { class: "notes" }, e.notes) : el("p", { class: "muted" }, R("noNotes")));
  if (e.attachments.length) notes.append(el("h4", {}, R("attachments")), el("div", { class: "row wrap" }, e.attachments.map(n =>
    el("a", { class: "btn tonal", download: n, href: W.attachment(e.uuid, n) || "#" }, glyph(G("attach_file")), " ", n))));
  notes.append(el("p", { class: "muted small" }, e.modified));
  return [top, el("div", { class: "dgrid" }, det, notes)];
}

// Reisepass: eingetragene Visa als Tabelle (Land, Art, Gültig, Seite/Foto, Einreisen), abgelaufene rot (wie am PC).
// Schmal (Handy) steht jedes Visum als eigene Zeile mit Bezeichnungen untereinander (CSS).
function visaTable(e) {
  const box = el("div", { class: "visas" }, el("h4", {}, R("passportVisas")));
  if (!e.visas.length) { box.append(el("p", { class: "muted small" }, R("visaNone"))); return box; }
  const cols = [R("visaColCountry"), R("visaColType"), R("visaColValid"), R("visaColPage"), R("visaColEntries")];
  const cell = (i, ...kids) => el("span", { class: "vc", "data-k": cols[i] }, ...kids);
  const head = el("div", { class: "vrow vhead" }, cols.map(c => el("span", { class: "vc" }, c)));
  const rows = e.visas.map(x => {
    const photo = x.foto ? el("button", { class: "icon", title: R("visaPhotoShow"), "aria-label": R("visaPhotoShow"),
      onclick: ev => { ev.stopPropagation(); photoOpen(x.uuid, x.foto, (x.title || R("type_visa")) + " · " + R("visaPagePhotoSaved")); } }, glyph(G("image_outlined"))) : null;
    return el("div", { class: "vrow" + (x.abgelaufen ? " expired" : ""), role: "button", tabindex: "0", title: R("visaOpen"), onclick: () => openEntry(x.uuid),
      onkeydown: ev => { if (ev.key === "Enter") openEntry(x.uuid); } },
      cell(0, el("strong", {}, x.land)), cell(1, x.art),
      cell(2, el("span", { class: x.abgelaufen ? "vexp" : x.warn ? "vwarn" : "" }, x.gueltig), x.warn ? el("small", { class: "fwarn" }, x.warn) : null),
      cell(3, x.seite, photo), cell(4, x.einreisen));
  });
  box.append(el("div", { class: "vtab" }, head, rows));
  return box;
}

// Gespeichertes Foto der Datenseite bzw. Visumseite; Klick vergrößert (wie am PC).
function pagePhoto(uuid, name, label, title) {
  const src = W.attachment(uuid, name) || "";
  const open = () => photoOpen(uuid, name, (title ? title + " · " : "") + label);
  return el("div", { class: "pphoto" }, el("h4", {}, label),
    el("button", { class: "pimg", title: R("photoEnlarge"), "aria-label": R("photoEnlarge"), onclick: open }, el("img", { src, alt: label })),
    el("p", { class: "muted small" }, R("photoEnlarge")));
}

function photoOpen(uuid, name, title) {
  const img = el("img", { class: "zphoto", src: W.attachment(uuid, name) || "", alt: title, onclick: ev => ev.stopPropagation() });
  const layer = el("div", { class: "zoom", id: "zoom", role: "dialog", "aria-modal": "true", "aria-label": title, onclick: zoomClose },
    el("div", { class: "zhead", onclick: ev => ev.stopPropagation() }, el("div", {}, el("strong", {}, title)),
      el("button", { class: "btn tonal", onclick: zoomClose }, glyph(G("close")), " ", R("closeEsc"))),
    el("div", { class: "zbody" }, img));
  zoom = { uuid, back: false, qr: true };
  $("#zoom")?.remove();
  document.body.append(layer);
}

// ---------------------------------------------------------------- Vergrößern und QR-Code
// Dunkle Schicht über allem, Karte groß; am hochkant gehaltenen Handy quer gedreht (wie am Handy „Vollbild quer“).
let zoom = null;   // {uuid, back}
function zoomOpen(uuid) { zoom = { uuid, back }; zoomRender(); }
function zoomClose() { if (zoom?.code) codeClose(); zoom = null; $("#zoom")?.remove(); }
function zoomStep(d) {
  const list = shownCards.includes(zoom.uuid) ? shownCards : [zoom.uuid];
  const i = (list.indexOf(zoom.uuid) + d + list.length) % list.length;
  zoom = { uuid: list[i], back: false };
  zoomRender();
}
function zoomRender() {
  const e = byId(zoom.uuid); if (!e) return zoomClose();
  const card = el("div", { class: "zc" + (e.portrait ? " portrait" : ""), title: zoom.back ? R("frontSide") : R("backSide"), onclick: ev => { ev.stopPropagation(); if (copyAt(card, e.uuid, ev)) return; zoom.back = !zoom.back; zoomRender(); } });
  card.innerHTML = inlineSvg(W.card_svg(e.uuid, zoom.back, cardMode(e)) || "");
  const many = shownCards.length > 1 && shownCards.includes(e.uuid);
  const arrow = (d, g, t) => many ? el("button", { class: "zarrow", title: t, "aria-label": t, onclick: ev => { ev.stopPropagation(); zoomStep(d); } }, glyph(G(g))) : null;
  const layer = el("div", { class: "zoom", id: "zoom", role: "dialog", "aria-modal": "true", "aria-label": e.title, onclick: zoomClose },
    el("div", { class: "zhead", onclick: ev => ev.stopPropagation() }, el("div", {}, el("strong", {}, e.title), el("small", {}, [e.typeName, e.path].filter(Boolean).join(" · "))),
      el("button", { class: "btn tonal", onclick: () => { zoom.back = !zoom.back; zoomRender(); } }, glyph(G("flip")), " ", zoom.back ? R("frontSide") : R("backSide")),
      el("button", { class: "btn tonal", onclick: zoomClose }, glyph(G("close")), " ", R("closeEsc"))),
    el("div", { class: "zbody" }, arrow(-1, "chevron_left", R("readerPrevCard")), card, arrow(1, "chevron_right", R("readerNextCard"))),
    el("p", { class: "zhint" }, R("readerZoomHint")));
  $("#zoom")?.remove();
  document.body.append(layer);
}

function qrOpen(e) {
  const box = el("div", { class: "qrbox", onclick: ev => ev.stopPropagation() });
  box.innerHTML = W.qr_svg(e.uuid) || "";
  const layer = el("div", { class: "zoom qr", id: "zoom", role: "dialog", "aria-modal": "true", "aria-label": e.qr, onclick: zoomClose },
    el("div", { class: "zhead", onclick: ev => ev.stopPropagation() }, el("div", {}, el("strong", {}, e.qr), el("small", {}, e.title)),
      el("button", { class: "btn tonal", onclick: zoomClose }, glyph(G("close")), " ", R("closeEsc"))),
    el("div", { class: "zbody" }, box), el("p", { class: "zhint" }, R("qrBigHint")));
  zoom = { uuid: e.uuid, back: false, qr: true };
  $("#zoom")?.remove();
  document.body.append(layer);
}

// Code abspielen (Kunden- und Mitgliedskarten): weißer Grund, Code so groß wie möglich (Module auf ganze
// Bildpunkte), Vollbild und Bildschirm wach halten, solange er gezeigt wird. Helligkeit kann ein Browser nicht stellen.
let wachhalten = null;
function codeOpen(e) {
  const c = e.code;
  const dpr = window.devicePixelRatio || 1;
  const w = Math.round(Math.min(innerWidth - 32, 1100) * dpr);
  const h = Math.round(Math.max(innerHeight * 0.55, 120) * dpr);
  const box = el("div", { class: "codebox" });
  box.innerHTML = W.code_svg(e.uuid, w, h) || "";
  const svg = box.querySelector("svg");
  if (svg) { svg.style.width = (svg.width.baseVal.value / dpr) + "px"; svg.style.height = (svg.height.baseVal.value / dpr) + "px"; }
  const layer = el("div", { class: "zoom code", id: "zoom", role: "dialog", "aria-modal": "true", "aria-label": c.label, onclick: zoomClose },
    el("div", { class: "codeinfo" }, el("strong", {}, c.title), c.sub ? el("small", {}, c.sub) : null),
    el("div", { class: "zbody" }, box),
    el("div", { class: "codeinfo" }, c.name ? el("strong", {}, c.name) : null, c.number ? el("span", { class: "mono" }, c.number) : null,
      el("small", {}, c.hint), el("small", { class: "leise" }, c.close)));
  zoom = { uuid: e.uuid, back: false, qr: true, code: true };
  $("#zoom")?.remove();
  document.body.append(layer);
  layer.requestFullscreen?.().catch(() => {});
  navigator.wakeLock?.request("screen").then(l => { wachhalten = l; }).catch(() => {});
}
function codeClose() {
  if (document.fullscreenElement) document.exitFullscreen?.().catch(() => {});
  wachhalten?.release?.().catch(() => {});
  wachhalten = null;
}

addEventListener("keydown", ev => {
  if (zoom) {
    if (ev.key === "Escape") zoomClose();
    else if (!zoom.qr && ev.key === "ArrowLeft") zoomStep(-1);
    else if (!zoom.qr && ev.key === "ArrowRight") zoomStep(1);
    else if (!zoom.qr && ev.key === " ") { ev.preventDefault(); zoom.back = !zoom.back; zoomRender(); }
    return;
  }
  if (ev.key === "Escape" && data && sel) { sel = null; render(); }
});

let clipTimer = 0;
async function copy(v, label) {
  try { await navigator.clipboard.writeText(v); } catch { return; }
  toast(label ? label + ": " + R("readerCopied") : R("readerCopied"));
  clearTimeout(clipTimer);
  clipTimer = setTimeout(async () => { try { if ((await navigator.clipboard.readText()) === v) await navigator.clipboard.writeText(""); } catch { try { await navigator.clipboard.writeText(""); } catch {} } }, 30000);
}

function toast(t, ms = 3500) {
  const d = el("div", { class: "toast", role: "status" }, t); document.body.append(d);
  setTimeout(() => d.remove(), ms);
  return d;
}

// Eingebettet in fremde Seiten: Abbruch vor dem Laden des wasm-Moduls, daher fester englischer Text (Ausnahme)
if (ONLINE && window.top !== window.self) { document.body.textContent = "Cardfold Reader does not run embedded in another page."; return; }
// Startfehler: wasm-Modul nicht verfügbar, daher fester englischer Text (Ausnahme, siehe NOTFALL oben)
boot().catch(e => { W = null; document.body.textContent = "Cardfold Reader could not start: " + e; }).finally(startWorker);
})();
