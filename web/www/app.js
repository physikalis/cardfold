// Cardfold Reader – Oberfläche. Läuft vollständig lokal; Netzwerkzugriffe verbietet die CSP der Seite.
"use strict";
(() => {
const T = {
  de: { title: "Cardfold Reader", sub: "Nur lesen · alles bleibt in diesem Browserfenster",
    warnHead: "Bitte zuerst lesen", warn: [
      "Diese Seite entschlüsselt deinen Tresor ausschließlich in diesem Browserfenster. Sie sendet nichts weg: Die Seite verbietet sich selbst jede Netzwerkverbindung (Content-Security-Policy).",
      "Aber: Auch ich als Entwickler kann nicht garantieren, dass niemand diese Datei auf dem Server oder unterwegs verändert und Codezeilen ausgetauscht hat. Eine veränderte Seite könnte dein Hauptpasswort mitlesen.",
      "Sicherer Weg: Datei herunterladen, Prüfsumme und Signatur kontrollieren (Anleitung unten) und die geprüfte Datei offline von der eigenen Festplatte öffnen.",
      "Nutze die Seite nur auf eigenen, vertrauenswürdigen Geräten, nie an fremden oder öffentlichen Rechnern."],
    understood: "Verstanden", file: "Tresordatei (.kdbx)", chooseFile: "Datei wählen …", drop: "oder hierher ziehen",
    pw: "Hauptpasswort", keyfile: "Schlüsseldatei (falls genutzt)", open: "Öffnen", opening: "Entschlüssele …",
    wrong: "Hauptpasswort oder Schlüsseldatei passt nicht.", failed: "Öffnen fehlgeschlagen: ", noFile: "Bitte zuerst eine Tresordatei wählen.",
    search: "Suchen", lock: "Sperren", all: "Alle", cards: "Karten", logins: "Logins", notes: "Notizen", empty: "Nichts gefunden.",
    pick: "Wähle einen Eintrag.", copy: "Kopieren", copied: "Kopiert – wird nach 30 s aus der Zwischenablage gelöscht.",
    show: "Zeigen", hide: "Verbergen", flip: "Rückseite", front: "Vorderseite", reveal: "Nummer zeigen", changed: "Geändert am",
    readonly: "Nur lesen – Änderungen bitte in Cardfold, KeePassXC oder KeePassDX.", autolock: "Automatisch gesperrt (5 Minuten ohne Eingabe).",
    attachments: "Anhänge", verifyHead: "Echtheit prüfen", lang: "Sprache",
    iosHint: "iPhone und iPad: in Safari auf „Teilen“ tippen, dann „Zum Home-Bildschirm“. Danach immer über das Symbol starten.",
    fsOn: "Vollbild", fsOff: "Vollbild beenden", install: "Als App installieren",
    update: "Der Server liefert eine neue Fassung.", updateNow: "Neu laden", footerOnline: "Online-Fassung: Du vertraust dabei dem Server.",
    warnOnline: [
      "Diese Fassung kommt von einem Server. Dein Tresor wird nur in diesem Browser entschlüsselt und nirgends hochgeladen.",
      "Du vertraust dabei dem Server, auch bei jeder späteren Aktualisierung, ebenso wenn die Seite als App installiert ist. Wurde er manipuliert, kann eine veränderte Fassung dein Hauptpasswort und den ganzen Tresor mitlesen. Weder die Seite noch du kannst das beim Benutzen erkennen.",
      "Nutzung auf eigene Gefahr: ohne Gewähr und, soweit gesetzlich zulässig, ohne Haftung. Nur auf eigenen, vertrauenswürdigen Geräten verwenden.",
      "Für wichtige Zugangsdaten nimm besser geprüfte Programme, die fest auf deinem Gerät installiert sind:"],
    verifyOnline: "Diese Online-Fassung kannst du nicht selbst zuverlässig prüfen.\n\nWenn du prüfen willst, lade index.html, SHA256SUMS.txt und SHA256SUMS.txt.asc von github.com/physikalis/cardfold-reader herunter, prüfe sie mit GnuPG und öffne index.html von der eigenen Festplatte." },
  en: { title: "Cardfold Reader", sub: "Read only · everything stays in this browser window",
    warnHead: "Please read first", warn: [
      "This page decrypts your vault only inside this browser window. It sends nothing anywhere: the page forbids itself any network connection (Content Security Policy).",
      "However: not even I, the developer, can guarantee that nobody has altered this file on the server or in transit and swapped lines of code. A modified page could read your master password.",
      "Safer way: download the file, check checksum and signature (see below) and open the verified file offline from your own disk.",
      "Use it only on your own trusted devices, never on shared or public computers."],
    understood: "Understood", file: "Vault file (.kdbx)", chooseFile: "Choose file …", drop: "or drop it here",
    pw: "Master password", keyfile: "Key file (if used)", open: "Open", opening: "Decrypting …",
    wrong: "Master password or key file does not match.", failed: "Opening failed: ", noFile: "Please choose a vault file first.",
    search: "Search", lock: "Lock", all: "All", cards: "Cards", logins: "Logins", notes: "Notes", empty: "Nothing found.",
    pick: "Choose an entry.", copy: "Copy", copied: "Copied – cleared from the clipboard after 30 s.",
    show: "Show", hide: "Hide", flip: "Back", front: "Front", reveal: "Show number", changed: "Changed on",
    readonly: "Read only – please make changes in Cardfold, KeePassXC or KeePassDX.", autolock: "Locked automatically (5 minutes without input).",
    attachments: "Attachments", verifyHead: "Check authenticity", lang: "Language",
    iosHint: "iPhone and iPad: tap “Share” in Safari, then “Add to Home Screen”. After that, always start from the icon.",
    fsOn: "Full screen", fsOff: "Exit full screen", install: "Install as app",
    update: "The server offers a new version.", updateNow: "Reload", footerOnline: "Online version: you are trusting the server.",
    warnOnline: [
      "This version comes from a server. Your vault is decrypted only in this browser and is not uploaded anywhere.",
      "You are trusting the server, also with every later update, even if the page is installed as an app. If it has been tampered with, a modified version can read your master password and the whole vault. Neither the page nor you can notice this while using it.",
      "Use at your own risk: no warranty and, as far as permitted by law, no liability. Use only on your own trusted devices.",
      "For important credentials, better use audited programs that are installed on your device:"],
    verifyOnline: "You cannot reliably verify this online version yourself.\n\nTo verify, download index.html, SHA256SUMS.txt and SHA256SUMS.txt.asc from github.com/physikalis/cardfold-reader, check them with GnuPG and open index.html from your own disk." },
  es: { title: "Cardfold Reader", sub: "Solo lectura · todo se queda en esta ventana",
    warnHead: "Lee esto primero", warn: [
      "Esta página descifra tu caja fuerte solo dentro de esta ventana del navegador. No envía nada: la página se prohíbe a sí misma cualquier conexión de red (Content Security Policy).",
      "Pero: ni siquiera yo, el desarrollador, puedo garantizar que nadie haya modificado este archivo en el servidor o en el camino y cambiado líneas de código. Una página modificada podría leer tu contraseña maestra.",
      "Camino más seguro: descarga el archivo, comprueba la suma y la firma (ver abajo) y abre el archivo verificado sin conexión desde tu propio disco.",
      "Úsala solo en tus propios dispositivos de confianza, nunca en ordenadores compartidos o públicos."],
    understood: "Entendido", file: "Archivo (.kdbx)", chooseFile: "Elegir archivo …", drop: "o arrástralo aquí",
    pw: "Contraseña maestra", keyfile: "Archivo de clave (si lo usas)", open: "Abrir", opening: "Descifrando …",
    wrong: "La contraseña maestra o el archivo de clave no coinciden.", failed: "No se pudo abrir: ", noFile: "Elige primero un archivo.",
    search: "Buscar", lock: "Bloquear", all: "Todo", cards: "Tarjetas", logins: "Accesos", notes: "Notas", empty: "No hay resultados.",
    pick: "Elige una entrada.", copy: "Copiar", copied: "Copiado – se borra del portapapeles en 30 s.",
    show: "Mostrar", hide: "Ocultar", flip: "Reverso", front: "Anverso", reveal: "Mostrar número", changed: "Modificado el",
    readonly: "Solo lectura – haz los cambios en Cardfold, KeePassXC o KeePassDX.", autolock: "Bloqueado automáticamente (5 minutos sin actividad).",
    attachments: "Adjuntos", verifyHead: "Comprobar autenticidad", lang: "Idioma",
    iosHint: "iPhone y iPad: en Safari toca «Compartir» y luego «Añadir a pantalla de inicio». Después, ábrela siempre desde el icono.",
    fsOn: "Pantalla completa", fsOff: "Salir de pantalla completa", install: "Instalar como app",
    update: "El servidor ofrece una versión nueva.", updateNow: "Recargar", footerOnline: "Versión en línea: estás confiando en el servidor.",
    warnOnline: [
      "Esta versión viene de un servidor. Tu caja fuerte se descifra solo en este navegador y no se sube a ningún sitio.",
      "Confías en el servidor, también en cada actualización posterior, aunque la página esté instalada como app. Si ha sido manipulado, una versión alterada puede leer tu contraseña maestra y toda la caja fuerte. Ni la página ni tú podéis notarlo durante el uso.",
      "Uso bajo tu propia responsabilidad: sin garantía y, en la medida en que la ley lo permita, sin responsabilidad. Úsala solo en tus propios dispositivos de confianza.",
      "Para datos de acceso importantes, usa mejor programas auditados instalados en tu dispositivo:"],
    verifyOnline: "No puedes comprobar de forma fiable esta versión en línea.\n\nPara comprobarla, descarga index.html, SHA256SUMS.txt y SHA256SUMS.txt.asc de github.com/physikalis/cardfold-reader, verifícalos con GnuPG y abre index.html desde tu propio disco." },
};
const LANGS = ["de", "en", "es"];
let lang = LANGS.indexOf((localStorage.getItem("cf.lang") || navigator.language || "en").slice(0, 2));
if (lang < 0) lang = 1;
const L = () => T[LANGS[lang]];
const $ = (s, r = document) => r.querySelector(s);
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
const PWA = ONLINE && !!$('link[rel="manifest"]');                                 // nur die Online-Fassung (dist/github) hat ein Manifest
const IOS = /iPad|iPhone|iPod/.test(navigator.userAgent) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
const STANDALONE = navigator.standalone === true || matchMedia("(display-mode: standalone)").matches;
// Das iPhone hat keinen Installieren-Knopf, nur den Weg über „Teilen“.
const iosHint = () => PWA && IOS && !STANDALONE ? el("p", { class: "note ios" }, L().iosHint) : null;
const svgIcon = d => {
  const ns = "http://www.w3.org/2000/svg", s = document.createElementNS(ns, "svg"), p = document.createElementNS(ns, "path");
  s.setAttribute("viewBox", "0 0 24 24"); s.setAttribute("aria-hidden", "true"); s.setAttribute("class", "svgic"); p.setAttribute("d", d); s.append(p); return s;
};
const fsIcon = () => svgIcon(document.fullscreenElement ? "M5 16h3v3h2v-5H5v2zm3-8H5v2h5V5H8v3zm6 11h2v-3h3v-2h-5v5zm2-11V5h-2v5h5V8h-3z" : "M7 14H5v5h5v-2H7v-3zm-2-4h2V7h3V5H5v5zm12 7h-3v2h5v-5h-2v3zM14 5v2h3v3h2V5h-5z");
const fsTitle = () => document.fullscreenElement ? L().fsOff : L().fsOn;
function fsButton() {
  if (!document.fullscreenEnabled) return null;   // z. B. iPhone-Safari kann das nicht
  return el("button", { type: "button", class: "icon fs", title: fsTitle(), "aria-label": fsTitle(),
    onclick: () => { (document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen()).catch(() => {}); } }, fsIcon());
}
addEventListener("fullscreenchange", () => document.querySelectorAll(".fs").forEach(b => { b.title = fsTitle(); b.setAttribute("aria-label", fsTitle()); b.replaceChildren(fsIcon()); }));

let installEvent = null;
function installButton() {
  return el("button", { type: "button", class: "btn text install", hidden: !installEvent, onclick: async () => {
    const ev = installEvent; if (!ev) return;
    installEvent = null; document.querySelectorAll(".install").forEach(b => b.hidden = true);
    await ev.prompt();
  } }, L().install);
}
addEventListener("beforeinstallprompt", e => { if (!PWA) return; e.preventDefault(); installEvent = e; document.querySelectorAll(".install").forEach(b => b.hidden = false); });

// Offline: Der Service Worker hält die Programmdateien lokal vor. Er ist eine Bequemlichkeit, kein Schutz –
// der Server kann ihn jederzeit austauschen.
function startWorker() {
  if (!PWA || !("serviceWorker" in navigator)) return;
  let reload = false;
  const offer = w => {
    if (!navigator.serviceWorker.controller || $("#update")) return;   // erste Installation: nichts zu melden
    document.body.append(el("div", { class: "update", id: "update" }, el("span", {}, L().update),
      el("button", { class: "btn", onclick: () => { reload = true; w.postMessage("skipWaiting"); } }, L().updateNow)));
  };
  navigator.serviceWorker.addEventListener("controllerchange", () => { if (reload) location.reload(); });
  navigator.serviceWorker.register("sw.js").then(reg => {
    if (reg.waiting) offer(reg.waiting);
    reg.addEventListener("updatefound", () => { const w = reg.installing; w.addEventListener("statechange", () => { if (w.state === "installed") offer(w); }); });
  }).catch(e => console.warn("Offline-Speicher nicht verfügbar:", e));
}

let W = null;          // wasm_bindgen-Exporte
let data = null;       // {name, folders, entries}
let sel = null, back = false, revealed = false, query = "", section = "all";
const closed = new Set();
let fileBytes = null, fileName = "", keyBytes = null;

// ---------------------------------------------------------------- Start
async function boot() {
  W = wasm_bindgen;
  await wasm_bindgen({ module_or_path: Uint8Array.from(atob(window.CF_WASM), c => c.charCodeAt(0)) });
  window.CF_WASM = null;
  render();
}

function render() {
  document.documentElement.lang = LANGS[lang];
  document.title = L().title;
  const root = $("#app"), oben = $("#list")?.scrollTop;
  root.replaceChildren(data ? mainView() : (sessionStorage.getItem("cf.warned") ? startView() : warnView()));
  if (oben && $("#list")) $("#list").scrollTop = oben;
  const pw = $("#pw"); if (pw) pw.focus();
}

function langSwitch() {
  return el("div", { class: "langs", role: "group", "aria-label": L().lang },
    LANGS.map((l, i) => el("button", { class: i === lang ? "on" : "", onclick: () => { lang = i; localStorage.setItem("cf.lang", l); if (data) data = JSON.parse(W.relabel(lang)); render(); } }, l.toUpperCase())));
}

function brand() {
  return el("div", { class: "brand" }, el("span", { class: "logo" }, glyph(G("credit_card"))), el("div", {}, el("h1", {}, L().title), el("p", {}, L().sub)), el("div", { class: "tools" }, fsButton(), langSwitch()));
}

function warnView() {
  return el("div", { class: "center" }, el("div", { class: "panel" }, brand(),
    el("div", { class: "warn" }, el("h2", {}, glyph(G("warning_amber_rounded")), " ", L().warnHead), (ONLINE ? L().warnOnline : L().warn).map(p => el("p", {}, p)),
      ONLINE ? el("p", {}, ext("https://keepassium.com", "KeePassium (iPhone)"), " · ", ext("https://www.keepassdx.com", "KeePassDX (Android)"), " · ", ext("https://keepassxc.org", "KeePassXC (PC)")) : null), iosHint(),
    el("div", { class: "row end" }, el("button", { class: "btn", onclick: () => { sessionStorage.setItem("cf.warned", "1"); render(); } }, L().understood))));
}

const ext = (href, name) => el("a", { href, target: "_blank", rel: "noopener noreferrer" }, name);

function startView() {
  const fileLabel = el("span", { class: "fname" }, fileName || L().drop);
  const input = el("input", { type: "file", id: "vault", accept: IOS ? false : ".kdbx", hidden: true, onchange: e => takeFile(e.target.files[0]) });
  const kin = el("input", { type: "file", hidden: true, onchange: async e => { const f = e.target.files[0]; keyBytes = f ? new Uint8Array(await f.arrayBuffer()) : null; $("#kname").textContent = f ? f.name : ""; } });
  async function takeFile(f) { if (!f) return; fileBytes = new Uint8Array(await f.arrayBuffer()); fileName = f.name; fileLabel.textContent = f.name; $("#pw").focus(); }
  const drop = el("div", { class: "drop", ondragover: e => { e.preventDefault(); drop.classList.add("over"); }, ondragleave: () => drop.classList.remove("over"),
    ondrop: e => { e.preventDefault(); drop.classList.remove("over"); takeFile(e.dataTransfer.files[0]); } },
    glyph(G("upload_file"), "big"), el("div", {}, el("button", { class: "btn tonal", onclick: () => input.click() }, L().chooseFile), " ", fileLabel), input);
  const msg = el("p", { class: "err", id: "msg" });
  const form = el("form", { onsubmit: e => { e.preventDefault(); doOpen(); } },
    el("label", {}, L().file), drop,
    el("label", { for: "pw" }, L().pw), el("input", { id: "pw", type: "password", autocomplete: "off", spellcheck: "false" }),
    el("label", {}, L().keyfile), el("div", { class: "row" }, el("button", { type: "button", class: "btn text", onclick: () => kin.click() }, glyph(G("vpn_key_outlined")), " …"), el("span", { id: "kname", class: "fname" }), kin),
    msg, el("div", { class: "row end" }, el("button", { class: "btn", id: "go", type: "submit" }, glyph(G("lock_open_outlined")), " ", L().open)));
  return el("div", { class: "center" }, el("div", { class: "panel" }, brand(), el("p", { class: "note" }, glyph(G("info_outline")), " ", L().readonly), iosHint(), form, verifyBox(), PWA ? el("div", { class: "row end" }, installButton()) : null));
}

function verifyBox() {
  return el("details", { class: "verify" }, el("summary", {}, L().verifyHead), el("pre", {}, ONLINE ? L().verifyOnline : (window.CF_VERIFY || {})[LANGS[lang]] || ""));
}

async function doOpen() {
  const msg = $("#msg"), go = $("#go"), pw = $("#pw");
  if (!fileBytes) { msg.textContent = L().noFile; return; }
  go.disabled = true; go.textContent = L().opening; msg.textContent = "";
  await new Promise(r => setTimeout(r, 30));
  try {
    data = JSON.parse(W.open(fileName, fileBytes, pw.value, keyBytes, lang));
    pw.value = ""; fileBytes = null; keyBytes = null; sel = null; query = ""; section = "all";
    armAutolock(); render();
  } catch (e) {
    go.disabled = false; go.replaceChildren(glyph(G("lock_open_outlined")), " ", L().open);
    msg.textContent = String(e) === "wrong-password" ? L().wrong : L().failed + e;
  }
}

function lock(reason) {
  if (W) W.close();
  data = null; sel = null; fileName = ""; clearTimeout(lockTimer);
  render();
  if (reason) $("#msg").textContent = reason;
}

let lockTimer = 0;
function armAutolock() { clearTimeout(lockTimer); if (data) lockTimer = setTimeout(() => lock(L().autolock), 5 * 60 * 1000); }
["pointerdown", "keydown", "wheel"].forEach(ev => addEventListener(ev, armAutolock, { passive: true }));

// ---------------------------------------------------------------- Hauptansicht
function matches(e) {
  if (section === "cards" && !e.isCard) return false;
  if (section === "logins" && !(e.type === "login")) return false;
  if (section === "notes" && e.type !== "secure_note") return false;
  if (!query) return true;
  const q = query.toLowerCase();
  return e.title.toLowerCase().includes(q) || e.typeName.toLowerCase().includes(q) || e.fields.some(f => !f.secret && f.value.toLowerCase().includes(q));
}

function mainView() {
  const search = el("input", { type: "search", placeholder: L().search, value: query, oninput: e => { query = e.target.value; $("#list").replaceChildren(...listRows()); } });
  const top = el("header", { class: "top" }, el("span", { class: "logo" }, glyph(G("credit_card"))), el("strong", {}, data.name),
    el("div", { class: "search" }, glyph(G("search")), search), fsButton(), langSwitch(), el("button", { class: "btn text", onclick: () => lock() }, glyph(G("lock_outline")), " ", L().lock));
  const tabs = el("nav", { class: "tabs" }, [["all", L().all], ["cards", L().cards], ["logins", L().logins], ["notes", L().notes]].map(([k, n]) =>
    el("button", { class: section === k ? "on" : "", onclick: () => { section = k; render(); } }, n)));
  return el("div", { class: "main" }, top, el("div", { class: "cols" },
    el("aside", {}, tabs, el("div", { id: "list" }, listRows())),
    el("section", { id: "detail" }, detail())), el("footer", {}, glyph(G("info_outline")), " ", L().readonly, ONLINE ? " " + L().footerOnline : ""));
}

function thumb(e) {
  if (!e.isCard) return el("span", { class: "tglyph" }, glyph(e.glyph));
  const svg = W.card_svg(e.uuid, false, true);
  return el("img", { class: "thumb" + (e.portrait ? " portrait" : ""), alt: "", src: "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg || "") });
}

function entryRow(e, depth) {
  return el("button", { class: "row-e" + (sel === e.uuid ? " sel" : ""), style: `padding-left:${12 + depth * 22}px`, onclick: () => { sel = e.uuid; back = false; revealed = false; render(); if (matchMedia("(max-width: 760px)").matches) $("#detail").scrollIntoView(); } },
    thumb(e), el("span", { class: "t" }, el("span", {}, e.favorite ? glyph(G("star"), "fav") : null, e.title || "—"), el("small", {}, e.typeName)));
}

function listRows() {
  const items = data.entries.filter(matches).sort((a, b) => (b.favorite - a.favorite) || a.title.localeCompare(b.title, LANGS[lang]));
  if (!items.length) return [el("p", { class: "muted pad" }, L().empty)];
  if (query) return items.map(e => entryRow(e, 0));
  const kids = new Map();
  for (const f of data.folders) { if (!kids.has(f.parent)) kids.set(f.parent, []); kids.get(f.parent).push(f); }
  const count = f => items.filter(e => e.folder === f.uuid).length + (kids.get(f.uuid) || []).reduce((s, k) => s + count(k), 0);
  const out = [];
  const walk = (parent, depth) => {
    for (const f of (kids.get(parent) || [])) {
      const n = count(f); if (!n) continue;
      const open = !closed.has(f.uuid);
      const icon = f.iconKind === "img" ? el("img", { class: "ficon" + (f.bankMono ? " mono" : ""), src: f.icon, alt: "" }) : glyph(f.icon, "fglyph");
      out.push(el("button", { class: "row-f", style: `padding-left:${8 + depth * 22}px`, onclick: () => { open ? closed.add(f.uuid) : closed.delete(f.uuid); $("#list").replaceChildren(...listRows()); } },
        glyph(open ? G("expand_more") : G("chevron_right"), "chev"), icon, el("span", { class: "t" }, f.name), el("small", {}, String(n))));
      if (open) { walk(f.uuid, depth + 1); items.filter(e => e.folder === f.uuid).forEach(e => out.push(entryRow(e, depth + 1))); }
    }
  };
  walk("", 0);
  const known = new Set(data.folders.map(f => f.uuid));
  items.filter(e => !e.folder || !known.has(e.folder)).forEach(e => out.push(entryRow(e, 0)));
  return out;
}

let uid = 0;
function inlineSvg(svg) {
  const p = "c" + (++uid) + "_";
  return svg.replace(/id="([^"]+)"/g, `id="${p}$1"`).replace(/url\(#([^)]+)\)/g, `url(#${p}$1)`).replace(/href="#([^"]+)"/g, `href="#${p}$1"`);
}

// Umdrehen wie am PC: 400 ms, ease-in-out, um die senkrechte Achse. Beim Drehen wird nicht neu aufgebaut,
// sonst gäbe es keine Animation. Die Rückseite (mit Prüfnummer) entsteht erst beim ersten Umdrehen.
function cardView(e) {
  const face = (cls, isBack) => { const d = el("div", { class: "face " + cls }); if (!isBack || back) d.innerHTML = inlineSvg(W.card_svg(e.uuid, isBack, !revealed) || ""); return d; };
  const front = face("front", false), rear = face("rear", true);
  const flipper = el("div", { class: "flipper" + (back ? " turned" : "") }, front, rear);
  const holder = el("div", { class: "bigcard" + (e.portrait ? " portrait" : ""), role: "button", tabindex: "0", onclick: () => turn(),
    onkeydown: ev => { if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); turn(); } } }, flipper);
  const flipBtn = el("button", { class: "btn text", onclick: () => turn() });
  const eyeBtn = el("button", { class: "btn text", onclick: () => { revealed = !revealed; render(); } },
    glyph(revealed ? G("visibility_off_outlined") : G("visibility_outlined")), " ", revealed ? L().hide : L().reveal);
  function update() {
    const label = back ? L().front : L().flip;
    holder.title = label; holder.setAttribute("aria-label", label);
    flipBtn.replaceChildren(glyph(G("flip")), " ", label);
    eyeBtn.hidden = back;
    front.setAttribute("aria-hidden", String(back)); rear.setAttribute("aria-hidden", String(!back));
  }
  function turn() {
    back = !back;
    if (back && !rear.firstChild) rear.innerHTML = inlineSvg(W.card_svg(e.uuid, true, !revealed) || "");
    flipper.classList.toggle("turned", back);
    update();
  }
  update();
  return [holder, el("div", { class: "row" }, flipBtn, eyeBtn)];
}

function detail() {
  const e = data.entries.find(x => x.uuid === sel);
  if (!e) return el("div", { class: "pick muted" }, glyph(G("touch_app_outlined"), "big"), el("p", {}, L().pick));
  const out = [el("div", { class: "dhead" }, el("div", {}, el("h2", {}, e.title || "—"), el("p", { class: "muted" }, e.typeName)))];
  if (e.isCard) out.push(...cardView(e));
  let group = null;
  const box = el("div", { class: "fields" });
  for (const f of e.fields) {
    if (f.groupLabel !== group) { group = f.groupLabel; box.append(el("h3", {}, group)); }
    const val = el("span", { class: "v" + (f.secret ? " secret" : "") + (f.kind === "multiline" ? " multi" : "") }, f.secret ? "••••••••" : (f.shown ?? f.value));
    let shown = false;
    const eye = f.secret ? el("button", { class: "icon", title: L().show, onclick: () => { shown = !shown; val.textContent = shown ? (f.shown ?? f.value) : "••••••••"; eye.firstChild.textContent = shown ? G("visibility_off_outlined") : G("visibility_outlined"); } }, glyph(G("visibility_outlined"))) : null;
    box.append(el("div", { class: "f" }, el("span", { class: "k" }, f.label), val, eye,
      el("button", { class: "icon", title: L().copy, onclick: () => copy(f.value) }, glyph(G("copy_outlined")))));
  }
  out.push(box);
  if (e.attachments.length) out.push(el("h3", {}, L().attachments), el("div", { class: "row wrap" }, e.attachments.map(n =>
    el("a", { class: "btn tonal", download: n, href: W.attachment(e.uuid, n) || "#" }, glyph(G("attach_file")), " ", n))));
  out.push(el("p", { class: "muted small" }, L().changed, " ", e.modified));
  return out;
}

let clipTimer = 0;
async function copy(v) {
  try { await navigator.clipboard.writeText(v); } catch { return; }
  toast(L().copied);
  clearTimeout(clipTimer);
  clipTimer = setTimeout(async () => { try { if ((await navigator.clipboard.readText()) === v) await navigator.clipboard.writeText(""); } catch { try { await navigator.clipboard.writeText(""); } catch {} } }, 30000);
}

function toast(t) {
  const d = el("div", { class: "toast" }, t); document.body.append(d);
  setTimeout(() => d.remove(), 3500);
}

addEventListener("keydown", e => { if (e.key === "Escape" && data && sel) { sel = null; render(); } });
if (ONLINE && window.top !== window.self) { document.body.textContent = "Cardfold Reader does not run embedded in another page."; return; }
startWorker();
boot().catch(e => { document.body.textContent = "Cardfold Reader could not start: " + e; });
})();
