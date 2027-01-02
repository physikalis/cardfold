// node browser/bauen.mjs
//   browser/cardfold-codefelder.user.js   Benutzerskript zu KeePassXC-Browser (Tampermonkey, Violentmonkey, Greasemonkey)
//   browser/ausgabe/firefox, …/chromium   eigene Erweiterung als Ordner, daneben als .xpi bzw. .zip
import { readFileSync, writeFileSync, mkdirSync, rmSync, readdirSync, statSync } from "node:fs";
import { deflateRawSync, crc32 } from "node:zlib";
const ort = p => new URL(p, import.meta.url);
const lies = p => readFileSync(ort(p), "utf8").replace(/\r\n/g, "\n");
const SEITE = "../ios/safari/seite/";

// ---- Benutzerskript ----
const kopf = `// ==UserScript==
// @name         Cardfold Codefelder
// @name:en      Cardfold code fields
// @name:es      Cardfold campos de código
// @namespace    https://github.com/physikalis/cardfold
// @version      1.0.0
// @description     Zeigt KeePassXC-Browser auch Codefelder, die es am Namen nicht erkennt (z. B. TAN). Liest keine Werte.
// @description:en  Shows KeePassXC-Browser code fields it does not recognise by name (e.g. TAN). Reads no values.
// @description:es  Muestra a KeePassXC-Browser los campos de código que no reconoce por el nombre (p. ej. TAN). No lee valores.
// @license      GPL-3.0-or-later
// @match        *://*/*
// @run-at       document-end
// @grant        none
// @sandbox      DOM
// ==/UserScript==
`;
writeFileSync(ort("./cardfold-codefelder.user.js"), `${kopf}(() => {\n"use strict";\n${lies(SEITE + "felder.js")}\n${lies("./codefelder.mjs")}\n})();\n`);

// ---- Erweiterung ----
const E = "./erweiterung/", json = p => JSON.parse(lies(E + p));
const TIEFE = { dienst: ["nacl.min.js", "verbindung.js", "hintergrund.js"] };

// Felderkennung und Ausfüllen gemeinsam mit Safari. Dort gilt nur https. Hier kommen Geräte im eigenen Netz dazu: Ohne
// Zustimmung in Cardfold gibt es für http keine Werte (src/browser_eigen.rs); deshalb sehen die beiden Dateien ein eigenes `location`.
const gemeinsam = `(() => {
const location = { get hostname() { return globalThis.location.hostname; }, get protocol() { return globalThis.location.protocol === "http:" ? "https:" : globalThis.location.protocol; } };
${lies(SEITE + "felder.js")}
${lies(SEITE + "ausfuellen.js")}
})();
`;

/// Dieselbe Fassung wie das Programm
const fassung = /^version = "(\d+\.\d+\.\d+)"/m.exec(lies("../Cargo.toml"))[1];
const lizenz = `${lies("../LICENSE")}

--------------------------------------------------------------------------------
nacl.min.js: TweetNaCl.js 1.0.3, unverändert / unmodified
https://github.com/dchest/tweetnacl-js - https://www.npmjs.com/package/tweetnacl/v/1.0.3
SHA-256 973cc5733cc7432e30ee4682098f413094f494bccf76a567c23908c5035ddbbc
--------------------------------------------------------------------------------

${lies(E + "nacl.LICENSE.txt")}`;

function dateien(art) {
  const d = new Map([
    ["manifest.json", JSON.stringify({ version: fassung, ...json(`manifest.${art}.json`), ...json("manifest.json") }, null, 2) + "\n"],
    ["inhalt.js", gemeinsam + lies(E + "inhalt.js")],
    ["LICENSE.txt", lizenz],
  ]);
  for (const f of ["fenster.html", "fenster.css", "fenster.js"]) d.set(f, lies(E + f));
  for (const f of ["symbol48.png", "symbol128.png"]) d.set(f, readFileSync(ort(E + f)));
  for (const s of readdirSync(ort(E + "_locales"))) d.set(`_locales/${s}/messages.json`, lies(`${E}_locales/${s}/messages.json`));
  // Firefox lädt mehrere Hintergrunddateien (die Bibliothek bleibt so für die Prüfung unverändert), Chromium genau eine.
  if (art === "firefox") { d.set("nacl.min.js", readFileSync(ort(E + "nacl.min.js"))); d.set("hintergrund.js", lies(E + "verbindung.js") + lies(E + "hintergrund.js")); }
  else d.set("dienst.js", TIEFE.dienst.map(f => lies(E + f)).join("\n"));
  return d;
}

/// ZIP mit fester Uhrzeit: gleicher Quelltext, gleiche Datei.
function zip(d) {
  const teile = [], liste = [];
  let ab = 0;
  for (const [name, inhalt] of [...d].sort(([a], [b]) => (a < b ? -1 : 1))) {
    const n = Buffer.from(name), roh = Buffer.from(inhalt), klein = deflateRawSync(roh, { level: 9 });
    const k = Buffer.alloc(26);
    k.writeUInt16LE(20, 0); k.writeUInt16LE(0x800, 2); k.writeUInt16LE(8, 4); k.writeUInt16LE(0, 6); k.writeUInt16LE(0x5c21, 8);
    k.writeUInt32LE(crc32(roh), 10); k.writeUInt32LE(klein.length, 14); k.writeUInt32LE(roh.length, 18); k.writeUInt16LE(n.length, 22);
    teile.push(Buffer.from("PK\x03\x04"), k, n, klein);
    const ende = Buffer.alloc(14);
    ende.writeUInt32LE(ab, 10);
    liste.push(Buffer.from("PK\x01\x02"), Buffer.from([20, 0]), k, ende, n);
    ab += 30 + n.length + klein.length;
  }
  const v = Buffer.concat(liste), s = Buffer.alloc(18);
  s.writeUInt16LE(d.size, 4); s.writeUInt16LE(d.size, 6); s.writeUInt32LE(v.length, 8); s.writeUInt32LE(ab, 12);
  return Buffer.concat([...teile, v, Buffer.from("PK\x05\x06"), s]);
}

rmSync(ort("./ausgabe"), { recursive: true, force: true });
for (const art of ["firefox", "chromium"]) {
  const d = dateien(art);
  for (const [name, inhalt] of d) {
    const ziel = ort(`./ausgabe/${art}/${name}`);
    mkdirSync(new URL(".", ziel), { recursive: true });
    writeFileSync(ziel, inhalt);
  }
  writeFileSync(ort(`./ausgabe/cardfold-${art}-${fassung}.${art === "firefox" ? "xpi" : "zip"}`), zip(d));
}
